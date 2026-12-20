// Tests for supabase/migrations/*_map_friends.sql on an in-process Postgres (PGlite).
// Run: cd supabase/tests && npm install && npm test
//
// PGlite has no Supabase auth, so a minimal stand-in is created first: auth.users,
// auth.uid() (reads request.jwt.claim.sub, like PostgREST sets it) and the
// anon / authenticated roles. The migration then runs unchanged.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { PGlite } from "@electric-sql/pglite";

const MIGRATIONS = new URL("../migrations/", import.meta.url);
const file = readdirSync(MIGRATIONS).filter((f) => f.includes("_map_friends")).sort();
const migration = file.map((f) => readFileSync(new URL(f, MIGRATIONS), "utf8")).join("\n");

const AUTH_STUB = `
  create role anon nologin;
  create role authenticated nologin;
  create schema auth;
  create table auth.users (id uuid primary key, email text, raw_user_meta_data jsonb);
  create function auth.uid() returns uuid language sql stable as
    $$ select nullif(current_setting('request.jwt.claim.sub', true), '')::uuid $$;
  grant usage on schema auth, public to anon, authenticated;
  grant execute on function auth.uid() to anon, authenticated;
`;

const A = "aaaaaaaa-0000-4000-8000-000000000001";
const B = "bbbbbbbb-0000-4000-8000-000000000002";
const C = "cccccccc-0000-4000-8000-000000000003";

async function setup() {
  const db = new PGlite();
  await db.exec(AUTH_STUB);
  await db.exec(migration);
  await db.query(
    `insert into auth.users (id, email, raw_user_meta_data) values
       ($1, 'arun@gmail.com', '{"full_name":"Arun Kumar","avatar_url":"https://lh3.googleusercontent.com/a"}'),
       ($2, 'divya@gmail.com', '{"name":"Divya S"}'),
       ($3, 'karthik.r@gmail.com', '{}')`,
    [A, B, C],
  );
  return db;
}

// Run `fn` as a signed-in user (or anon when uid is null), like a PostgREST request.
async function as(db, uid, sql, params = []) {
  await db.exec("reset role");
  await db.query("select set_config('request.jwt.claim.sub', $1, false)", [uid ?? ""]);
  await db.exec(`set role ${uid ? "authenticated" : "anon"}`);
  try {
    return (await db.query(sql, params)).rows;
  } finally {
    await db.exec("reset role");
  }
}
const admin = async (db, sql, params = []) => (await db.query(sql, params)).rows;

async function befriend(db, x, y) {
  const [{ code }] = await as(db, x, "select code from public.create_invite()");
  return as(db, y, "select * from public.redeem_invite($1)", [code]);
}

test("new auth users get a profile named from their Google account", async () => {
  const db = await setup();
  const rows = await admin(db, "select id, display_name, avatar_url, sharing from public.profiles order by display_name");
  assert.deepEqual(rows.map((r) => r.display_name), ["Arun Kumar", "Divya S", "karthik.r"]);
  assert.equal(rows[0].avatar_url, "https://lh3.googleusercontent.com/a");
  assert.ok(rows.every((r) => r.sharing));
});

test("every RPC needs a signed-in user", async () => {
  const db = await setup();
  await assert.rejects(as(db, null, "select public.set_my_zone('SOC')"), /permission denied/);
  await assert.rejects(as(db, null, "select * from public.friends_presence()"), /permission denied/);
  await assert.rejects(as(db, null, "select * from public.profiles"), /permission denied/);
});

test("invite codes: format, redeem, mutual friendship", async () => {
  const db = await setup();
  const [inv] = await as(db, A, "select * from public.create_invite()");
  assert.match(inv.code, /^[23456789ABCDEFGHJKLMNPQRSTUVWXYZ]{8}$/);
  const hours = (new Date(inv.expires_at) - Date.now()) / 3.6e6;
  assert.ok(hours > 23.9 && hours <= 24);

  // lower case and spaces are fine
  const got = await as(db, B, "select * from public.redeem_invite($1)", [` ${inv.code.toLowerCase()} `]);
  assert.deepEqual(got.map((r) => [r.friend_id, r.display_name]), [[A, "Arun Kumar"]]);
  assert.equal((await as(db, A, "select * from public.friendships")).length, 1);
  assert.equal((await as(db, B, "select * from public.friendships")).length, 1);

  // single use
  assert.deepEqual(await as(db, C, "select * from public.redeem_invite($1)", [inv.code]), []);
  // already friends
  const [again] = await as(db, A, "select code from public.create_invite()");
  await assert.rejects(as(db, B, "select * from public.redeem_invite($1)", [again.code]), /already friends/);
});

test("own code, unknown code, expired code", async () => {
  const db = await setup();
  const [{ code }] = await as(db, A, "select code from public.create_invite()");
  await assert.rejects(as(db, A, "select * from public.redeem_invite($1)", [code]), /your own code/);
  assert.deepEqual(await as(db, B, "select * from public.redeem_invite('ZZZZZZZZ')"), []);
  await admin(db, "update public.friend_invites set expires_at = now() - interval '1 second'");
  assert.deepEqual(await as(db, B, "select * from public.redeem_invite($1)", [code]), []);
});

test("wrong codes are rate limited at 10 per hour", async () => {
  const db = await setup();
  for (let i = 0; i < 10; i++) await as(db, B, "select * from public.redeem_invite('ZZZZZZZZ')");
  const [{ code }] = await as(db, A, "select code from public.create_invite()");
  await assert.rejects(as(db, B, "select * from public.redeem_invite($1)", [code]), /too many wrong codes/);
  // failures are invisible to clients
  await assert.rejects(as(db, B, "select * from public.friend_invite_failures"), /permission denied/);
});

test("at most 5 open invites", async () => {
  const db = await setup();
  for (let i = 0; i < 5; i++) await as(db, A, "select * from public.create_invite()");
  await assert.rejects(as(db, A, "select * from public.create_invite()"), /too many open invites/);
});

test("friends see your zone; strangers see nothing", async () => {
  const db = await setup();
  await befriend(db, A, B);
  await as(db, A, "select public.set_my_zone('w674921391')");

  const seen = await as(db, B, "select friend_id, zone_id from public.friends_presence()");
  assert.deepEqual(seen, [{ friend_id: A, zone_id: "w674921391" }]);
  assert.equal((await as(db, B, "select * from public.presence")).length, 1);

  assert.deepEqual(await as(db, C, "select * from public.friends_presence()"), []);
  assert.deepEqual(await as(db, C, "select * from public.presence"), []);
  assert.deepEqual(await as(db, C, "select * from public.profiles where id = $1", [A]), []);
});

test("heartbeat refreshes, NULL forgets, stale zones read as unknown", async () => {
  const db = await setup();
  await befriend(db, A, B);
  await as(db, A, "select public.set_my_zone('SOC')");
  await admin(db, "update public.presence set updated_at = now() - interval '31 minutes'");
  let [row] = await as(db, B, "select zone_id, updated_at from public.friends_presence()");
  assert.equal(row.zone_id, null);
  assert.equal(row.updated_at, null);

  await as(db, A, "select public.set_my_zone('SOC')"); // heartbeat
  [row] = await as(db, B, "select zone_id from public.friends_presence()");
  assert.equal(row.zone_id, "SOC");

  await as(db, A, "select public.set_my_zone(null)"); // off campus
  assert.deepEqual(await admin(db, "select * from public.presence"), []);
});

test("ghost mode forgets your zone and stores nothing new", async () => {
  const db = await setup();
  await befriend(db, A, B);
  await as(db, A, "select public.set_my_zone('SOC')");
  await as(db, A, "update public.profiles set sharing = false where id = $1", [A]);
  assert.deepEqual(await admin(db, "select * from public.presence"), []);
  await as(db, A, "select public.set_my_zone('SOC')");
  assert.deepEqual(await admin(db, "select * from public.presence"), []);
  const [row] = await as(db, B, "select zone_id, ghost from public.friends_presence()");
  assert.equal(row.zone_id, null);
  assert.equal(row.ghost, true); // friends see that you are hidden

  await as(db, A, "update public.profiles set sharing = true where id = $1", [A]);
  const [back] = await as(db, B, "select ghost from public.friends_presence()");
  assert.equal(back.ghost, false);
});

test("clients can't write tables directly or touch others' profiles", async () => {
  const db = await setup();
  await befriend(db, A, B);
  await assert.rejects(as(db, B, "insert into public.presence (user_id, zone_id) values ($1, 'SOC')", [A]), /permission denied/);
  await assert.rejects(as(db, B, "insert into public.friendships values ($1, $2)", [B, C]), /permission denied/);
  await assert.rejects(as(db, B, "update public.profiles set avatar_url = 'https://x' where id = $1", [B]), /permission denied/);
  // own name: allowed; a friend's name: silently no rows
  await as(db, B, "update public.profiles set display_name = 'Divya' where id = $1", [B]);
  await as(db, B, "update public.profiles set display_name = 'hacked' where id = $1", [A]);
  const names = await admin(db, "select display_name from public.profiles where id in ($1, $2) order by id", [A, B]);
  assert.deepEqual(names.map((r) => r.display_name), ["Arun Kumar", "Divya"]);
  // garbage zone ids are rejected
  await assert.rejects(as(db, A, "select public.set_my_zone('SOC; drop table x')"), /check constraint/);
});

test("remove_friend cuts both directions", async () => {
  const db = await setup();
  await befriend(db, A, B);
  await as(db, A, "select public.set_my_zone('SOC')");
  await as(db, B, "select public.remove_friend($1)", [A]);
  assert.deepEqual(await admin(db, "select * from public.friendships"), []);
  assert.deepEqual(await as(db, B, "select * from public.friends_presence()"), []);
  assert.deepEqual(await as(db, B, "select * from public.presence"), []);
});
