-- Open arenas: an arena of no Club, which anyone signed in may join within its limits. Only a
-- moderator makes one, and a moderator can remove a player from it and void their results.

-- The server's moderators. The operator names them here with the service role (SQL on the
-- database): no API role reads or writes this table, so nobody makes themselves a moderator.
create table public.moderators (
  player uuid primary key references public.profiles (id) on delete cascade,
  added_at timestamptz not null default now()
);

alter table public.moderators enable row level security;
revoke all on public.moderators from anon, authenticated;

-- An open arena has no Club. Who may join is limited by the server rating in its Variant's
-- Game family, and by how many rated Games they played there.
alter table public.tournaments
  alter column club_id drop not null,
  add constraint tournaments_open check (club_id is not null or arena_s is not null),
  add column min_rating integer check (min_rating between 0 and 4000),
  add column max_rating integer check (max_rating between 0 and 4000),
  add column min_games integer not null default 0 check (min_games between 0 and 1000),
  add constraint tournaments_limits check (min_rating is null or max_rating is null or min_rating <= max_rating);

create index tournaments_open on public.tournaments (status) where club_id is null;

-- A report from an arena goes where Chat reports go, naming the arena.
alter table public.reports
  add column tournament_id uuid references public.tournaments (id) on delete set null;

create index reports_tournament on public.reports (tournament_id) where tournament_id is not null;

grant insert (tournament_id) on public.reports to authenticated;
