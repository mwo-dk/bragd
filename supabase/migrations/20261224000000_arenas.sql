-- Club arenas: an online Tournament with no Rounds, for a fixed time. Whoever is free waits in
-- a queue and the game service pairs the queue every few seconds. Its record is a Tournament of
-- the `arena` system in `state`, each of whose Rounds is one Game, so its players, presence,
-- forfeits, spectators' Chat, watch link and bringing home are the Tournament's own.

alter table public.tournaments
  -- How long an arena runs, and when it starts; both empty for a Tournament of Rounds.
  add column arena_s integer check (arena_s between 1800 and 10800),
  add column starts_at timestamptz,
  add constraint tournaments_arena check ((arena_s is null) = (starts_at is null)),
  -- The director is never asked in an arena: nothing waits for them.
  add constraint tournaments_arena_loop check (arena_s is null or not in_loop);

create index tournaments_starting on public.tournaments (starts_at) where status = 'open' and starts_at is not null;

-- Joining has a limit, as making a Tournament has.
create trigger quota before insert on public.tournament_players
  for each row execute function bragd.quota('player', 'accepted_at', '1 day', '50', 'true');
