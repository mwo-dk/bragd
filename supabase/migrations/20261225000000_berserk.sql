-- Berserk in a Club arena: before their first move a player may halve their own clock, and
-- then plays the Game without its increment. A win scores a point more in the arena. Only the
-- referee sets it, and only in an arena's Game; players have no grant on these columns.
--
-- `left_first` and `left_second` stay empty until the referee first charges that player's
-- clock, so an empty one is a full clock that player has not used yet.
alter table public.games
  add column berserk_first boolean not null default false,
  add column berserk_second boolean not null default false;
