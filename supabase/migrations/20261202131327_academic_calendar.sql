-- Academic calendar (docs/features/academic-calendar.md).
-- Public, read-only for the app (anon key). Writes: dashboard / service role only.
-- Every date the official calendar covers has a row; a date with no row is UNKNOWN.
-- Exam dates are published separately and are not stored here.
-- The app pulls one track at a time (calendar_bundle), never the whole table.

create type public.calendar_day_kind as enum ('instructional','holiday','no_classes');
create type public.calendar_event_category as enum ('holiday','fest','deadline','academic','notice');
create type public.calendar_term as enum ('odd','even');

-- One published calendar = one track (several programmes share it).
create table public.calendars (
  id          text primary key,              -- 'btech', 'btech-1', 'mba', 'law-2-5'
  campus      text not null check (campus in ('thanjavur','kumbakonam')),
  label       text not null,                 -- 'B.Tech / M.Tech / MBA / MCA'
  audience    text not null,                 -- picker group heading
  first_year  boolean not null default false,
  sort_order  smallint not null default 0,
  active      boolean not null default true,
  updated_at  timestamptz not null default now()
);

-- Teaching status per date (the day-order truth).
create table public.calendar_days (
  calendar_id          text not null references public.calendars(id) on delete cascade,
  date                 date not null,
  kind                 public.calendar_day_kind not null,
  follows_weekday      smallint check (follows_weekday between 1 and 5), -- ISO, Mon=1
  instructional_day_no smallint,
  label                text,                 -- 'Pongal', 'CIA II'
  updated_at           timestamptz not null default now(),
  primary key (calendar_id, date),
  check (kind = 'instructional' or follows_weekday is null)
);

-- Labelled events, single day or window (multiple per date allowed).
create table public.calendar_events (
  id          bigint generated always as identity primary key,
  calendar_id text not null references public.calendars(id) on delete cascade,
  title       text not null,
  category    public.calendar_event_category not null,
  starts_on   date not null,
  ends_on     date not null,
  note        text,
  updated_at  timestamptz not null default now(),
  check (ends_on >= starts_on)
);
create index calendar_events_calendar_starts on public.calendar_events (calendar_id, starts_on);

-- Explicit semester bounds (never inferred).
create table public.calendar_semesters (
  calendar_id   text not null references public.calendars(id) on delete cascade,
  academic_year text not null,               -- '2026-27'
  term          public.calendar_term not null,
  starts_on     date not null,               -- first instructional day
  ends_on       date not null,               -- last instructional day
  updated_at    timestamptz not null default now(),
  primary key (calendar_id, academic_year, term),
  check (ends_on >= starts_on)
);

-- ── Change tracking ─────────────────────────────────────────────────────────
-- updated_at is set by the server on every write, and any change to a child
-- row (including delete) bumps its calendar, so the revision never goes back.

create function public.calendar_touch_row() returns trigger
language plpgsql set search_path = '' as $$
begin
  new.updated_at := now();
  return new;
end $$;

create function public.calendar_bump_parent() returns trigger
language plpgsql set search_path = '' as $$
begin
  update public.calendars set updated_at = now()
   where id = coalesce(new.calendar_id, old.calendar_id);
  if tg_op = 'UPDATE' and new.calendar_id is distinct from old.calendar_id then
    update public.calendars set updated_at = now() where id = old.calendar_id;
  end if;
  return null;
end $$;

create trigger calendars_touch before update on public.calendars
  for each row execute function public.calendar_touch_row();

create trigger calendar_days_touch before update on public.calendar_days
  for each row execute function public.calendar_touch_row();
create trigger calendar_days_bump after insert or update or delete on public.calendar_days
  for each row execute function public.calendar_bump_parent();

create trigger calendar_events_touch before update on public.calendar_events
  for each row execute function public.calendar_touch_row();
create trigger calendar_events_bump after insert or update or delete on public.calendar_events
  for each row execute function public.calendar_bump_parent();

create trigger calendar_semesters_touch before update on public.calendar_semesters
  for each row execute function public.calendar_touch_row();
create trigger calendar_semesters_bump after insert or update or delete on public.calendar_semesters
  for each row execute function public.calendar_bump_parent();

-- With the bump triggers, the calendar row alone carries the revision.
create view public.calendar_revisions with (security_invoker = true) as
select id as calendar_id, updated_at::text as revision
from public.calendars;

-- Whole track in one consistent read.
create function public.calendar_bundle(p_calendar_id text) returns json
language sql stable security invoker set search_path = '' as $$
  select json_build_object(
    'revision',  (select revision from public.calendar_revisions where calendar_id = p_calendar_id),
    'days',      coalesce((select json_agg(d order by d.date) from (select date, kind, follows_weekday, instructional_day_no, label from public.calendar_days where calendar_id = p_calendar_id) d), '[]'),
    'events',    coalesce((select json_agg(e order by e.starts_on, e.id) from (select id, title, category, starts_on, ends_on, note from public.calendar_events where calendar_id = p_calendar_id) e), '[]'),
    'semesters', coalesce((select json_agg(s order by s.starts_on) from (select academic_year, term, starts_on, ends_on from public.calendar_semesters where calendar_id = p_calendar_id) s), '[]')
  );
$$;

-- ── Access: anyone may read, nobody may write through the API ───────────────

alter table public.calendars          enable row level security;
alter table public.calendar_days      enable row level security;
alter table public.calendar_events    enable row level security;
alter table public.calendar_semesters enable row level security;

create policy "public read" on public.calendars          for select to anon, authenticated using (true);
create policy "public read" on public.calendar_days      for select to anon, authenticated using (true);
create policy "public read" on public.calendar_events    for select to anon, authenticated using (true);
create policy "public read" on public.calendar_semesters for select to anon, authenticated using (true);

revoke insert, update, delete, truncate on
  public.calendars, public.calendar_days, public.calendar_events, public.calendar_semesters
  from anon, authenticated;

grant select on public.calendar_revisions to anon, authenticated;
revoke execute on function public.calendar_bundle(text) from public;
grant execute on function public.calendar_bundle(text) to anon, authenticated;
revoke execute on function public.calendar_touch_row(), public.calendar_bump_parent() from public, anon, authenticated;
