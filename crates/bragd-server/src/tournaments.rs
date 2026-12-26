//! Online Tournaments: a Club's Tournament that the game service runs. The director hands it
//! over from their Club file; the service pairs each Round with Bragd's pairing systems (through
//! `bragd_clubs::tournament`, as over the board), starts each board's Game once both players are
//! there, and records the results as the Games end.
//!
//! Time is the database's: how long a Round or a proposal has waited is read from its clock
//! (`api::NOW`), and the service moves a Tournament on whenever someone looks at it and on its
//! own every few seconds ([`Service::tick`]). A test gives the tick an exact moment instead
//! ([`Service::tick_at`]), so no real time passes in its proof.
//!
//! An arena (`System::Arena`) has no Rounds: it runs for a fixed time from its start, and
//! every tick pairs whoever is free and there ([`pairing::arena`]). Each of its Rounds is one
//! Game, in the order paired, scored with streaks (`bragd_clubs::arena`). Its players, presence,
//! forfeits, Chat and watch link are a Tournament's.
//!
//! Who may do what:
//! - the director: start, pause, approve a proposal, change a pairing, correct a result, link
//!   Club members to their accounts, make the public watch link;
//! - a linked member of the Club, or a guest with the invite code: join, after accepting the
//!   rules; say they are there; withdraw;
//! - members of the Club and the players: watch every board, and talk in the spectators' Chat
//!   while their own Game is not on.

use bragd_clubs::export::FORMAT;
use bragd_clubs::tournament::{Game as Board, Outcome, Player, Round, Status, System, Tournament};
use postgres::Transaction;
use serde_json::{Value, json};

use crate::api::{Error, Game, NOW, Res, Service, clock, text};
use crate::db;
use crate::jwt::Caller;

/// Who the log names for what the server did on its own.
const SERVER: &str = "Bragd server";

/// The largest roster a director hands over.
const ROSTER: usize = 2000;

impl From<bragd_clubs::club::Error> for Error {
    fn from(e: bragd_clubs::club::Error) -> Error {
        match e {
            // The text key of why, which Bragd shows in the user's language.
            bragd_clubs::club::Error::Invalid(key) => Error(409, key),
            bragd_clubs::club::Error::NoMember => Error(400, "bad_request"),
            e => {
                eprintln!("tournament: {e:?}");
                Error(500, "server")
            }
        }
    }
}

/// A Tournament as the service acts on it, locked until the transaction ends, or as read.
struct Row {
    id: uuid::Uuid,
    /// None for an open arena, which anyone signed in may join.
    club: Option<uuid::Uuid>,
    director: Option<uuid::Uuid>,
    state: Tournament,
    roster: Value,
    clock_ms: i32,
    increment_ms: i32,
    rated: bool,
    in_loop: bool,
    loop_s: i32,
    absent_s: i32,
    status: String,
    /// Seconds since the last Round was paired, and since the next one was proposed.
    since_round: Option<i64>,
    since_proposed: Option<i64>,
    invite: String,
    watch: Option<String>,
    /// An arena's length in seconds; none for a Tournament of Rounds.
    arena_s: Option<i32>,
    /// Seconds since an arena's start, less than 0 before it.
    since_start: Option<i64>,
    /// Who may join: the server rating in the Variant's Family, and rated Games played there.
    min_rating: Option<i32>,
    max_rating: Option<i32>,
    min_games: i32,
    /// The state and status as stored, so that saving what did not change writes nothing.
    stored: (Value, String),
}

fn parse(mut v: Value) -> Result<Tournament, Error> {
    FORMAT.upgrade(&mut v).map_err(|_| Error(409, "format"))?;
    serde_json::from_value(v).map_err(|_| Error(400, "bad_request"))
}

fn stamped(t: &Tournament) -> Value {
    let mut v = serde_json::to_value(t).unwrap_or_default();
    FORMAT.stamp(&mut v);
    v
}

fn uuid_of(s: &str) -> Result<uuid::Uuid, Error> {
    uuid::Uuid::parse_str(s).map_err(|_| Error(404, "no_tournament"))
}

impl Row {
    /// The Tournament, locked to be moved on and saved.
    fn load(tx: &mut Transaction, id: uuid::Uuid) -> Result<Row, Error> {
        Row::fetch(tx, id, true)
    }

    /// The Tournament as it is, to be seen: neither locked nor moved on, as the tick does that.
    fn read(tx: &mut Transaction, id: uuid::Uuid) -> Result<Row, Error> {
        Row::fetch(tx, id, false)
    }

    fn fetch(tx: &mut Transaction, id: uuid::Uuid, lock: bool) -> Result<Row, Error> {
        let select = format!(
            "select club_id, director, state, roster, clock_ms, increment_ms, rated, in_loop, loop_s, absent_s, status, \
             extract(epoch from {NOW} - round_started)::bigint, extract(epoch from {NOW} - proposed_at)::bigint, invite, watch, \
             arena_s, extract(epoch from {NOW} - starts_at)::bigint, min_rating, max_rating, min_games \
             from public.tournaments where id = $1{}",
            if lock { " for update" } else { "" }
        );
        let r = tx.query_opt(&select, &[&id])?.ok_or(Error(404, "no_tournament"))?;
        let state = parse(r.get(2))?;
        let status: String = r.get(10);
        Ok(Row {
            id,
            club: r.get(0),
            director: r.get(1),
            stored: (stamped(&state), status.clone()),
            state,
            roster: r.get(3),
            clock_ms: r.get(4),
            increment_ms: r.get(5),
            rated: r.get(6),
            in_loop: r.get(7),
            loop_s: r.get(8),
            absent_s: r.get(9),
            status,
            since_round: r.get(11),
            since_proposed: r.get(12),
            invite: r.get(13),
            watch: r.get(14),
            arena_s: r.get(15),
            since_start: r.get(16),
            min_rating: r.get(17),
            max_rating: r.get(18),
            min_games: r.get(19),
        })
    }

    fn save(&mut self, tx: &mut Transaction) -> Result<(), Error> {
        let now = (stamped(&self.state), self.status.clone());
        if now == self.stored {
            return Ok(());
        }
        tx.execute("update public.tournaments set state = $2, status = $3, updated_at = now() where id = $1", &[&self.id, &now.0, &now.1])?;
        self.stored = now;
        Ok(())
    }

    /// The account in each seat, `None` for a player whose account is gone, and the Round each
    /// said they are there for.
    fn seats(&self, tx: &mut Transaction) -> Result<Vec<Option<(uuid::Uuid, i32)>>, Error> {
        let mut out = vec![None; self.state.players.len()];
        for r in tx.query("select seat, player, ready from public.tournament_players where tournament_id = $1", &[&self.id])? {
            if let Some(s) = out.get_mut(r.get::<_, i32>(0) as usize) {
                *s = Some((r.get(1), r.get(2)));
            }
        }
        Ok(out)
    }

    fn arena(&self) -> bool {
        self.arena_s.is_some()
    }

    /// What seat `p` saying they are there now is there for: the Round under way, or else the
    /// next. In an arena, their own Game by number (from 1): the one waiting for them, or else
    /// the next one they are paired for.
    fn here_for(&self, p: usize) -> i32 {
        if self.arena() {
            let pending = self.state.played.iter().any(|r| r.games.iter().any(|g| g.result.is_none() && (g.white == p || g.black == p)));
            return self.needs(self.state.played.len(), p) + i32::from(!pending);
        }
        let n = self.state.played.len();
        if self.state.played.last().is_some_and(|r| !r.complete()) { n as i32 } else { n as i32 + 1 }
    }

    /// What seat `p` must have said they are there for to play in Round `r` (from 0), or in an
    /// arena in the Rounds up to `r`: the Round, or in an arena their Games by then.
    fn needs(&self, r: usize, p: usize) -> i32 {
        if !self.arena() {
            return r as i32 + 1;
        }
        self.state.played.iter().take(r + 1).filter(|x| x.games.iter().any(|g| g.white == p || g.black == p)).count() as i32
    }

    /// Moves the Tournament on as far as it goes now: results of the Games that ended, Games
    /// whose players are both there started, absent players' forfeits, and the next Round paired
    /// or proposed. With `now`, the director has approved what was proposed.
    fn advance(&mut self, tx: &mut Transaction, now: bool) -> Result<(), Error> {
        if self.arena() {
            return self.advance_arena(tx);
        }
        if !matches!(self.status.as_str(), "running" | "paused") {
            return self.save(tx);
        }
        if let Some(last) = self.state.played.len().checked_sub(1) {
            self.settle(tx, last, now)?;
        }
        if self.status == "running" && self.state.played.last().is_none_or(|r| r.complete()) {
            if self.state.over() {
                self.status = "over".into();
            } else if self.state.propose().is_ok() {
                if !self.in_loop || now || self.since_proposed.is_some_and(|s| s >= i64::from(self.loop_s)) {
                    self.pair(tx)?;
                } else if self.since_proposed.is_none() {
                    tx.execute("update public.tournaments set proposed_at = now() where id = $1", &[&self.id])?;
                    self.since_proposed = Some(0);
                }
            }
        }
        self.save(tx)
    }

    /// An arena moved on: it starts at its time; the results of the Games that ended, and the
    /// forfeits due; then, until its time is up, whoever is free and there paired. Once its
    /// time is up and its last Games are played out it is over.
    fn advance_arena(&mut self, tx: &mut Transaction) -> Result<(), Error> {
        if self.status == "open" && self.since_start.is_some_and(|s| s >= 0) {
            self.status = "running".into();
        }
        if self.status != "running" {
            return self.save(tx);
        }
        for r in 0..self.state.played.len() {
            if !self.state.played[r].complete() {
                self.settle(tx, r, false)?;
            }
        }
        if self.since_start.unwrap_or(0) < i64::from(self.arena_s.unwrap_or(0)) {
            self.pair_arena(tx)?;
        } else if self.state.played.iter().all(Round::complete) {
            self.status = "over".into();
            // Its record's every Round is played: it can be rated, as any Tournament.
            self.state.rounds = self.state.played.len() as u32;
        }
        self.save(tx)
    }

    /// Pairs an arena's queue: the players checked in, there, and not playing, by score and
    /// rating. Both are there, so each Game starts at once.
    fn pair_arena(&mut self, tx: &mut Transaction) -> Result<(), Error> {
        let seats = self.seats(tx)?;
        let games: Vec<Board> = self.state.played.iter().flat_map(|r| r.games.iter().copied()).collect();
        let scores = bragd_clubs::arena::scores(self.state.players.len(), &games);
        let mut queue = vec![];
        for (p, seat) in seats.iter().enumerate() {
            let Some((_, ready)) = seat else { continue };
            let mine: Vec<&Board> = games.iter().filter(|g| g.white == p || g.black == p).collect();
            if self.state.players[p].status != Status::Here || mine.iter().any(|g| g.result.is_none()) || *ready < self.here_for(p) {
                continue;
            }
            queue.push(pairing::arena::Waiting {
                id: p,
                score: scores[p].points,
                rating: self.state.players[p].rating,
                last: mine.last().map(|g| if g.white == p { g.black } else { g.white }),
                whites: mine.iter().map(|g| if g.white == p { 1 } else { -1 }).sum(),
            });
        }
        if queue.len() < 2 {
            return Ok(());
        }
        let account = |p: usize| seats[p].map(|(a, _)| a).unwrap_or_default();
        let ids: Vec<uuid::Uuid> = queue.iter().map(|w| account(w.id)).collect();
        let blocks: Vec<(uuid::Uuid, uuid::Uuid)> = tx
            .query("select blocker, blocked from public.blocks where blocker = any($1) and blocked = any($1)", &[&ids])?
            .iter()
            .map(|r| (r.get(0), r.get(1)))
            .collect();
        let apart = |a: usize, b: usize| blocks.iter().any(|&(x, y)| (x, y) == (account(a), account(b)) || (y, x) == (account(a), account(b)));
        for (w, b) in pairing::arena::pair(&queue, apart) {
            self.state.played.push(Round { games: vec![Board { white: w, black: b, result: None, handicap: 0, playoff: None, berserk: [false; 2] }], ..Round::default() });
            let r = self.state.played.len() as i32;
            let id = self.board_game(tx, r, 0, 0, [account(w), account(b)], None)?;
            Game::load(tx, id)?.start(tx)?;
        }
        Ok(())
    }

    /// The results of Round `last`'s boards (from 0) whose Games ended, and what is due for the
    /// others.
    fn settle(&mut self, tx: &mut Transaction, last: usize, now: bool) -> Result<(), Error> {
        let round = last as i32 + 1;
        let seats = self.seats(tx)?;
        let games = tx.query(
            &format!(
                "select distinct on (board) board, id, status, coalesce(result, ''), coalesce(reason, ''), variant, initial, match_game, \
                 extract(epoch from {NOW} - created_at)::bigint, berserk_first, berserk_second \
                 from public.games where tournament_id = $1 and round = $2 order by board, match_game desc"
            ),
            &[&self.id, &round],
        )?;
        let swap = black_first(&self.state.variant);
        let wait = i64::from(self.absent_s) + if self.in_loop && !now { i64::from(self.loop_s) } else { 0 };
        // An arena's Games each wait from when they were paired.
        let (arena, running, since_round) = (self.arena(), self.status == "running", self.since_round);
        let absent_due = |r: &postgres::Row| running && if arena { Some(r.get::<_, i64>(8)) } else { since_round }.is_some_and(|s| s >= wait);
        for b in 0..self.state.played[last].games.len() {
            let g = self.state.played[last].games[b];
            if g.result.is_some() {
                continue;
            }
            let row = games.iter().find(|r| r.get::<_, i32>(0) == b as i32);
            let outcome = match row {
                // A player deleted their account, and the Game with it.
                None => match (seats[g.white].is_some(), seats[g.black].is_some()) {
                    (true, false) => Outcome::WhiteForfeit,
                    (false, true) => Outcome::BlackForfeit,
                    _ => Outcome::DoubleForfeit,
                },
                Some(r) => {
                    let id: uuid::Uuid = r.get(1);
                    let absent_due = absent_due(r);
                    match r.get::<_, &str>(2) {
                        // A match game the rules ended: the match goes on until someone has its points.
                        "over" if self.state.match_to.is_some_and(|n| n > 1) && r.get::<_, &str>(3).ends_with(" points") => {
                            match self.match_on(tx, round, b, r.get(7))? {
                                Some(o) => o,
                                None => continue,
                            }
                        }
                        "over" => colours(
                            swap,
                            outcome(r.get(3), r.get(4), || winner(tx, id, r.get(5), r.get(6))),
                        ),
                        // A player who left lets their clock run out.
                        "playing" => {
                            let game = Game::load(tx, id)?;
                            let Some(side) = game.flagged() else { continue };
                            game.end(tx, Some(1 - side), "time")?;
                            colours(swap, if side == 0 { Outcome::Black } else { Outcome::White })
                        }
                        "waiting" => {
                            let there = |p: usize| seats[p].is_some_and(|(_, ready)| ready >= self.needs(last, p));
                            if there(g.white) && there(g.black) {
                                Game::load(tx, id)?.start(tx)?;
                                continue;
                            }
                            if !absent_due {
                                continue;
                            }
                            let o = match (there(g.white), there(g.black)) {
                                (true, false) => Outcome::WhiteForfeit,
                                (false, true) => Outcome::BlackForfeit,
                                _ => Outcome::DoubleForfeit,
                            };
                            forfeit(tx, id, colours(swap, o), "absent")?;
                            // Left out of later Rounds until they say they are there again.
                            for (p, gone) in [(g.white, o != Outcome::WhiteForfeit), (g.black, o != Outcome::BlackForfeit)] {
                                if gone {
                                    self.state.set_status(SERVER, p, Status::Away)?;
                                }
                            }
                            o
                        }
                        _ => continue,
                    }
                }
            };
            // Who went berserk in an arena's Game, by colour, for its score.
            if let Some(r) = row.filter(|_| arena) {
                let mut berserk = [r.get::<_, bool>(9), r.get(10)];
                if swap {
                    berserk.swap(0, 1);
                }
                self.state.played[last].games[b].berserk = berserk;
            }
            self.state.set_result(SERVER, last, b, Some(outcome), "")?;
        }
        Ok(())
    }

    /// Pairs the next Round and makes its boards' Games, each waiting for its two players.
    fn pair(&mut self, tx: &mut Transaction) -> Result<(), Error> {
        self.state.pair_next()?;
        self.make_games(tx)?;
        tx.execute("update public.tournaments set round_started = now(), proposed_at = null where id = $1", &[&self.id])?;
        self.since_round = Some(0);
        self.since_proposed = None;
        Ok(())
    }

    fn make_games(&mut self, tx: &mut Transaction) -> Result<(), Error> {
        let seats = self.seats(tx)?;
        let last = self.state.played.len() - 1;
        for b in 0..self.state.played[last].games.len() {
            let g = self.state.played[last].games[b];
            match (seats[g.white], seats[g.black]) {
                (Some((w, _)), Some((k, _))) => {
                    // Go's handicap: the weaker player, Black, has the stones and White moves first.
                    let initial = bragd_games::go_handicap(&self.state.variant, g.handicap).ok().flatten();
                    self.board_game(tx, last as i32 + 1, b, 0, [w, k], initial.as_deref())?;
                }
                // A seat whose account is gone loses the board at once.
                (w, k) => {
                    let o = match (w.is_some(), k.is_some()) {
                        (true, false) => Outcome::WhiteForfeit,
                        (false, true) => Outcome::BlackForfeit,
                        _ => Outcome::DoubleForfeit,
                    };
                    self.state.set_result(SERVER, last, b, Some(o), "")?;
                }
            }
        }
        Ok(())
    }

    /// Makes game `n` of Round `round`'s (from 1) board `b` between `players` (White's account,
    /// then Black's), waiting for them, seated as the Variant seats its colours.
    #[allow(clippy::too_many_arguments, reason = "where the Game goes, who plays it and how it begins")]
    fn board_game(&self, tx: &mut Transaction, round: i32, b: usize, n: i32, players: [uuid::Uuid; 2], initial: Option<&str>) -> Result<uuid::Uuid, Error> {
        let [first, second] = if black_first(&self.state.variant) { [players[1], players[0]] } else { players };
        Ok(tx
            .query_one(
                "insert into public.games (first, second, challenger, variant, clock_ms, increment_ms, rated, status, tournament_id, round, board, match_game, initial) \
                 values ($1, $2, $1, $3, $4, $5, $6, 'waiting', $7, $8, $9, $10, $11) returning id",
                &[&first, &second, &self.state.variant, &self.clock_ms, &self.increment_ms, &self.rated, &self.id, &round, &(b as i32), &n, &initial],
            )?
            .get(0))
    }

    /// A backgammon match on board `b`, whose game `n` the rules just ended: its result once a
    /// player has the match's points, or else the next game, begun at once (the Crawford game
    /// first, the first time a player is a point short).
    fn match_on(&mut self, tx: &mut Transaction, round: i32, b: usize, n: i32) -> Result<Option<Outcome>, Error> {
        let to = self.state.match_to.unwrap_or(1);
        let (score, crawford_played) = match_score(tx, self.id, round, b)?;
        if let Some(w) = (0..2).find(|&i| score[i] >= to) {
            return Ok(Some(colours(black_first(&self.state.variant), if w == 0 { Outcome::White } else { Outcome::Black })));
        }
        let g = self.state.played[round as usize - 1].games[b];
        let seats = self.seats(tx)?;
        let (Some((w, _)), Some((k, _))) = (seats[g.white], seats[g.black]) else { return Ok(None) };
        let crawford = !crawford_played && score.contains(&(to - 1));
        let id = self.board_game(tx, round, b, n + 1, [w, k], crawford.then_some("crawford"))?;
        Game::load(tx, id)?.start(tx)?;
        Ok(None)
    }

    /// The Round (from 0) and board where seat `p` plays and has no result yet, and its Game:
    /// in the last Round, or in an arena in any.
    fn pending_board(&self, tx: &mut Transaction, p: usize) -> Result<Option<(usize, usize, Option<BoardGame>)>, Error> {
        let pending = |r: &Round| r.games.iter().position(|g| g.result.is_none() && (g.white == p || g.black == p));
        let found = if self.arena() {
            self.state.played.iter().enumerate().rev().find_map(|(r, x)| pending(x).map(|b| (r, b)))
        } else {
            self.state.played.len().checked_sub(1).and_then(|r| pending(&self.state.played[r]).map(|b| (r, b)))
        };
        let Some((last, b)) = found else { return Ok(None) };
        let game = tx
            .query_opt(
                "select id, status from public.games where tournament_id = $1 and round = $2 and board = $3 order by match_game desc limit 1",
                &[&self.id, &(last as i32 + 1), &(b as i32)],
            )?
            .map(|r| (r.get(0), r.get(1)));
        Ok(Some((last, b, game)))
    }

    /// The name of the account `who`, as the log names them.
    fn name(tx: &mut Transaction, who: uuid::Uuid) -> Result<String, Error> {
        Ok(tx.query_opt("select name from public.profiles where id = $1", &[&who])?.map_or_else(|| SERVER.to_string(), |r| r.get(0)))
    }
}

/// A board's Game and its status.
type BoardGame = (uuid::Uuid, String);

/// A board's result from its Game's: a forfeit when nobody played it, otherwise who won.
/// `winner` reads the rules' winner from the moves, for a Family's own score such as go's.
fn outcome(result: &str, reason: &str, winner: impl FnOnce() -> Option<u8>) -> Outcome {
    let forfeit = matches!(reason, "absent" | "withdrawn");
    match (result, forfeit) {
        ("0-0", _) => Outcome::DoubleForfeit,
        ("1-0", true) => Outcome::WhiteForfeit,
        ("0-1", true) => Outcome::BlackForfeit,
        ("1-0", false) => Outcome::White,
        ("0-1", false) => Outcome::Black,
        ("½-½", _) => Outcome::Draw,
        _ => match winner() {
            Some(0) => Outcome::White,
            Some(_) => Outcome::Black,
            None => Outcome::Draw,
        },
    }
}

/// Whether the Variant seats Black first (go): its Game's first seat is the board's Black.
fn black_first(variant: &str) -> bool {
    bragd_games::variant(variant).is_ok_and(|v| v.info().sides[0] == "Black")
}

/// `o` with White and Black swapped when `swap`: a board's result from its Game's seats, or
/// the other way.
fn colours(swap: bool, o: Outcome) -> Outcome {
    match (swap, o) {
        (false, o) => o,
        (true, Outcome::White) => Outcome::Black,
        (true, Outcome::Black) => Outcome::White,
        (true, Outcome::WhiteForfeit) => Outcome::BlackForfeit,
        (true, Outcome::BlackForfeit) => Outcome::WhiteForfeit,
        (true, o) => o,
    }
}

/// The seat whose rules' win the Game `id` is, from its moves.
fn winner(tx: &mut Transaction, id: uuid::Uuid, variant: &str, initial: Option<&str>) -> Option<u8> {
    let entries: Vec<String> = tx.query("select entry from public.moves where game_id = $1 order by ply", &[&id]).ok()?.iter().map(|m| m.get(0)).collect();
    bragd_games::replay(variant, initial, &entries).ok()?.outcome?.winner.map(|w| w.index)
}

/// A backgammon match's score on a board, by seat, from the points of its games that the rules
/// ended, and whether its Crawford game was played.
fn match_score(tx: &mut Transaction, tournament: uuid::Uuid, round: i32, board: usize) -> Result<([u32; 2], bool), Error> {
    let games = tx.query(
        "select id, coalesce(result, ''), variant, initial from public.games where tournament_id = $1 and round = $2 and board = $3 and status = 'over' order by match_game",
        &[&tournament, &round, &(board as i32)],
    )?;
    let mut score = [0, 0];
    let mut crawford = false;
    for g in &games {
        let initial: Option<String> = g.get(3);
        crawford |= initial.as_deref().is_some_and(|i| i.ends_with("crawford"));
        let points = g.get::<_, &str>(1).strip_suffix(" points").and_then(|p| p.parse::<u32>().ok());
        if let (Some(p), Some(w)) = (points, winner(tx, g.get(0), g.get(2), initial.as_deref())) {
            score[usize::from(w)] += p;
        }
    }
    Ok((score, crawford))
}

/// Ends a Game nobody played, or that the director decided, with `o`; never rated.
fn forfeit(tx: &mut Transaction, game: uuid::Uuid, o: Outcome, reason: &str) -> Result<(), Error> {
    let result = match o {
        Outcome::White | Outcome::WhiteForfeit => "1-0",
        Outcome::Black | Outcome::BlackForfeit => "0-1",
        Outcome::Draw => "½-½",
        Outcome::DoubleForfeit => "0-0",
    };
    tx.execute(
        "update public.games set status = 'over', result = $2, reason = $3, draw_offer = null, clock_side = null, updated_at = now() where id = $1",
        &[&game, &result, &reason],
    )?;
    Ok(())
}

/// What the caller is to a Tournament.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Seen {
    director: bool,
    seat: Option<usize>,
    /// A member of its Club on the Bragd server.
    member: bool,
    /// Through the public watch link only.
    public: bool,
    /// One of the server's moderators, whom the operator names in `public.moderators`.
    moderator: bool,
}

impl Seen {
    fn of(tx: &mut Transaction, t: &Row, who: uuid::Uuid) -> Result<Seen, Error> {
        let seat = tx
            .query_opt("select seat from public.tournament_players where tournament_id = $1 and player = $2", &[&t.id, &who])?
            .map(|r| r.get::<_, i32>(0) as usize);
        let member = tx.query_opt("select 1 from public.club_members where club_id = $1 and member = $2", &[&t.club, &who])?.is_some();
        let moderator = moderator(tx, who)?;
        // An open arena is anyone's to see, and its moderators run it.
        let open = t.club.is_none();
        let seen = Seen { director: t.director == Some(who) || (open && moderator), seat, member, public: false, moderator };
        if !(open || seen.director || seen.member || seen.seat.is_some()) {
            return Err(Error(404, "no_tournament"));
        }
        Ok(seen)
    }
}

/// Whether `who` is one of the server's moderators. Only the operator writes that table.
fn moderator(tx: &mut Transaction, who: uuid::Uuid) -> Result<bool, Error> {
    Ok(tx.query_opt("select 1 from public.moderators where player = $1", &[&who])?.is_some())
}

pub(crate) fn route(svc: &Service, caller: &Caller, method: &str, rest: &[&str], body: &Value) -> Res {
    svc.pool.as_user(caller, |tx| {
        // Every Tournament table is the service's own: the caller's role reads none of them.
        db::referee(tx)?;
        let me = caller.id;
        match (method, rest) {
            ("GET", []) => list(tx, me),
            ("POST", []) => create(tx, me, body),
            ("GET", ["invite", code]) => {
                let id: uuid::Uuid = tx.query_opt("select id from public.tournaments where invite = $1", &[code])?.ok_or(Error(404, "no_tournament"))?.get(0);
                let t = Row::read(tx, id)?;
                Ok(json!({ "id": id.to_string(), "name": t.state.name, "rules": rules(&t) }))
            }
            ("GET", [id]) => {
                let t = Row::read(tx, uuid_of(id)?)?;
                let seen = Seen::of(tx, &t, me)?;
                view(tx, &t, seen, Some(me))
            }
            ("POST", [id, "join"]) => {
                let mut t = Row::load(tx, uuid_of(id)?)?;
                join(tx, &mut t, me, body)?;
                t.advance(tx, false)?;
                let seen = Seen::of(tx, &t, me)?;
                view(tx, &t, seen, Some(me))
            }
            ("POST", [id, what]) => {
                let mut t = Row::load(tx, uuid_of(id)?)?;
                let seen = Seen::of(tx, &t, me)?;
                t.advance(tx, false)?;
                let approved = act(tx, &mut t, seen, me, what, body)?;
                t.advance(tx, approved)?;
                view(tx, &t, seen, Some(me))
            }
            _ => Err(Error(404, "not_found")),
        }
    })
}

/// `GET /v1/watch/<code>`: the Tournament whose public watch link it is, read only.
pub(crate) fn watch(svc: &Service, code: &str) -> Res {
    svc.pool.as_service(|tx| {
        let id: uuid::Uuid = tx.query_opt("select id from public.tournaments where watch = $1", &[&code])?.ok_or(Error(404, "no_tournament"))?.get(0);
        let t = Row::read(tx, id)?;
        view(tx, &t, Seen { director: false, seat: None, member: false, public: true, moderator: false }, None)
    })
}

impl Service {
    /// Moves on every Tournament under way: the forfeits and the next Rounds that are due, and
    /// the flags of players who left. The service calls it every few seconds.
    pub fn tick(&self) -> Result<usize, Error> {
        self.tick_at(None)
    }

    /// The tick as if it were `at`, for how long things have waited; `None` is the database's
    /// own clock. A test sets the moment exactly, so its proof needs no real time to pass.
    pub fn tick_at(&self, at: Option<std::time::SystemTime>) -> Result<usize, Error> {
        let at = |tx: &mut Transaction| -> Result<(), Error> {
            if let Some(at) = at {
                tx.execute("select set_config('bragd.now', $1::timestamptz::text, true)", &[&at])?;
            }
            Ok(())
        };
        let ids: Vec<uuid::Uuid> = self.pool.as_service(|tx| {
            at(tx)?;
            let due = format!("select id from public.tournaments where status = 'running' or (status = 'open' and starts_at <= {NOW})");
            Ok::<_, Error>(tx.query(&due, &[])?.iter().map(|r| r.get(0)).collect())
        })?;
        for &id in &ids {
            // One Tournament that cannot move on holds up none of the others.
            if let Err(e) = self.pool.as_service(|tx| {
                at(tx)?;
                Row::load(tx, id)?.advance(tx, false)
            }) {
                eprintln!("tournament {id}: {e:?}");
            }
        }
        Ok(ids.len())
    }
}

/// The Tournaments of the caller's Clubs on the server, and those they play in.
fn list(tx: &mut Transaction, me: uuid::Uuid) -> Res {
    let rows = tx.query(
        "select t.id, t.state ->> 'name', t.status, c.name, t.state ->> 'variant', \
         exists (select 1 from public.tournament_players p where p.tournament_id = t.id and p.player = $1), coalesce(t.director = $1, false), t.arena_s is not null \
         from public.tournaments t left join public.clubs c on c.id = t.club_id \
         where t.club_id is null or t.director = $1 or exists (select 1 from public.club_members m where m.club_id = t.club_id and m.member = $1) \
         or exists (select 1 from public.tournament_players p where p.tournament_id = t.id and p.player = $1) \
         order by t.status = 'over', t.created_at desc limit 50",
        &[&me],
    )?;
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({ "id": r.get::<_, uuid::Uuid>(0).to_string(), "name": r.get::<_, Option<String>>(1), "status": r.get::<_, String>(2),
                "club": r.get::<_, Option<String>>(3), "open": r.get::<_, Option<String>>(3).is_none(), "variant": r.get::<_, Option<String>>(4), "joined": r.get::<_, bool>(5), "director": r.get::<_, bool>(6), "arena": r.get::<_, bool>(7) })
        })
        .collect();
    Ok(json!({ "tournaments": list }))
}

/// Minutes in a body field, within `range`, or `default` when it is missing.
fn minutes(body: &Value, field: &str, default: i64, range: std::ops::RangeInclusive<i64>) -> Result<i32, Error> {
    let m = body.get(field).map_or(Some(default), Value::as_i64).ok_or(Error(400, "bad_request"))?;
    if !range.contains(&m) {
        return Err(Error(400, "bad_request"));
    }
    Ok(m as i32)
}

/// `POST /v1/tournaments`: the director hands a Tournament of their Club file to the server, for
/// the members of the server's Club `club`. Only what the Tournament is (its name, system, Rounds,
/// tiebreaks, Variant) is taken: the players join themselves.
fn create(tx: &mut Transaction, me: uuid::Uuid, body: &Value) -> Res {
    // An open arena, of no Club: only a moderator makes one.
    let open = body["open"].as_bool().unwrap_or(false);
    let club = if open {
        if !moderator(tx, me)? {
            return Err(Error(403, "not_moderator"));
        }
        None
    } else {
        let club = uuid::Uuid::parse_str(text(body, "club")?).map_err(|_| Error(404, "no_club"))?;
        tx.query_opt("select 1 from public.club_members where club_id = $1 and member = $2", &[&club, &me])?.ok_or(Error(404, "no_club"))?;
        Some(club)
    };
    let given = parse(body["tournament"].clone())?;
    let arena = given.system == System::Arena;
    if open && !arena {
        return Err(Error(400, "bad_request"));
    }
    // Who may join, by server rating; the table's checks keep them in range.
    let limit = |field: &str| body.get(field).and_then(Value::as_i64).map(|v| i32::try_from(v).map_err(|_| Error(400, "bad_request"))).transpose();
    let (min_rating, max_rating) = (limit("min_rating")?, limit("max_rating")?);
    let min_games = limit("min_games")?.unwrap_or(0);
    let mut t = Tournament::new(&given.name, given.system, given.rounds, &given.date)?;
    // An arena pairs as players are free: go's handicaps go by a pairing's Round, so not there.
    t.set_game(&given.variant, given.handicap.filter(|_| !arena), given.match_to)?;
    t.place = given.place.chars().filter(|c| !c.is_control()).take(100).collect();
    if !arena {
        t.tiebreaks = given.tiebreaks;
    }
    t.white_first = given.white_first;
    t.arbiter = Row::name(tx, me)?;
    let roster: Vec<Value> = body["roster"]
        .as_array()
        .filter(|_| !open)
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let name = m["name"].as_str().filter(|n| bragd_clubs::tournament::name_ok(n)).ok_or(Error(400, "bad_request"))?;
            let member = m["member"].as_i64().ok_or(Error(400, "bad_request"))?;
            let rating = m["rating"].as_u64().unwrap_or(0).min(4000);
            Ok(json!({ "member": member, "name": name.trim(), "rating": rating }))
        })
        .collect::<Result<_, Error>>()?;
    if roster.len() > ROSTER {
        return Err(Error(400, "bad_request"));
    }
    let clock = minutes(body, "minutes", -1, 1..=180)? * 60_000;
    let increment = minutes(body, "increment", 0, 0..=180)? * 1000;
    let loop_s = minutes(body, "loop_minutes", 5, 1..=1440)? * 60;
    let absent_s = minutes(body, "absent_minutes", 5, 1..=60)? * 60;
    let in_loop = body["in_loop"].as_bool().unwrap_or(false);
    // An arena: how long it runs, and when it starts (seconds since 1970), from now to 30 days on.
    let (arena_s, starts_at) = if arena {
        let starts = body["starts_at"].as_i64().ok_or(Error(400, "bad_request"))?;
        let soon: bool = tx.query_one("select to_timestamp($1::bigint) between now() - interval '1 minute' and now() + interval '30 days'", &[&starts])?.get(0);
        if !soon || in_loop {
            return Err(Error(400, "bad_request"));
        }
        (Some(minutes(body, "arena_minutes", -1, 30..=180)? * 60), Some(starts))
    } else {
        (None, None)
    };
    let invite = crate::friends::code();
    let id: uuid::Uuid = tx
        .query_one(
            "insert into public.tournaments (club_id, director, state, roster, clock_ms, increment_ms, rated, in_loop, loop_s, absent_s, invite, arena_s, starts_at, min_rating, max_rating, min_games) \
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, to_timestamp($13::bigint), $14, $15, $16) returning id",
            &[
                &club,
                &me,
                &stamped(&t),
                &json!(roster),
                &clock,
                &increment,
                &body["rated"].as_bool().unwrap_or(false),
                &in_loop,
                &loop_s,
                &absent_s,
                &invite,
                &arena_s,
                &starts_at,
                &min_rating,
                &max_rating,
                &min_games,
            ],
        )?
        .get(0);
    Ok(json!({ "id": id.to_string(), "invite": invite }))
}

/// What a player accepts on joining: the time control, rated or not, the Director in the loop,
/// and the absence rules.
fn rules(t: &Row) -> Value {
    json!({
        "variant": t.state.variant, "system": t.state.system, "rounds": t.state.rounds,
        "minutes": t.clock_ms / 60_000, "increment": t.increment_ms / 1000, "rated": t.rated,
        "in_loop": t.in_loop, "loop_minutes": t.loop_s / 60, "absent_minutes": t.absent_s / 60,
        "arena_minutes": t.arena_s.map(|s| s / 60),
        "open": t.club.is_none(), "min_rating": t.min_rating, "max_rating": t.max_rating, "min_games": t.min_games,
    })
}

/// `join`: a Club member linked to their account, or a guest with the invite code, joins after
/// accepting the rules, and is there for the next Round.
fn join(tx: &mut Transaction, t: &mut Row, me: uuid::Uuid, body: &Value) -> Result<(), Error> {
    if body["accept"].as_bool() != Some(true) {
        return Err(Error(400, "rules"));
    }
    if t.status == "over" {
        return Err(Error(409, "not_now"));
    }
    if tx.query_opt("select 1 from public.tournament_players where tournament_id = $1 and player = $2", &[&t.id, &me])?.is_some() {
        return Err(Error(409, "joined"));
    }
    let linked: Option<i64> = tx.query_opt("select member from public.club_links where club_id = $1 and player = $2", &[&t.club, &me])?.map(|r| r.get(0));
    let in_club = tx.query_opt("select 1 from public.club_members where club_id = $1 and member = $2", &[&t.club, &me])?.is_some();
    let member = linked.filter(|_| in_club);
    let invited = body["invite"].as_str().is_some_and(|c| c == t.invite);
    let open = t.club.is_none();
    if member.is_none() && !invited && !open {
        return Err(Error(403, if in_club { "not_linked" } else { "refused" }));
    }
    // The server rating in the Variant's Family, and the rated Games played there.
    let family = bragd_games::variant(&t.state.variant).map_err(|_| Error(500, "server"))?.family().key();
    let (server_rating, games) = tx
        .query_opt("select rating, games from public.ratings where player = $1 and family = $2", &[&me, &family])?
        .map_or((bragd_clubs::rating::Rating::default().rating, 0), |r| (r.get::<_, f64>(0), r.get::<_, i32>(1)));
    if games < t.min_games {
        return Err(Error(403, "few_games"));
    }
    if t.min_rating.is_some_and(|m| server_rating < f64::from(m)) {
        return Err(Error(403, "rating_below"));
    }
    if t.max_rating.is_some_and(|m| server_rating > f64::from(m)) {
        return Err(Error(403, "rating_above"));
    }
    let listed = member.and_then(|m| t.roster.as_array()?.iter().find(|r| r["member"].as_i64() == Some(m)).cloned());
    let name = match &listed {
        Some(r) => r["name"].as_str().unwrap_or_default().to_string(),
        None => Row::name(tx, me)?,
    };
    let rating = if open { server_rating.round().max(0.0) as u32 } else { listed.as_ref().and_then(|r| r["rating"].as_u64()).unwrap_or(0) as u32 };
    let seat = t.state.register(Player { name, rating, member, ..Player::default() })?;
    // Checked in, and paired from the next Round; there for a Round once they say so then.
    t.state.set_status(SERVER, seat, Status::Here)?;
    tx.execute("insert into public.tournament_players (tournament_id, seat, player, member) values ($1, $2, $3, $4)", &[&t.id, &(seat as i32), &me, &member])?;
    Ok(())
}

/// A Status by its name in the Club file.
fn status(s: &str) -> Result<Status, Error> {
    serde_json::from_value(json!(s)).map_err(|_| Error(400, "bad_request"))
}

/// An action on the Tournament. Whether the director approved what the server proposed.
fn act(tx: &mut Transaction, t: &mut Row, seen: Seen, me: uuid::Uuid, what: &str, body: &Value) -> Result<bool, Error> {
    let director = || if seen.director { Ok(()) } else { Err(Error(403, "not_director")) };
    let why = || text(body, "why").map_err(|_| Error(400, "why"));
    // An arena has no Rounds to pause, propose, pair by hand or play off.
    if t.arena() && matches!(what, "pause" | "resume" | "approve" | "pairing" | "playoff") {
        return Err(Error(409, "not_now"));
    }
    match what {
        // A moderator takes a player out of an arena and voids their results: each of their
        // Games is the other player's, won by forfeit.
        "remove" => {
            if !seen.moderator {
                return Err(Error(403, "not_moderator"));
            }
            if !t.arena() {
                return Err(Error(409, "not_now"));
            }
            let why = why()?;
            let p = body["seat"].as_u64().map(|p| p as usize).filter(|&p| p < t.state.players.len()).ok_or(Error(400, "bad_request"))?;
            let who = Row::name(tx, me)?;
            withdraw(tx, t, p, &who)?;
            for r in 0..t.state.played.len() {
                let g = t.state.played[r].games[0];
                if g.white == p || g.black == p {
                    let o = if g.white == p { Outcome::BlackForfeit } else { Outcome::WhiteForfeit };
                    t.state.set_result(&who, r, 0, Some(o), why)?;
                }
            }
        }
        // The player is there: checked in again after an absence, and there for the Round.
        "ready" => {
            let p = seen.seat.ok_or(Error(403, "not_joined"))?;
            match t.state.players[p].status {
                Status::Withdrawn => return Err(Error(409, "withdrawn")),
                Status::Away => t.state.set_status(SERVER, p, Status::Here)?,
                _ => {}
            }
            tx.execute("update public.tournament_players set ready = $3 where tournament_id = $1 and seat = $2", &[&t.id, &(p as i32), &t.here_for(p)])?;
        }
        // Withdrawing: the Games played count; a Game under way is resigned, one not begun lost.
        "withdraw" => {
            let p = seen.seat.ok_or(Error(403, "not_joined"))?;
            let who = t.state.players[p].name.clone();
            withdraw(tx, t, p, &who)?;
        }
        "say" => {
            let line = text(body, "text")?;
            if seen.seat.is_some_and(|p| playing(tx, t, p).unwrap_or(true)) {
                return Err(Error(409, "playing"));
            }
            tx.execute("insert into public.tournament_chat (tournament_id, sender, text) values ($1, $2, $3)", &[&t.id, &me, &line])?;
        }
        "start" => {
            director()?;
            if t.status != "open" {
                return Err(Error(409, "not_now"));
            }
            t.status = "running".into();
            // An arena starts now, its time running from here.
            if t.arena() {
                tx.execute("update public.tournaments set starts_at = now() where id = $1", &[&t.id])?;
                t.since_start = Some(0);
                return Ok(false);
            }
            t.state.propose()?;
            // Round 1 is paired at once: the director just said so.
            return Ok(true);
        }
        "pause" => {
            director()?;
            if t.status != "running" {
                return Err(Error(409, "not_now"));
            }
            t.status = "paused".into();
        }
        "resume" => {
            director()?;
            if t.status != "paused" {
                return Err(Error(409, "not_now"));
            }
            t.status = "running".into();
            // The players of the Games not begun get their full waiting time again.
            tx.execute("update public.tournaments set round_started = now() where id = $1 and round_started is not null", &[&t.id])?;
            t.since_round = t.since_round.map(|_| 0);
        }
        // What the server proposed goes ahead now: the next Round's pairing, and the forfeits.
        "approve" => {
            director()?;
            return Ok(true);
        }
        // A new pairing of the last Round, before any of its Games began.
        "pairing" => {
            director()?;
            let why = why()?;
            let pairs: Vec<(usize, usize)> = serde_json::from_value(body["pairs"].clone()).map_err(|_| Error(400, "bad_request"))?;
            let bye: Option<usize> = serde_json::from_value(body["bye"].clone()).map_err(|_| Error(400, "bad_request"))?;
            let round = t.state.played.len() as i32;
            let begun = tx.query_one("select count(*) from public.games where tournament_id = $1 and round = $2 and status <> 'waiting'", &[&t.id, &round])?.get::<_, i64>(0);
            if begun > 0 {
                return Err(Error(409, "begun"));
            }
            let who = Row::name(tx, me)?;
            t.state.set_pairing(&who, &pairs, bye, why)?;
            tx.execute("delete from public.games where tournament_id = $1 and round = $2", &[&t.id, &round])?;
            t.make_games(tx)?;
            tx.execute("update public.tournaments set round_started = now() where id = $1", &[&t.id])?;
            t.since_round = Some(0);
        }
        // The director decides a board: a Game still on ends with it.
        "result" => {
            director()?;
            let why = why()?;
            let (round, board) = (body["round"].as_u64().unwrap_or(u64::MAX) as usize, body["board"].as_u64().unwrap_or(u64::MAX) as usize);
            let result: Option<Outcome> = serde_json::from_value(body["result"].clone()).map_err(|_| Error(400, "bad_request"))?;
            let who = Row::name(tx, me)?;
            t.state.set_result(&who, round, board, result, why)?;
            if let Some(o) = result
                && let Some(game) = tx
                    .query_opt(
                        "select id from public.games where tournament_id = $1 and round = $2 and board = $3 and status in ('waiting', 'playing') order by match_game desc limit 1",
                        &[&t.id, &(round as i32 + 1), &(board as i32)],
                    )?
                    .map(|r| r.get(0))
            {
                forfeit(tx, game, colours(black_first(&t.state.variant), o), "director")?;
            }
        }
        "playoff" => {
            director()?;
            let winner: Option<usize> = serde_json::from_value(body["winner"].clone()).map_err(|_| Error(400, "bad_request"))?;
            let who = Row::name(tx, me)?;
            let (round, board) = (body["round"].as_u64().unwrap_or(u64::MAX) as usize, body["board"].as_u64().unwrap_or(u64::MAX) as usize);
            t.state.set_playoff(&who, round, board, winner, body["why"].as_str().unwrap_or(""))?;
        }
        // The director checks a player in or out, or withdraws them.
        "status" => {
            director()?;
            let p = body["seat"].as_u64().map(|p| p as usize).filter(|&p| p < t.state.players.len()).ok_or(Error(400, "bad_request"))?;
            let s = status(text(body, "status")?)?;
            let who = Row::name(tx, me)?;
            if s == Status::Withdrawn {
                withdraw(tx, t, p, &who)?;
            } else {
                t.state.set_status(&who, p, s)?;
            }
        }
        // Links a Club member to the account of a member of the server's Club, once for the Club.
        "link" => {
            director()?;
            let member = body["member"].as_i64().ok_or(Error(400, "bad_request"))?;
            if !t.roster.as_array().is_some_and(|r| r.iter().any(|m| m["member"].as_i64() == Some(member))) {
                return Err(Error(404, "no_member"));
            }
            let name = text(body, "name")?;
            let player: uuid::Uuid = tx
                .query_opt(
                    "select p.id from public.profiles p join public.club_members m on m.member = p.id and m.club_id = $1 where p.name = $2",
                    &[&t.club, &name],
                )?
                .ok_or(Error(404, "no_user"))?
                .get(0);
            tx.execute(
                "insert into public.club_links (club_id, member, player) values ($1, $2, $3) on conflict (club_id, member) do update set player = excluded.player",
                &[&t.club, &member, &player],
            )?;
        }
        "unlink" => {
            director()?;
            let member = body["member"].as_i64().ok_or(Error(400, "bad_request"))?;
            tx.execute("delete from public.club_links where club_id = $1 and member = $2", &[&t.club, &member])?;
        }
        // The public watch link, made or taken away. Never there unless the director makes it.
        "watch" => {
            director()?;
            let code = body["on"].as_bool().unwrap_or(false).then(crate::friends::code);
            tx.execute("update public.tournaments set watch = $2 where id = $1", &[&t.id, &code])?;
            t.watch = code;
        }
        _ => return Err(Error(404, "not_found")),
    }
    Ok(false)
}

/// Withdraws seat `p`: later Rounds pair without them. Their Game under way is resigned, and a
/// Game not begun is lost; the Games played count.
fn withdraw(tx: &mut Transaction, t: &mut Row, p: usize, who: &str) -> Result<(), Error> {
    if let Some((r, b, Some((game, status)))) = t.pending_board(tx, p)? {
        let white = t.state.played[r].games[b].white == p;
        let swap = black_first(&t.state.variant);
        // The seat of the one who withdraws: White's is the first unless the Variant seats Black first.
        let seat = u8::from(white == swap);
        match status.as_str() {
            "playing" => {
                Game::load(tx, game)?.end(tx, Some(1 - seat), "resign")?;
            }
            "waiting" => forfeit(tx, game, colours(swap, if white { Outcome::BlackForfeit } else { Outcome::WhiteForfeit }), "withdrawn")?,
            _ => {}
        }
    }
    t.state.set_status(who, p, Status::Withdrawn)?;
    Ok(())
}

/// Whether seat `p` has a Game on in the last Round: waiting for them or under way.
fn playing(tx: &mut Transaction, t: &Row, p: usize) -> Result<bool, Error> {
    Ok(t.pending_board(tx, p)?.is_some_and(|(_, _, g)| g.is_some_and(|(_, s)| s == "waiting" || s == "playing")))
}

/// The Tournament as the caller sees it: its Club file record (for standings, crosstable and
/// exports, as over the board), the last Round's Games live, what is proposed, and the
/// spectators' Chat unless the caller's own Game is on.
fn view(tx: &mut Transaction, t: &Row, seen: Seen, me: Option<uuid::Uuid>) -> Res {
    // The last Round's boards, or an arena's Games still on.
    let rounds: Vec<i32> = if t.arena() {
        (0..t.state.played.len()).filter(|&r| !t.state.played[r].complete()).map(|r| r as i32 + 1).collect()
    } else {
        vec![t.state.played.len() as i32]
    };
    let rows = tx
        .query(
            "select distinct on (g.round, g.board) g.round, g.board, g.id, g.status, coalesce(g.result, ''), coalesce(g.reason, ''), g.initial, g.clock_ms, g.increment_ms, g.left_first, g.left_second, g.clock_side, \
             coalesce((extract(epoch from now() - g.turn_started) * 1000)::bigint, 0), \
             coalesce((select array_agg(m.entry order by m.ply) from public.moves m where m.game_id = g.id), '{}') \
             from public.games g where g.tournament_id = $1 and g.round = any($2) order by g.round, g.board, g.match_game desc",
            &[&t.id, &rounds],
        )?;
    let swap = black_first(&t.state.variant);
    let mut boards: Vec<Value> = vec![];
    for r in &rows {
        let (round, board) = (r.get::<_, i32>(0), r.get::<_, i32>(1));
        // A backgammon match's score so far, White's then Black's.
        let score = match t.state.match_to {
            Some(n) if n > 1 => Some(match_score(tx, t.id, round, board as usize)?.0),
            _ => None,
        };
        boards.push(json!({
            "round": round, "board": board, "game": r.get::<_, uuid::Uuid>(2).to_string(), "status": r.get::<_, String>(3),
            "result": r.get::<_, String>(4), "reason": r.get::<_, String>(5), "initial": r.get::<_, Option<String>>(6),
            "clock": clock(r.get(3), r.get(7), r.get(8), [r.get(9), r.get(10)], r.get(11), r.get(12)),
            "moves": r.get::<_, Vec<String>>(13),
            "white_seat": u8::from(swap), "score": score,
        }));
    }
    let mine = match seen.seat {
        Some(p) => playing(tx, t, p)?,
        None => false,
    };
    let chat = if seen.public || mine {
        Value::Null
    } else {
        let me = me.unwrap_or_default();
        json!(tx
            .query(
                "select p.name, coalesce(c.sender = $2, false), c.text from (select * from public.tournament_chat where tournament_id = $1 order by id desc limit 100) c \
                 left join public.profiles p on p.id = c.sender order by c.id",
                &[&t.id, &me],
            )?
            .iter()
            .map(|r| json!({ "name": r.get::<_, Option<String>>(0), "mine": r.get::<_, bool>(1), "text": r.get::<_, String>(2) }))
            .collect::<Vec<_>>())
    };
    let ready = match seen.seat {
        Some(p) => tx
            .query_opt("select ready from public.tournament_players where tournament_id = $1 and seat = $2", &[&t.id, &(p as i32)])?
            .is_some_and(|r| r.get::<_, i32>(0) >= t.here_for(p)),
        None => false,
    };
    // What waits for the director, and how long until the server goes ahead without them.
    let pairing_due = (t.in_loop && t.status == "running").then_some(t.since_proposed).flatten().map(|s| (i64::from(t.loop_s) - s).max(0));
    let forfeit_due = (t.in_loop && t.status == "running" && boards.iter().any(|b| b["status"] == "waiting"))
        .then_some(t.since_round)
        .flatten()
        .filter(|&s| s >= i64::from(t.absent_s))
        .map(|s| (i64::from(t.absent_s + t.loop_s) - s).max(0));
    // An arena's time: seconds until it starts and until no more Games are paired.
    let arena = t.arena_s.map(|len| {
        let since = t.since_start.unwrap_or(0);
        json!({ "minutes": len / 60, "starts_in": (-since).max(0), "ends_in": (i64::from(len) - since).max(0) })
    });
    let mut out = json!({
        "id": t.id.to_string(), "status": t.status, "tournament": stamped(&t.state), "rules": rules(t),
        "boards": boards, "chat": chat, "seat": seen.seat, "ready": ready, "playing": mine,
        "director": seen.director, "member": seen.member, "moderator": seen.moderator,
        "pairing_due": pairing_due, "forfeit_due": forfeit_due,
        "arena": arena,
        "blocked": t.state.can_pair().err().filter(|_| !t.arena()).map(|e| match e { bragd_clubs::club::Error::Invalid(k) => k, _ => "server" }),
    });
    // What players reported from this arena, for its moderators: the same reports as the Chat's.
    if seen.moderator {
        let reports: Vec<Value> = tx
            .query(
                "select coalesce(p.name, r.reported_name), s.seat, r.reason from public.reports r left join public.profiles p on p.id = r.reported \
                 left join public.tournament_players s on s.tournament_id = r.tournament_id and s.player = r.reported \
                 where r.tournament_id = $1 order by r.id desc limit 100",
                &[&t.id],
            )?
            .iter()
            .map(|r| json!({ "name": r.get::<_, Option<String>>(0), "seat": r.get::<_, Option<i32>>(1), "reason": r.get::<_, String>(2) }))
            .collect();
        out["reports"] = json!(reports);
    }
    if seen.director {
        let links: Vec<Value> = tx
            .query("select l.member, p.name from public.club_links l join public.profiles p on p.id = l.player where l.club_id = $1 order by l.member", &[&t.club])?
            .iter()
            .map(|r| json!({ "member": r.get::<_, i64>(0), "name": r.get::<_, String>(1) }))
            .collect();
        let accounts: Vec<String> = tx
            .query("select p.name from public.club_members m join public.profiles p on p.id = m.member where m.club_id = $1 order by p.name", &[&t.club])?
            .iter()
            .map(|r| r.get(0))
            .collect();
        out["invite"] = json!(t.invite);
        out["watch"] = json!(t.watch);
        out["roster"] = t.roster.clone();
        out["links"] = json!(links);
        out["accounts"] = json!(accounts);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boards_result_follows_its_game() {
        let never = || panic!("the result says who won");
        assert_eq!(outcome("1-0", "resign", never), Outcome::White);
        assert_eq!(outcome("0-1", "time", never), Outcome::Black);
        assert_eq!(outcome("½-½", "agreement", never), Outcome::Draw);
        assert_eq!(outcome("1-0", "absent", never), Outcome::WhiteForfeit);
        assert_eq!(outcome("0-1", "withdrawn", never), Outcome::BlackForfeit);
        assert_eq!(outcome("0-0", "absent", never), Outcome::DoubleForfeit);
        // A Family's own score: the rules say who won.
        assert_eq!(outcome("B+3.5", "score", || Some(1)), Outcome::Black);
        assert_eq!(outcome("2-0", "gammon", || Some(0)), Outcome::White);
    }
}
