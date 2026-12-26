//! Slices: named queries over a Library, such as "Grünfeld" or "both players 2500+". A Slice is
//! evaluated live each time it is asked for. As an option it is materialised: its Games, their
//! Sources, positions and Near-duplicates copied into a Library file of its own, to edit apart.

use std::io;
use std::path::{Path, PathBuf};

use rusqlite::params;
use rusqlite::types::Value;
use serde::{Deserialize, Serialize};

use crate::library::{Library, Result};

/// What a Slice lets through. Every field set must hold; an empty field lets everything through.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    /// Games with any of these players, as White or Black (a part of the name, any case).
    pub players: Vec<String>,
    /// ECO codes from and to, both included: `D70` to `D99` is the Grünfeld.
    pub eco_from: Option<String>,
    pub eco_to: Option<String>,
    /// Dates from and to, both included, as far as given: `1990`, `1990.06`, `1990.06.15`.
    /// Games of no known year are left out when either is set.
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    /// Both players rated at least this.
    pub rating_min: Option<u32>,
    /// `1-0`, `0-1`, `1/2-1/2`, …
    pub result: Option<String>,
    pub family: Option<String>,
    pub variant: Option<String>,
    /// Games that reach this position (its key: Polyglot for chess, `library::NewGame::keys`).
    pub position: Option<u64>,
}

/// A Slice as a Library keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slice {
    pub name: String,
    pub query: Query,
    pub materialised: bool,
    /// The Library file it was copied to, when materialised.
    pub path: Option<PathBuf>,
}

/// `q` as SQL over `games`: the condition, and its values in order. Players are looked for
/// among the names (`player_names`, made fresh first by `Library::names_fresh`), and their Games
/// found by the `white` and `black` indexes: a part of a name is never looked for in every Game.
fn condition(q: &Query) -> (String, Vec<Value>) {
    let mut parts: Vec<String> = vec![];
    let mut args: Vec<Value> = vec![];
    let names: Vec<&str> = q.players.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    if !names.is_empty() {
        let any = vec!["name LIKE ? ESCAPE '\\'"; names.len()].join(" OR ");
        parts.push(format!("(white IN (SELECT name FROM player_names WHERE {any}) OR black IN (SELECT name FROM player_names WHERE {any}))"));
        let likes: Vec<Value> = names.iter().map(|n| Value::Text(format!("%{}%", n.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))).collect();
        args.extend(likes.clone());
        args.extend(likes);
    }
    let mut text = |sql: &str, v: &Option<String>| {
        if let Some(v) = v.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            parts.push(sql.to_string());
            args.push(Value::Text(v.to_string()));
        }
    };
    text("(eco != '' AND eco >= ?)", &q.eco_from);
    text("(eco != '' AND eco <= ?)", &q.eco_to);
    text("result = ?", &q.result);
    text("family = ?", &q.family);
    text("variant = ?", &q.variant);
    // A date bound compares as far as it is given, so `1999` takes in all of 1999. From a
    // date, a plain `date >= ?` says the same and can use the index.
    if let Some(v) = q.date_from.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        parts.push("(date GLOB '[0-9][0-9][0-9][0-9]*' AND date >= ?)".into());
        args.push(Value::Text(v.to_string()));
    }
    if let Some(v) = q.date_to.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        parts.push(format!("(date GLOB '[0-9][0-9][0-9][0-9]*' AND substr(date, 1, {}) <= ?)", v.chars().count()));
        args.push(Value::Text(v.to_string()));
    }
    if let Some(min) = q.rating_min {
        parts.push("(white_elo >= ? AND black_elo >= ?)".into());
        args.extend([Value::Integer(min as i64), Value::Integer(min as i64)]);
    }
    if let Some(key) = q.position {
        parts.push("id IN (SELECT game_id FROM positions WHERE hash = ?)".into());
        args.push(Value::Integer(key as i64));
    }
    let sql = if parts.is_empty() { "1".to_string() } else { parts.join(" AND ") };
    (sql, args)
}

impl Library {
    /// The Games `q` lets through, by id.
    pub fn find(&self, q: &Query) -> Result<Vec<i64>> {
        self.names_fresh()?;
        let (cond, args) = condition(q);
        let mut st = self.conn().prepare(&format!("SELECT id FROM games WHERE {cond} ORDER BY id"))?;
        let ids = st.query_map(rusqlite::params_from_iter(args), |r| r.get(0))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    /// The Game families of the Games `q` lets through, by key.
    pub fn families_of(&self, q: &Query) -> Result<Vec<String>> {
        self.names_fresh()?;
        let (cond, args) = condition(q);
        let mut st = self.conn().prepare(&format!("SELECT DISTINCT family FROM games WHERE {cond} ORDER BY family"))?;
        let rows = st.query_map(rusqlite::params_from_iter(args), |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps the Slice `name` (a new query for an old name replaces it, live again).
    pub fn save_slice(&self, name: &str, q: &Query) -> Result<()> {
        let json = serde_json::to_string(q).map_err(io::Error::other)?;
        self.conn().execute(
            "INSERT INTO slices (name, query, materialised, path) VALUES (?1, ?2, 0, NULL)
             ON CONFLICT (name) DO UPDATE SET query = ?2, materialised = 0, path = NULL",
            params![name, json],
        )?;
        Ok(())
    }

    /// Every Slice, by name.
    pub fn slices(&self) -> Result<Vec<Slice>> {
        let mut st = self.conn().prepare("SELECT name, query, materialised, path FROM slices ORDER BY name")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?, r.get::<_, Option<String>>(3)?)))?;
        let mut out = vec![];
        for row in rows {
            let (name, query, materialised, path) = row?;
            let query = serde_json::from_str(&query).map_err(io::Error::other)?;
            out.push(Slice { name, query, materialised, path: path.map(PathBuf::from) });
        }
        Ok(out)
    }

    /// The Slice `name`, if there is one.
    pub fn slice(&self, name: &str) -> Result<Option<Slice>> {
        Ok(self.slices()?.into_iter().find(|s| s.name == name))
    }

    /// The Games of the Slice `name` as the Library is now.
    pub fn slice_games(&self, name: &str) -> Result<Vec<i64>> {
        let s = self.slice(name)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no Slice named {name}")))?;
        self.find(&s.query)
    }

    /// Copies the Games of the Slice `name` into a new Library at `out`, with their Sources,
    /// positions and the Near-duplicates among them, and notes the Slice as kept there. `out`
    /// must not exist yet.
    pub fn materialise(&self, name: &str, out: &Path) -> Result<Library> {
        let s = self.slice(name)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no Slice named {name}")))?;
        if out.exists() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} exists", out.display())).into());
        }
        // Made with its tables, then filled from here.
        drop(Library::open(out)?);
        self.names_fresh()?;
        let (cond, args) = condition(&s.query);
        let c = self.conn();
        c.execute("DROP TABLE IF EXISTS temp.slice_ids", [])?;
        c.execute(&format!("CREATE TEMP TABLE slice_ids AS SELECT id FROM games WHERE {cond}"), rusqlite::params_from_iter(args))?;
        c.execute("ATTACH DATABASE ? AS slice_out", [out.to_string_lossy()])?;
        let copied = c.execute_batch(
            "BEGIN;
             INSERT INTO slice_out.games SELECT * FROM main.games WHERE id IN (SELECT id FROM temp.slice_ids);
             INSERT INTO slice_out.game_sources SELECT * FROM main.game_sources WHERE game_id IN (SELECT id FROM temp.slice_ids);
             INSERT INTO slice_out.positions SELECT key_at(g.keys, s.value), s.value, g.id FROM main.games g, generate_series(1, length(g.keys) / 8) s
                 WHERE g.id IN (SELECT id FROM temp.slice_ids) ORDER BY 1, 2, 3;
             INSERT INTO slice_out.near_duplicates SELECT * FROM main.near_duplicates
                 WHERE short_id IN (SELECT id FROM temp.slice_ids) AND long_id IN (SELECT id FROM temp.slice_ids);
             COMMIT;",
        );
        if copied.is_err() {
            let _ = c.execute_batch("ROLLBACK");
        }
        let _ = c.execute("DROP TABLE IF EXISTS temp.slice_ids", []);
        c.execute("DETACH DATABASE slice_out", [])?;
        copied?;
        c.execute("UPDATE slices SET materialised = 1, path = ? WHERE name = ?", params![out.to_string_lossy(), name])?;
        Library::open(out)
    }
}

/// A position the Games of a Slice reach, for background analysis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frequent {
    /// Its key, as `positions` has it (`position_keys`).
    pub key: u64,
    pub family: String,
    pub variant: String,
    /// What an Engine is asked about it (`replay::Asked`): the position, or the Game's start
    /// with `moves` after it.
    pub setup: String,
    pub moves: Vec<String>,
    /// How often the Games reach it.
    pub count: u32,
}

/// The most Games of a Slice `frequent` counts: the newest, by id.
pub const FREQUENT_GAMES: usize = 100_000;

/// The plies of each Game `frequent` counts: the positions many Games share come early, and a
/// Game's later plies would only add rows to sort (#715).
pub const FREQUENT_PLIES: i64 = 40;

impl Library {
    /// The positions the Games `ids` of `family` (empty: any) reach most often, at most `top`, the most frequent first,
    /// counted in their `games.keys`; the start position is not among them, nor a position of
    /// a Variant Bragd does not play. Each is played again from one Game that reaches it
    /// (`replay`), the first time it is there: a backgammon position before its roll.
    /// Only the newest `FREQUENT_GAMES` of `ids` are counted, each up to ply `FREQUENT_PLIES`,
    /// `batch` Games at a time: `progress` hears how many of how many after each, and `stop`,
    /// asked before each, ends the count with nothing found.
    pub fn frequent(&self, ids: &[i64], family: &str, top: usize, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<Frequent>> {
        let mut ids = ids.to_vec();
        if ids.len() > self.frequent_games {
            ids.select_nth_unstable_by(self.frequent_games - 1, |a, b| b.cmp(a));
            ids.truncate(self.frequent_games);
        }
        let c = self.conn();
        c.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS picked (id INTEGER PRIMARY KEY); \
             CREATE TEMP TABLE IF NOT EXISTS counted (hash INTEGER, family TEXT, variant TEXT, n INTEGER, game INTEGER, PRIMARY KEY (hash, family, variant)) WITHOUT ROWID; \
             DELETE FROM temp.picked; DELETE FROM temp.counted;",
        )?;
        // The catalogue's keys are plain words, safe to write into the statement.
        let known: Vec<String> = bragd_games::VARIANTS.iter().map(|v| format!("'{}'", v.key)).collect();
        let mut count = c.prepare(&format!(
            "INSERT INTO temp.counted (hash, family, variant, n, game) \
             SELECT key_at(g.keys, s.value), g.family, g.variant, count(*), min(g.id) FROM temp.picked k JOIN games g ON g.id = k.id, generate_series(1, min(length(g.keys) / 8, {FREQUENT_PLIES})) s \
             WHERE g.variant IN ({}) AND (?1 = '' OR g.family = ?1) GROUP BY 1, 2, 3 \
             ON CONFLICT DO UPDATE SET n = n + excluded.n, game = min(game, excluded.game)",
            known.join(", ")
        ))?;
        let mut done = 0;
        for chunk in ids.chunks(self.batch.max(1)) {
            if stop() {
                c.execute_batch("DELETE FROM temp.picked; DELETE FROM temp.counted;")?;
                return Ok(vec![]);
            }
            c.execute_batch("DELETE FROM temp.picked;")?;
            let mut put = c.prepare_cached("INSERT OR IGNORE INTO temp.picked (id) VALUES (?1)")?;
            for id in chunk {
                put.execute([id])?;
            }
            count.execute([family])?;
            done += chunk.len() as u64;
            progress(done, ids.len() as u64);
        }
        let rows: Vec<(i64, String, String, u32, i64)> =
            c.prepare("SELECT hash, family, variant, n, game FROM temp.counted ORDER BY n DESC, hash LIMIT ?1")?.query_map([top as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
        c.execute_batch("DELETE FROM temp.picked; DELETE FROM temp.counted;")?;
        let mut plies = Vec::with_capacity(rows.len());
        let mut deepest: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
        for (hash, _, _, _, game) in &rows {
            let n = self.keys(*game, usize::MAX)?.iter().position(|&k| k == *hash as u64).map_or(0, |i| i + 1);
            let d = deepest.entry(*game).or_default();
            *d = (*d).max(n);
            plies.push(n);
        }
        let mut games: std::collections::HashMap<i64, Vec<crate::replay::Asked>> = std::collections::HashMap::new();
        for (game, n) in deepest {
            games.insert(game, self.asked(game, n)?);
        }
        Ok(rows
            .into_iter()
            .zip(plies)
            .filter_map(|((hash, family, variant, count, game), n)| {
                // The first time the Game is there: a roll leaves the board as it was.
                let a = games.get(&game)?.iter().take(n + 1).find(|a| a.key == hash as u64)?;
                Some(Frequent { key: a.key, family, variant, setup: a.setup.clone(), moves: a.moves.clone(), count })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bragd_gamefiles::chess::{pgn, polyglot};
    use crate::library::NewGame;
    use crate::library::tests::{CENTURY, Dir, pgn as pgn_text};

    fn add(lib: &mut Library, tags: &[(&str, &str)], moves: &str, result: &str) -> i64 {
        let g = pgn::parse(&pgn_text(tags, moves, result));
        match lib.add(&NewGame::from_chess(&g), "twic", &format!("test#{}", lib.count().unwrap() + 1)).unwrap() {
            crate::library::Added::New(id) => id,
            other => panic!("{other:?}"),
        }
    }

    /// Four games: Byrne – Fischer (D92, 1956), a Grünfeld of strong players (D85, 1990), a
    /// Sicilian (B90, 1999) and a game of no known date.
    fn library(d: &Dir) -> Library {
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        add(&mut lib, &[("White", "Byrne, Donald"), ("Black", "Fischer, Robert James"), ("ECO", "D92"), ("Date", "1956.10.17"), ("WhiteElo", "2400"), ("BlackElo", "2300")], CENTURY, "0-1");
        add(&mut lib, &[("White", "Karpov, Anatoly"), ("Black", "Kasparov, Garry"), ("ECO", "D85"), ("Date", "1990.10.08"), ("WhiteElo", "2730"), ("BlackElo", "2800")], "1. d4 Nf6 2. c4 g6 3. Nc3 d5 4. cxd5 Nxd5", "1/2-1/2");
        add(&mut lib, &[("White", "Anand, Viswanathan"), ("Black", "Kasparov, Garry"), ("ECO", "B90"), ("Date", "1999.??.??"), ("WhiteElo", "2780"), ("BlackElo", "2810")], "1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6", "1-0");
        add(&mut lib, &[("White", "Unknown"), ("Black", "Player")], "1. e4 e5", "*");
        lib
    }

    /// The positions a Slice's Games reach most often come first, each with its FEN, which is
    /// the position its key names.
    #[test]
    fn a_slices_most_frequent_positions() {
        let d = Dir::new("frequent");
        let lib = library(&d);
        let all = lib.find(&Query::default()).unwrap();
        let f = lib.frequent(&all, "chess", 3, &|| false, &mut |_, _| {}).unwrap();
        assert_eq!(f.len(), 3);
        // 1. e4 is in two Games; nothing else is in more than one.
        assert_eq!(f.iter().map(|p| p.count).collect::<Vec<_>>(), [2, 1, 1]);
        for p in &f {
            assert_eq!(polyglot::key(&pgn::board(&p.setup).unwrap()), p.key, "{}", p.setup);
            assert_eq!((p.family.as_str(), p.variant.as_str(), p.moves.len()), ("chess", "chess", 0));
        }
        assert!(f[0].setup.starts_with("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b"), "{}", f[0].setup);
        // Only the Games asked about.
        let one = lib.frequent(&all[3..], "", 10, &|| false, &mut |_, _| {}).unwrap();
        assert_eq!((one.len(), one[0].count), (2, 1));
        assert!(lib.frequent(&[], "", 10, &|| false, &mut |_, _| {}).unwrap().is_empty());
    }

    /// Issue 715: `frequent` reads at most `FREQUENT_PLIES` keys of a Game, however long it is,
    /// and only the newest `frequent_games` Games.
    #[test]
    fn frequent_reads_a_bounded_part_of_each_game() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let d = Dir::new("frequent-bound");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        // Three Games of 404 plies: a first move of their own, then the knights back and forth.
        let dance: String = (2..=101).map(|n| format!("{n}. Nf3 Nf6 {}. Ng1 Ng8 ", n + 100)).collect::<String>();
        let dance = dance.split_whitespace().filter(|w| !w.ends_with('.')).collect::<Vec<_>>();
        let moves = |first: &str| {
            let plies: Vec<&str> = [first, "a6"].into_iter().chain(dance.iter().copied()).collect();
            plies.chunks(2).enumerate().map(|(i, p)| format!("{}. {}", i + 1, p.join(" "))).collect::<Vec<_>>().join(" ")
        };
        for first in ["a3", "b3", "c3"] {
            add(&mut lib, &[], &moves(first), "*");
        }
        assert_eq!(lib.keys(1, usize::MAX).unwrap().len(), 402);
        // `key_at` again, counting each key it reads.
        let read = std::sync::Arc::new(AtomicU64::new(0));
        let n = read.clone();
        lib.conn()
            .create_scalar_function("key_at", 2, rusqlite::functions::FunctionFlags::SQLITE_UTF8 | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC, move |ctx| {
                n.fetch_add(1, Ordering::Relaxed);
                let keys = ctx.get::<Vec<u8>>(0)?;
                let i = usize::try_from(ctx.get::<i64>(1)? - 1).unwrap();
                Ok(keys.get(i * 8..i * 8 + 8).map(|b| i64::from_be_bytes(b.try_into().unwrap())))
            })
            .unwrap();
        assert!(!lib.frequent(&[1, 2, 3], "", 1000, &|| false, &mut |_, _| {}).unwrap().is_empty());
        let keys = read.swap(0, Ordering::Relaxed);
        assert!(keys <= 3 * 2 * FREQUENT_PLIES as u64, "{keys} keys read for 3 Games");
        // Only the newest two: the position after 1. a3 is not counted.
        lib.frequent_games = 2;
        let a3 = lib.keys(1, 1).unwrap()[0];
        let f = lib.frequent(&[1, 2, 3], "", 1000, &|| false, &mut |_, _| {}).unwrap();
        assert!(!f.is_empty() && f.iter().all(|p| p.key != a3), "the oldest Game was counted");
    }

    /// Issue 752: the count says how far it is after each `batch` of Games, and a stop ends it
    /// between two of them with nothing found. Counted in steps, it finds what it found at once.
    #[test]
    fn frequent_counts_in_steps_with_progress_and_stop() {
        let d = Dir::new("frequent-steps");
        let mut lib = library(&d);
        let all: Vec<i64> = (1..=4).collect();
        let whole = lib.frequent(&all, "chess", 50, &|| false, &mut |_, _| {}).unwrap();
        lib.batch = 1;
        let mut heard = vec![];
        let stepped = lib.frequent(&all, "chess", 50, &|| false, &mut |n, of| heard.push((n, of))).unwrap();
        assert_eq!(heard, [(1, 4), (2, 4), (3, 4), (4, 4)]);
        assert_eq!(stepped.iter().map(|p| (p.key, p.count)).collect::<Vec<_>>(), whole.iter().map(|p| (p.key, p.count)).collect::<Vec<_>>());
        let asked = std::cell::Cell::new(0);
        let stop = || {
            asked.set(asked.get() + 1);
            asked.get() > 2
        };
        let mut heard = vec![];
        assert!(lib.frequent(&all, "chess", 50, &stop, &mut |n, of| heard.push((n, of))).unwrap().is_empty());
        assert_eq!(heard, [(1, 4), (2, 4)], "it went on after the stop");
    }

    /// Every Family with an Engine has its frequent positions: go's as moves from the empty
    /// board, a backgammon position before its roll, the others as the position itself.
    #[test]
    fn every_familys_frequent_positions() {
        let d = Dir::new("frequent-all");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        let file = |name: &str, text: &str| {
            let p = d.0.join(name);
            std::fs::write(&p, text).unwrap();
            p
        };
        for p in [
            file("a.sgf", "(;FF[4]GM[1]SZ[9];B[ee];W[cc];B[gg])"),
            file("b.sgf", "(;FF[4]GM[1]SZ[9];B[ee];W[cc];B[cg])"),
            file("c.pdn", "[GameType \"20\"]\n\n1. 32-28 19-23 *\n\n[GameType \"20\"]\n\n1. 32-28 18-23 *\n"),
        ] {
            lib.import(&p, "mine", &|| false, &mut |_| {}).unwrap();
        }
        let mut entries: Vec<String> = vec![];
        for _ in 0..4 {
            let st = bragd_games::replay("backgammon", None, &entries).unwrap();
            entries.push(st.throws.first().cloned().unwrap_or_else(|| st.moves[0].wire.clone()));
        }
        let positions: Vec<String> = (0..=4).map(|k| bragd_games::replay("backgammon", None, &entries[..k]).unwrap().position).collect();
        let history = bragd_games::replay("backgammon", None, &entries).unwrap().history;
        lib.add(&NewGame::played("backgammon", "backgammon", None, history, &positions, vec![], "*"), "match", "1").unwrap();
        let all: Vec<i64> = (1..=lib.count().unwrap() as i64).collect();
        let f = lib.frequent(&all, "", 100, &|| false, &mut |_, _| {}).unwrap();
        let go_only = lib.frequent(&all, "go", 100, &|| false, &mut |_, _| {}).unwrap();
        assert!(!go_only.is_empty() && go_only.iter().all(|p| p.family == "go"));
        let of = |v: &str| f.iter().filter(|p| p.variant == v).collect::<Vec<_>>();
        // Go: 1. e5 and 1. e5 c7 in both Games.
        let go = of("go-9");
        assert_eq!(go.iter().map(|p| p.count).collect::<Vec<_>>(), [2, 2, 1, 1]);
        assert!(go.iter().all(|p| p.setup.is_empty() && !p.moves.is_empty()));
        let draughts = of("draughts");
        assert_eq!(draughts.iter().map(|p| p.count).collect::<Vec<_>>(), [2, 1, 1]);
        for p in go.iter().chain(&draughts).chain(&of("backgammon")) {
            let st = bragd_games::replay(&p.variant, Some(p.setup.as_str()).filter(|s| !s.is_empty()), &p.moves).unwrap();
            assert_eq!(crate::library::position_keys(&p.family, std::slice::from_ref(&st.position))[0], p.key, "{p:?}");
        }
        // Backgammon: each board before its roll, which leaves the board as it was (the start's
        // key is the first roll's).
        let bg = of("backgammon");
        assert_eq!(bg.iter().map(|p| p.count).collect::<Vec<_>>(), [2, 1, 1]);
        for p in bg {
            assert_eq!(bragd_games::replay(&p.variant, Some(p.setup.as_str()).filter(|s| !s.is_empty()), &p.moves).unwrap().awaiting, bragd_games::Awaiting::Throw, "{p:?}");
        }
    }

    /// A player is found by the names, not by reading every Game: ten times the Games of other
    /// players cost the search almost nothing more.
    #[test]
    fn a_player_search_does_not_read_every_game() {
        let steps = |others: u64| {
            let d = Dir::new("player-steps");
            let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
            let game = |white: &str, i: u64| NewGame { family: "chess".into(), variant: "chess".into(), headers: vec![("White".into(), white.into()), ("Black".into(), "Other, Two".into())], moves: vec![format!("m{i}")], keys: vec![i], result: "*".into(), ..Default::default() };
            for i in 0..others {
                lib.add(&game("Other, One", i + 10), "mine", &format!("o#{i}")).unwrap();
            }
            lib.add(&game("Target, Anna", 1), "mine", "t#1").unwrap();
            lib.add(&game("Target, Anna", 2), "mine", "t#2").unwrap();
            let q = Query { players: vec!["arget, an".into()], ..Default::default() };
            assert_eq!(lib.find(&q).unwrap(), [others as i64 + 1, others as i64 + 2]);
            let (cond, args) = condition(&q);
            let mut st = lib.conn().prepare(&format!("SELECT id FROM games WHERE {cond} ORDER BY id")).unwrap();
            assert_eq!(st.query_map(rusqlite::params_from_iter(args), |r| r.get::<_, i64>(0)).unwrap().count(), 2);
            st.get_status(rusqlite::StatementStatus::VmStep)
        };
        let (few, many) = (steps(200), steps(2000));
        assert!(many < few * 3 / 2, "{many} steps among 2000 other Games, {few} among 200");
    }

    /// A Slice's filters use the Library's indexes.
    #[test]
    fn slice_filters_use_their_indexes() {
        let d = Dir::new("slice-index");
        let lib = library(&d);
        let plan = |q: Query| {
            let (cond, args) = condition(&q);
            let mut st = lib.conn().prepare(&format!("EXPLAIN QUERY PLAN SELECT id FROM games WHERE {cond}")).unwrap();
            st.query_map(rusqlite::params_from_iter(args), |r| r.get::<_, String>(3)).unwrap().map(|r| r.unwrap()).collect::<Vec<_>>().join(" ")
        };
        assert!(plan(Query { eco_from: Some("D70".into()), ..Default::default() }).contains("games_eco"));
        assert!(plan(Query { date_from: Some("1990".into()), ..Default::default() }).contains("games_date"));
        assert!(plan(Query { rating_min: Some(2500), ..Default::default() }).contains("_elo"));
        let players = plan(Query { players: vec!["Kasp".into()], ..Default::default() });
        assert!(players.contains("games_white") && players.contains("games_black"), "{players}");
        assert_eq!(lib.find(&Query { date_from: Some("1990".into()), ..Default::default() }).unwrap(), [2, 3]);
    }

    #[test]
    fn queries_find_what_they_say() {
        let d = Dir::new("slice-find");
        let lib = library(&d);
        let find = |q: Query| lib.find(&q).unwrap();
        assert_eq!(find(Query::default()), [1, 2, 3, 4]);
        assert_eq!(find(Query { players: vec!["kasparov".into()], ..Default::default() }), [2, 3]);
        assert_eq!(find(Query { players: vec!["Fischer".into(), "Anand".into()], ..Default::default() }), [1, 3]);
        let grunfeld = Query { eco_from: Some("D70".into()), eco_to: Some("D99".into()), ..Default::default() };
        assert_eq!(find(grunfeld), [1, 2]);
        assert_eq!(find(Query { date_from: Some("1990".into()), ..Default::default() }), [2, 3]);
        assert_eq!(find(Query { date_to: Some("1990".into()), ..Default::default() }), [1, 2]);
        assert_eq!(find(Query { date_from: Some("1990.10.09".into()), date_to: Some("1999".into()), ..Default::default() }), [3]);
        assert_eq!(find(Query { rating_min: Some(2500), ..Default::default() }), [2, 3]);
        assert_eq!(find(Query { result: Some("1-0".into()), ..Default::default() }), [3]);
        assert_eq!(find(Query { variant: Some("chess960".into()), ..Default::default() }), Vec::<i64>::new());
        assert_eq!(find(Query { family: Some("chess".into()), variant: Some("chess".into()), ..Default::default() }).len(), 4);
        // The position after 1.e4 c5 2.Nf3: only the Sicilian reaches it.
        let b = pgn::board("rnbqkbnr/pp1ppppp/8/2p5/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2").unwrap();
        assert_eq!(find(Query { position: Some(polyglot::key(&b)), ..Default::default() }), [3]);
        // The Families of the Games a query lets through: none when it lets none through.
        assert_eq!(lib.families_of(&Query { result: Some("1-0".into()), ..Default::default() }).unwrap(), ["chess"]);
        assert!(lib.families_of(&Query { result: Some("B+R".into()), ..Default::default() }).unwrap().is_empty());
        // A wildcard in a name is a plain character.
        assert_eq!(find(Query { players: vec!["%".into()], ..Default::default() }), Vec::<i64>::new());
    }

    #[test]
    fn a_slice_is_live_and_can_be_kept_apart() {
        let d = Dir::new("slice-keep");
        let mut lib = library(&d);
        let strong = Query { rating_min: Some(2500), ..Default::default() };
        lib.save_slice("Both players 2500+", &strong).unwrap();
        assert_eq!(lib.slice_games("Both players 2500+").unwrap(), [2, 3]);
        // Live: a game added later is in it.
        let new = add(&mut lib, &[("White", "Carlsen, Magnus"), ("Black", "Caruana, Fabiano"), ("WhiteElo", "2850"), ("BlackElo", "2820")], "1. e4 e5 2. Nf3 Nc6", "1/2-1/2");
        assert_eq!(lib.slice_games("Both players 2500+").unwrap(), [2, 3, new]);
        // Kept apart: its own Library, with the Games' Sources and positions.
        let out = d.0.join("strong.bragd");
        let kept = lib.materialise("Both players 2500+", &out).unwrap();
        assert_eq!(kept.count().unwrap(), 3);
        assert_eq!(kept.sources(2).unwrap().len(), 1);
        let positions: i64 = kept.conn().query_row("SELECT count(*) FROM positions", [], |r| r.get(0)).unwrap();
        assert_eq!(positions, 8 + 10 + 4);
        let s = lib.slice("Both players 2500+").unwrap().unwrap();
        assert!(s.materialised && s.path.as_deref() == Some(out.as_path()));
        assert_eq!(s.query, strong);
        // Edited apart: the Library it came from is untouched.
        kept.conn().execute("DELETE FROM games WHERE id = 2", []).unwrap();
        assert_eq!(lib.count().unwrap(), 5);
        assert!(lib.materialise("Both players 2500+", &out).is_err(), "never over a file");
        assert!(lib.slice_games("nothing").is_err());
    }
}
