-- A board of an online Tournament played as a backgammon match to more than one point is a
-- series of Games, numbered from 0; every other board has one Game, number 0.
alter table public.games
  add column match_game integer not null default 0 check (match_game >= 0);

drop index public.games_tournament;
create unique index games_tournament on public.games (tournament_id, round, board, match_game) where tournament_id is not null;
