-- Online Tournaments: a Club's Tournament run by the game service. The director hands it to the
-- server from their Club file; the server pairs each Round with Bragd's pairing systems, starts
-- the Games with its clocks, and records the results. Every read and write goes through the
-- game service, which checks who the caller is to the Tournament first: none of these tables is
-- granted to Supabase's API roles, so no player reaches them past the referee.

create table public.tournaments (
  id uuid primary key default gen_random_uuid(),
  -- The Club on the Bragd server whose members may join and watch.
  club_id uuid not null references public.clubs (id) on delete cascade,
  -- Empty once the director deleted their account: the server goes on running it.
  director uuid references public.profiles (id) on delete set null,
  -- The Tournament as a Club file keeps it (`bragd_clubs::tournament::Tournament`), with its
  -- `format` key (`bragd_clubs::export::FORMAT`).
  state jsonb not null,
  -- The Club's members as the director's Club file has them: `[{member, name, rating}]`.
  roster jsonb not null default '[]',
  -- One time control for the whole Tournament.
  clock_ms integer not null check (clock_ms between 60000 and 10800000),
  increment_ms integer not null default 0 check (increment_ms between 0 and 180000),
  rated boolean not null default false,
  -- Director in the loop: the server proposes each pairing and forfeit, and goes ahead on its
  -- own after `loop_s` unless the director decides first.
  in_loop boolean not null default false,
  loop_s integer not null default 300 check (loop_s between 30 and 86400),
  -- How long a player has to be there once a Round starts, before they lose by forfeit.
  absent_s integer not null default 300 check (absent_s between 60 and 3600),
  status text not null default 'open' check (status in ('open', 'running', 'paused', 'over')),
  -- When the last Round was paired, and when the server proposed the next one.
  round_started timestamptz,
  proposed_at timestamptz,
  -- The guests' invite code, and the public watch code when the director made one.
  invite text not null unique check (invite ~ '^[A-Za-z0-9_-]{8,40}$'),
  watch text unique check (watch ~ '^[A-Za-z0-9_-]{8,40}$'),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create index tournaments_club on public.tournaments (club_id);
create index tournaments_director on public.tournaments (director, created_at);
create index tournaments_running on public.tournaments (status) where status = 'running';

-- Who plays: a seat is the player's place in `state.players`. `ready` is the Round (from 1) the
-- player last said they are there for.
create table public.tournament_players (
  tournament_id uuid not null references public.tournaments (id) on delete cascade,
  seat integer not null check (seat >= 0),
  player uuid not null references public.profiles (id) on delete cascade,
  -- The Club member they are; none for a guest.
  member bigint,
  ready integer not null default 0,
  accepted_at timestamptz not null default now(),
  primary key (tournament_id, seat),
  unique (tournament_id, player)
);

create index tournament_players_player on public.tournament_players (player);

-- A Club member's Bragd server account, linked once by a director of the Club.
create table public.club_links (
  club_id uuid not null references public.clubs (id) on delete cascade,
  member bigint not null,
  player uuid not null references public.profiles (id) on delete cascade,
  primary key (club_id, member),
  unique (club_id, player)
);

create index club_links_player on public.club_links (player);

-- The spectators' Chat. A player whose Game is on neither reads it nor writes in it.
create table public.tournament_chat (
  id bigint generated always as identity primary key,
  tournament_id uuid not null references public.tournaments (id) on delete cascade,
  sender uuid references public.profiles (id) on delete set null,
  text text not null check (char_length(text) between 1 and 500 and text !~ '[[:cntrl:]]'),
  said_at timestamptz not null default now()
);

create index tournament_chat_tournament on public.tournament_chat (tournament_id, id);
create index tournament_chat_sender on public.tournament_chat (sender, said_at);

alter table public.tournaments enable row level security;
alter table public.tournament_players enable row level security;
alter table public.club_links enable row level security;
alter table public.tournament_chat enable row level security;
revoke all on public.tournaments, public.tournament_players, public.club_links, public.tournament_chat from anon, authenticated;

create trigger quota before insert on public.tournaments
  for each row execute function bragd.quota('director', 'created_at', '1 day', '5', 'true');
create trigger quota before insert on public.tournament_chat
  for each row execute function bragd.quota('sender', 'said_at', '1 minute', '30', 'true');

-- A Tournament's Games: its Round and board. A board's Game waits (`waiting`) until both players
-- are there, then the referee starts it.
alter table public.games
  add column tournament_id uuid references public.tournaments (id) on delete cascade,
  add column round integer check (round >= 1),
  add column board integer check (board >= 0),
  add constraint games_board check ((tournament_id is null) = (round is null) and (round is null) = (board is null)),
  drop constraint games_status_check,
  add constraint games_status_check check (status in ('offered', 'declined', 'cancelled', 'waiting', 'playing', 'over'));

create unique index games_tournament on public.games (tournament_id, round, board) where tournament_id is not null;
