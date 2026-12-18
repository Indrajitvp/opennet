-- Mess menu (docs/features/mess.md).
-- Public, read-only for the app (anon key). Writes: dashboard / service role only.
-- Each mess has two weekly menus (odd / even week); the app picks one per date
-- from the week anchors. Each mess is pulled on its own (mess_bundle).

create type public.mess_parity as enum ('odd','even');
create type public.mess_meal as enum ('breakfast','lunch','snacks','dinner');

-- One selectable mess.
create table public.messes (
  id              text primary key,          -- 'boys_mess', 'girls_mess'
  name            text not null,
  mess_keywords   text[] not null default '{}',  -- matched against the portal mess name
  hostel_keywords text[] not null default '{}',  -- matched against the portal hostel name
  -- {"regular": {"breakfast": ["07:00","08:45"], ...}, "holiday": {...}}; IST, [start, end)
  timings         jsonb not null,
  sort_order      smallint not null default 0,
  active          boolean not null default true,
  updated_at      timestamptz not null default now(),
  check (jsonb_typeof(timings -> 'regular') = 'object' and jsonb_typeof(timings -> 'holiday') = 'object')
);

-- "The Mon–Sun week starting `monday` is `parity`." Several allowed (e.g. a reset
-- each semester); the latest one on or before a date governs it.
create table public.mess_week_anchors (
  mess_id    text not null references public.messes(id) on delete cascade,
  monday     date not null check (extract(isodow from monday) = 1),
  parity     public.mess_parity not null,
  updated_at timestamptz not null default now(),
  primary key (mess_id, monday)
);

-- One meal of one weekday of one week. items: [{"name": "Idly"}, ...] in serving
-- order; an optional "diet" ('veg' | 'egg' | 'non_veg') is filled in over time.
create table public.mess_menu (
  mess_id    text not null references public.messes(id) on delete cascade,
  parity     public.mess_parity not null,
  weekday    smallint not null check (weekday between 1 and 7), -- ISO, Mon=1
  meal       public.mess_meal not null,
  items      jsonb not null check (jsonb_typeof(items) = 'array'),
  updated_at timestamptz not null default now(),
  primary key (mess_id, parity, weekday, meal)
);

-- ── Change tracking (same pattern as the academic calendar) ─────────────────

create function public.mess_touch_row() returns trigger
language plpgsql set search_path = '' as $$
begin
  new.updated_at := now();
  return new;
end $$;

create function public.mess_bump_parent() returns trigger
language plpgsql set search_path = '' as $$
begin
  update public.messes set updated_at = now()
   where id = coalesce(new.mess_id, old.mess_id);
  if tg_op = 'UPDATE' and new.mess_id is distinct from old.mess_id then
    update public.messes set updated_at = now() where id = old.mess_id;
  end if;
  return null;
end $$;

create trigger messes_touch before update on public.messes
  for each row execute function public.mess_touch_row();

create trigger mess_week_anchors_touch before update on public.mess_week_anchors
  for each row execute function public.mess_touch_row();
create trigger mess_week_anchors_bump after insert or update or delete on public.mess_week_anchors
  for each row execute function public.mess_bump_parent();

create trigger mess_menu_touch before update on public.mess_menu
  for each row execute function public.mess_touch_row();
create trigger mess_menu_bump after insert or update or delete on public.mess_menu
  for each row execute function public.mess_bump_parent();

create view public.mess_revisions with (security_invoker = true) as
select id as mess_id, updated_at::text as revision
from public.messes;

-- One mess, both weeks, timings and anchors in one consistent read.
create function public.mess_bundle(p_mess_id text) returns json
language sql stable security invoker set search_path = '' as $$
  select json_build_object(
    'revision', m.updated_at::text,
    'mess',     json_build_object('id', m.id, 'name', m.name),
    'timings',  m.timings,
    'anchors',  coalesce((select json_agg(a order by a.monday) from (select monday, parity from public.mess_week_anchors where mess_id = m.id) a), '[]'),
    'menu',     coalesce((select json_agg(x order by x.parity, x.weekday, x.meal) from (select parity, weekday, meal, items from public.mess_menu where mess_id = m.id) x), '[]')
  )
  from public.messes m
  where m.id = p_mess_id;
$$;

-- ── Access: anyone may read, nobody may write through the API ───────────────

alter table public.messes            enable row level security;
alter table public.mess_week_anchors enable row level security;
alter table public.mess_menu         enable row level security;

create policy "public read" on public.messes            for select to anon, authenticated using (true);
create policy "public read" on public.mess_week_anchors for select to anon, authenticated using (true);
create policy "public read" on public.mess_menu         for select to anon, authenticated using (true);

revoke insert, update, delete, truncate on
  public.messes, public.mess_week_anchors, public.mess_menu
  from anon, authenticated;

grant select on public.mess_revisions to anon, authenticated;
revoke execute on function public.mess_bundle(text) from public;
grant execute on function public.mess_bundle(text) to anon, authenticated;
revoke execute on function public.mess_touch_row(), public.mess_bump_parent() from public, anon, authenticated;
