//! A Library: Bragd's own store of Games, one SQLite file. Games are imported from Foreign
//! databases (`chess::Table`, `go::Collection`) in batches, each batch one transaction, and each
//! Game is kept once with every Source it came from.
//!
//! A Duplicate is the same moves from the same start position, whatever its headers say. It is
//! found by `zobrist_chain_hash`: a hash over the chain of the positions' keys, ply by ply,
//! after the Family, the Variant and the start position. A Duplicate is merged on import: the
//! Game is kept once, the new Source is recorded on it, and where the Sources' headers disagree
//! the Source ranked first in `priority` wins (`DEFAULT_PRIORITY`; unknown Sources rank after).
//!
//! A Near-duplicate is a Game whose moves are a strict prefix of another's (a copy cut off
//! early). It goes into `near_duplicates` for review and is never merged.
//!
//! Position keys: chess uses the Polyglot Zobrist key (`chess::polyglot::key`), as the
//! `positions` table does for position search. Draughts, xiangqi and shogi use a hash of the
//! text their rules crate makes of the position, with no move number (`position_keys`). Go uses its Zobrist key over the stones, the side to move and the
//! ko point (`rules_go::zobrist`).

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};

use crate::chess::{Table, games::Limits};
use bragd_gamefiles::chess::{Format, openings, pgn, polyglot};
use crate::strip::StripRule;
use bragd_gamefiles::go;

/// Sources whose headers win a conflict, first first. Sources not named rank after these.
pub const DEFAULT_PRIORITY: [&str; 2] = ["twic", "lichess-db"];

/// Games written in one transaction during an import.
pub const DEFAULT_BATCH: usize = 1000;

/// What can go wrong with a Library.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Sql(rusqlite::Error),
    Parquet(parquet::errors::ParquetError),
    /// A Library from a newer Bragd, or of a version no migration leads from: left as it is.
    Format(bragd_core::format::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => e.fmt(f),
            Error::Sql(e) => e.fmt(f),
            Error::Parquet(e) => e.fmt(f),
            Error::Format(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Whether `e` is this machine's fault (no room, no right to write) and not the file's: the same
/// file reads once that is put right.
pub fn local_fault(e: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(e.kind(), StorageFull | QuotaExceeded | PermissionDenied | ReadOnlyFilesystem)
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sql(e)
    }
}

impl From<bragd_core::format::Error> for Error {
    fn from(e: bragd_core::format::Error) -> Self {
        match e {
            bragd_core::format::Error::Sql(e) => Error::Sql(e),
            e => Error::Format(e),
        }
    }
}

impl From<parquet::errors::ParquetError> for Error {
    fn from(e: parquet::errors::ParquetError) -> Self {
        Error::Parquet(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// SQL for the file a Source reference names: `<path>#<n>` without its `<n>`, the Game's place
/// in the file; any other reference as it is.
macro_rules! file_of {
    ($r:literal) => {
        concat!("CASE WHEN rtrim(", $r, ", '0123456789') LIKE '%#' THEN rtrim(", $r, ", '0123456789') ELSE ", $r, " END")
    };
}

/// A Library's format (`PRAGMA user_version`).
pub const FORMAT: bragd_core::format::Sqlite = bragd_core::format::Sqlite {
    file: "lib.name",
    first: 1,
    schema: SCHEMA,
    migrations: &[
        // 2: one Source row per Game per file (#532): the newest of the rows a file fetched
        // again with its Games moved had left.
        concat!(
            "DELETE FROM game_sources WHERE rowid NOT IN (SELECT rowid FROM (SELECT rowid, row_number() OVER (PARTITION BY game_id, source, ",
            file_of!("source_ref"),
            " ORDER BY fetched_at DESC, rowid DESC) AS n FROM game_sources) WHERE n = 1);"
        ),
        // 3: each Game's position keys kept in its row (`games.keys`, 8 bytes a ply), and
        // `positions` one tree by position, with no row a ply in Game order (#671). Every
        // Library is indexed again.
        KEYS_IN_GAMES,
        // 4: a Family's Games found by `games_family`, not by reading every Game (#705).
        "CREATE INDEX IF NOT EXISTS games_family ON games (family);",
        // 5: each Family's Duplicates and Near-duplicates counted as they come and go, so the
        // Libraries page reads a row per Family, not every Source and pair (#756).
        DUPLICATE_COUNTS,
        // 6: the chains a big import's new Games wait in for its end, to find the shorter Games
        // they extend there (#757). Nothing is indexed again.
        CHAINS_WAITING,
    ],
};

/// Migration 5 (#756): `duplicate_counts`, filled once, then kept by triggers. A Duplicate is a
/// Game with more than one Source; a Near-duplicate pair counts for its shorter Game's Family.
/// A Game deleted takes its own counts away before its rows go (`ON DELETE CASCADE`), so the
/// triggers on its rows count only rows deleted while their Game stays. The triggers do not see
/// `INSERT OR REPLACE` on these rows or an `UPDATE` of their Game ids or a Game's Family: either
/// would make the counts drift.
const DUPLICATE_COUNTS: &str = "
CREATE TABLE duplicate_counts (family TEXT PRIMARY KEY, duplicates INTEGER NOT NULL DEFAULT 0, near_duplicates INTEGER NOT NULL DEFAULT 0);
INSERT INTO duplicate_counts (family, duplicates)
    SELECT g.family, count(*) FROM (SELECT game_id FROM game_sources GROUP BY game_id HAVING count(*) > 1) s JOIN games g ON g.id = s.game_id GROUP BY g.family;
INSERT INTO duplicate_counts (family, near_duplicates)
    SELECT g.family, count(*) FROM near_duplicates n JOIN games g ON g.id = n.short_id GROUP BY g.family
    ON CONFLICT (family) DO UPDATE SET near_duplicates = excluded.near_duplicates;
CREATE TRIGGER duplicates_added AFTER INSERT ON game_sources WHEN (SELECT count(*) FROM game_sources WHERE game_id = new.game_id) = 2 BEGIN
    INSERT INTO duplicate_counts (family, duplicates) SELECT family, 1 FROM games WHERE id = new.game_id ON CONFLICT (family) DO UPDATE SET duplicates = duplicates + 1;
END;
CREATE TRIGGER duplicates_gone AFTER DELETE ON game_sources
    WHEN EXISTS (SELECT 1 FROM games WHERE id = old.game_id) AND (SELECT count(*) FROM game_sources WHERE game_id = old.game_id) = 1 BEGIN
    UPDATE duplicate_counts SET duplicates = duplicates - 1 WHERE family = (SELECT family FROM games WHERE id = old.game_id);
END;
CREATE TRIGGER near_duplicates_added AFTER INSERT ON near_duplicates BEGIN
    INSERT INTO duplicate_counts (family, near_duplicates) SELECT family, 1 FROM games WHERE id = new.short_id ON CONFLICT (family) DO UPDATE SET near_duplicates = near_duplicates + 1;
END;
CREATE TRIGGER near_duplicates_gone AFTER DELETE ON near_duplicates WHEN EXISTS (SELECT 1 FROM games WHERE id = old.short_id) BEGIN
    UPDATE duplicate_counts SET near_duplicates = near_duplicates - 1 WHERE family = (SELECT family FROM games WHERE id = old.short_id);
END;
CREATE TRIGGER duplicate_counts_game_gone BEFORE DELETE ON games BEGIN
    UPDATE duplicate_counts SET duplicates = duplicates - ((SELECT count(*) FROM game_sources WHERE game_id = old.id) > 1),
        near_duplicates = near_duplicates - (SELECT count(*) FROM near_duplicates WHERE short_id = old.id)
    WHERE family = old.family;
END;
";

/// Migration 6 (#757).
const CHAINS_WAITING: &str = "
CREATE TABLE chains_waiting (
    -- A new Game's chain hashes after NEAR_MIN_PLIES to its last ply but one, 8 bytes each as
    -- `games.keys`, while a big import waits to look for the shorter Games it extends (`Bulk`).
    -- Empty once the import ends.
    game_id INTEGER PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    chain BLOB NOT NULL
);
";

/// Migration 3 (#671).
const KEYS_IN_GAMES: &str = "
ALTER TABLE games ADD COLUMN keys BLOB NOT NULL DEFAULT x'';
UPDATE games SET keys = k.b FROM (SELECT game_id, unhex(group_concat(printf('%016llx', hash), '' ORDER BY ply)) AS b FROM positions GROUP BY game_id) AS k WHERE k.game_id = games.id;
CREATE TABLE positions_by_key (
    -- Every position each Game reaches, by its key, to find the Games that reach a position.
    -- A Game's keys in its order are `games.keys`.
    hash INTEGER NOT NULL,
    ply INTEGER NOT NULL,
    game_id INTEGER NOT NULL,
    PRIMARY KEY (hash, ply, game_id)
) WITHOUT ROWID;
INSERT OR IGNORE INTO positions_by_key SELECT hash, ply, game_id FROM positions ORDER BY hash, ply, game_id;
DROP TABLE positions;
ALTER TABLE positions_by_key RENAME TO positions;
";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS games (
    id INTEGER PRIMARY KEY,
    family TEXT NOT NULL,
    variant TEXT NOT NULL,
    -- Every header, merged from the Sources, as a JSON object.
    headers TEXT NOT NULL,
    -- The headers Slices filter on, from `headers`.
    white TEXT NOT NULL DEFAULT '',
    black TEXT NOT NULL DEFAULT '',
    white_elo INTEGER,
    black_elo INTEGER,
    date TEXT NOT NULL DEFAULT '',
    event TEXT NOT NULL DEFAULT '',
    site TEXT NOT NULL DEFAULT '',
    eco TEXT NOT NULL DEFAULT '',
    opening TEXT NOT NULL DEFAULT '',
    result TEXT NOT NULL,
    -- The main line, moves apart by spaces; chess in SAN as Bragd writes it.
    moves TEXT NOT NULL,
    -- The start position; NULL for the Variant's usual one.
    start TEXT,
    ply_count INTEGER NOT NULL,
    zobrist_final INTEGER NOT NULL,
    zobrist_chain_hash INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS games_chain ON games (zobrist_chain_hash);
CREATE TABLE IF NOT EXISTS game_sources (
    game_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    source_ref TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    -- The headers as this Source has them, for merging them again.
    headers TEXT NOT NULL,
    -- The main line's Comments and NAGs as this Source has them (`Note`s as JSON); NULL for none.
    notes TEXT,
    PRIMARY KEY (game_id, source, source_ref)
);
-- Made over by migration 3: one tree by position, and the keys in Game order in `games.keys`.
CREATE TABLE IF NOT EXISTS positions (
    hash INTEGER NOT NULL,
    game_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    ply INTEGER NOT NULL,
    PRIMARY KEY (game_id, ply)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS near_duplicates (
    short_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    long_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    PRIMARY KEY (short_id, long_id)
);
-- A Game deleted finds the pairs it is the longer one of (`Library::prune`).
CREATE INDEX IF NOT EXISTS near_duplicates_long ON near_duplicates (long_id);
CREATE TABLE IF NOT EXISTS slices (
    name TEXT PRIMARY KEY,
    query TEXT NOT NULL,
    materialised INTEGER NOT NULL DEFAULT 0,
    path TEXT
);
-- Find a player by any word of the name (`Library::players`), and a part of a name (Slices).
-- Kept up by the triggers below. A Library made before them has triggers that empty
-- `player_names_fresh` instead, and its names are made again on the next search.
CREATE TABLE IF NOT EXISTS player_names (name TEXT PRIMARY KEY, games INTEGER NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS player_words USING fts5 (name, content = 'player_names', tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3');
CREATE TABLE IF NOT EXISTS player_names_fresh (fresh INTEGER NOT NULL);
-- A Library made by this Bragd keeps its names up as Games come and go: they are always fresh.
INSERT INTO player_names_fresh VALUES (1);
CREATE TRIGGER IF NOT EXISTS player_names_added AFTER INSERT ON player_names BEGIN INSERT INTO player_words (rowid, name) VALUES (new.rowid, new.name); END;
CREATE TRIGGER IF NOT EXISTS player_names_gone AFTER DELETE ON player_names BEGIN INSERT INTO player_words (player_words, rowid, name) VALUES ('delete', old.rowid, old.name); END;
CREATE TRIGGER IF NOT EXISTS games_names_added AFTER INSERT ON games BEGIN
    INSERT INTO player_names (name, games) SELECT name, 1 FROM (SELECT new.white AS name UNION SELECT new.black) WHERE name != '' ON CONFLICT (name) DO UPDATE SET games = games + 1;
END;
CREATE TRIGGER IF NOT EXISTS games_names_deleted AFTER DELETE ON games BEGIN
    UPDATE player_names SET games = games - 1 WHERE name IN (old.white, old.black);
    DELETE FROM player_names WHERE name IN (old.white, old.black) AND games <= 0;
END;
CREATE TRIGGER IF NOT EXISTS games_names_changed AFTER UPDATE OF white, black ON games WHEN old.white IS NOT new.white OR old.black IS NOT new.black BEGIN
    UPDATE player_names SET games = games - 1 WHERE name IN (old.white, old.black);
    DELETE FROM player_names WHERE name IN (old.white, old.black) AND games <= 0;
    INSERT INTO player_names (name, games) SELECT name, 1 FROM (SELECT new.white AS name UNION SELECT new.black) WHERE name != '' ON CONFLICT (name) DO UPDATE SET games = games + 1;
END;
";

/// The indexes a big import sets aside and makes again once at its end (`Bulk`): what Slices
/// filter on. Made again on open too, should an import have been cut off before its end.
const LATER_INDEXES: &str = "
CREATE INDEX IF NOT EXISTS games_white ON games (white);
CREATE INDEX IF NOT EXISTS games_black ON games (black);
CREATE INDEX IF NOT EXISTS games_eco ON games (eco);
CREATE INDEX IF NOT EXISTS games_date ON games (date);
CREATE INDEX IF NOT EXISTS games_white_elo ON games (white_elo);
CREATE INDEX IF NOT EXISTS games_black_elo ON games (black_elo);
CREATE INDEX IF NOT EXISTS games_family ON games (family);
";

/// `count_of`, apart so a Family's count is found in `games_family`, not by a whole scan.
const COUNT_OF_FAMILY: &str = "SELECT count(*) FROM games WHERE family = ?1";
const COUNT_ALL: &str = "SELECT count(*) FROM games";
/// `merged_count` and `near_duplicate_count`: one row per Family read, kept by triggers.
const DUPLICATES: &str = "SELECT coalesce(sum(duplicates), 0) FROM duplicate_counts WHERE ?1 IS NULL OR family = ?1";
const NEAR_DUPLICATES: &str = "SELECT coalesce(sum(near_duplicates), 0) FROM duplicate_counts WHERE ?1 IS NULL OR family = ?1";

/// `LATER_INDEXES` by name, to set them aside.
const LATER_NAMES: [&str; 7] = ["games_white", "games_black", "games_eco", "games_date", "games_white_elo", "games_black_elo", "games_family"];

/// Every ply of the Games `g` as a row of `positions` (key, ply, Game), read from `games.keys`:
/// add a `WHERE` on `g`.
const PLY_ROWS: &str = "SELECT key_at(g.keys, s.value), s.value, g.id FROM games g, generate_series(1, length(g.keys) / 8) s";

/// A Game's position keys as `games.keys` holds them: 8 bytes a ply, big-endian.
fn key_blob(keys: &[u64]) -> Vec<u8> {
    keys.iter().flat_map(|k| k.to_be_bytes()).collect()
}

/// The keys in `games.keys`, after each move in turn.
pub(crate) fn keys_of(blob: &[u8]) -> Vec<u64> {
    blob.as_chunks::<8>().0.iter().map(|b| u64::from_be_bytes(*b)).collect()
}

/// `key_at(keys, ply)`: the key after move `ply` (from 1) in a `games.keys`, NULL past its end;
/// and `generate_series`, to make `PLY_ROWS` of it.
fn key_functions(conn: &Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function("key_at", 2, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let keys = match ctx.get_raw(0) {
            rusqlite::types::ValueRef::Blob(b) => b,
            _ => &[],
        };
        let at = usize::try_from(ctx.get::<i64>(1)?).ok().and_then(|ply| ply.checked_sub(1)).and_then(|i| keys.get(i * 8..i * 8 + 8));
        Ok(at.map(|b| i64::from_be_bytes(b.try_into().expect("8 bytes"))))
    })?;
    rusqlite::vtab::series::load_module(conn)
}

/// Puts the positions of the Games from `from` on into `positions`, read from their
/// `games.keys` and sorted first, so that each page of the tree is written once, not once a ply.
fn index_positions(conn: &Connection, from: i64) -> Result<()> {
    conn.execute(&format!("INSERT OR IGNORE INTO positions (hash, ply, game_id) {PLY_ROWS} WHERE g.id >= ?1 ORDER BY 1, 2, 3"), [from])?;
    Ok(())
}

/// A Game as it goes into a Library, from any reader.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewGame {
    /// `chess`, `draughts`, `xiangqi`, `shogi` or `go`.
    pub family: String,
    /// Its Variant, by `bragd_games`' id: `chess`, `chess960`, `draughts`, `checkers`, `go-19`, …
    /// (`chess_variant`, `from_parsed`, `from_go`).
    pub variant: String,
    pub headers: Vec<(String, String)>,
    /// The main line's moves.
    pub moves: Vec<String>,
    /// The start position, `None` for the Variant's usual one.
    pub start: Option<String>,
    /// The result the moves end with, when no header says.
    pub result: String,
    /// The start position's key, then the key after each move (`keys.len() == moves.len()`).
    pub start_key: u64,
    pub keys: Vec<u64>,
    /// The main line's Comments and NAGs, by ply.
    pub notes: Vec<Note>,
}

/// A Comment and NAGs at one ply of the main line: 0 before the first move, `n` after move `n`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    pub ply: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nags: Vec<u8>,
}

/// The Notes of `g`'s first `plies` main-line moves: its comment before the first move, then each
/// move's comments (before and after it, in one) and NAGs. Commands such as `[%clk …]` and
/// `[%eval …]` are left out: a Lichess file has them at every move, and no one reads them as text.
fn pgn_notes(g: &pgn::Game, plies: usize) -> Vec<Note> {
    let join = |a: &str, b: &str| [comment_text(a), comment_text(b)].into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" ");
    let first = Note { ply: 0, comment: comment_text(&g.comment), nags: vec![] };
    let moves = g.main_line().into_iter().take(plies).enumerate().map(|(i, n)| {
        let n = &g.nodes[n as usize];
        Note { ply: i + 1, comment: join(&n.before, &n.after), nags: n.nags.clone() }
    });
    std::iter::once(first).chain(moves).filter(|n| !n.comment.is_empty() || !n.nags.is_empty()).collect()
}

/// Comment `c` without its `[%…]` commands, as every replay shows it.
pub fn comment_text(c: &str) -> String {
    let mut out = String::new();
    let mut rest = c;
    while let Some(i) = rest.find("[%") {
        let Some(end) = rest[i..].find(']') else { break };
        out.push_str(&rest[..i]);
        out.push(' ');
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A stable 64-bit mix (SplitMix64's finaliser). Stored in Libraries: never change it.
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A stable key of a text (FNV-1a, mixed). Stored in Libraries: never change it.
pub fn text_key(s: &str) -> u64 {
    mix(s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)))
}

impl NewGame {
    /// The chain hash after each ply: `[0]` before any move, `[n]` after the last. A prefix of
    /// the moves has a prefix of the chain, which finds Near-duplicates.
    pub fn chain(&self) -> Vec<u64> {
        let mut h = mix(text_key(&self.family) ^ text_key(&self.variant).rotate_left(17) ^ self.start_key.rotate_left(31));
        let mut out = Vec::with_capacity(self.keys.len() + 1);
        out.push(h);
        for &k in &self.keys {
            h = mix(h.rotate_left(5) ^ k);
            out.push(h);
        }
        out
    }

    /// A chess game, its moves written again as Bragd writes SAN so that two files' spellings
    /// of a move (`Ng1f3`, `Nf3`) are one. The main line stops at a move that cannot be played.
    pub fn from_chess(g: &pgn::Game) -> NewGame {
        let first = pgn::board(&g.start).unwrap_or_else(rules_chess::Position::starting);
        let (mut b, mut moves, mut keys) = (first, vec![], vec![]);
        for i in g.main_line() {
            let Some(mv) = pgn::san_move(&b, &g.nodes[i as usize].san) else { break };
            moves.push(pgn::san(&b, mv));
            b = b.make_move(mv);
            keys.push(polyglot::key(&b));
        }
        NewGame {
            family: "chess".into(),
            variant: chess_variant(g.tag("Variant").unwrap_or("")),
            headers: g.tags.clone(),
            moves,
            start: (pgn::fen(&first) != pgn::START).then(|| pgn::fen(&first)),
            result: g.result.clone(),
            start_key: polyglot::key(&first),
            notes: pgn_notes(g, keys.len()),
            keys,
        }
    }

    /// A draughts, xiangqi or shogi game: their moves as the file writes them, each position's
    /// key as `position_keys` makes it. The main line stops at a move that cannot be played.
    /// `usual_start`: the Variant's start position; empty when only a FEN tag says it is another.
    pub fn from_family(g: &pgn::Game, family: &str, variant: &str, usual_start: &str) -> NewGame {
        let (mut moves, mut texts) = (vec![], vec![g.start.clone()]);
        for i in g.main_line() {
            let n = &g.nodes[i as usize];
            let Some(fen) = &n.fen else { break };
            moves.push(n.san.clone());
            texts.push(fen.clone());
        }
        let mut keys = position_keys(family, &texts);
        let start_key = keys.remove(0);
        NewGame {
            family: family.into(),
            variant: variant.into(),
            headers: g.tags.clone(),
            moves,
            start: if usual_start.is_empty() { g.tag("FEN").map(|_| g.start.clone()) } else { (g.start != usual_start).then(|| g.start.clone()) },
            result: g.result.clone(),
            start_key,
            notes: pgn_notes(g, keys.len()),
            keys,
        }
    }

    /// A go game: its moves as SGF writes them (`B[qd]`, `W[]` a pass), the start its board size and
    /// the stones set up before the first move.
    pub fn from_go(g: &go::Game) -> NewGame {
        let coord = |(x, y): (u8, u8)| format!("{}{}", (b'a' + x) as char, (b'a' + y) as char);
        let mut start = format!("SZ[{}:{}]", g.info.width, g.info.height);
        let mut at = g.nodes.first().map(|_| 0usize);
        let mut setup: Vec<String> = g.nodes.first().map(|n| n.setup.iter().map(|&(c, x, y)| format!("{}[{}]", ["AE", "AB", "AW"][c.min(2) as usize], coord((x, y)))).collect()).unwrap_or_default();
        setup.sort();
        start.push_str(&setup.concat());
        let (mut moves, mut notes) = (vec![], vec![]);
        let (start_key, keys) = g.keys();
        while let Some(i) = at {
            if let Some(m) = g.nodes[i].mv {
                moves.push(format!("{}[{}]", if m.black { "B" } else { "W" }, m.at.map(coord).unwrap_or_default()));
            }
            let comment = g.nodes[i].comment.trim();
            if !comment.is_empty() {
                notes.push(Note { ply: moves.len(), comment: comment.into(), nags: vec![] });
            }
            at = g.nodes[i].children.first().map(|&c| c as usize);
        }
        let i = &g.info;
        let headers = [
            ("Black", &i.black),
            ("White", &i.white),
            ("BlackRank", &i.black_rank),
            ("WhiteRank", &i.white_rank),
            ("Result", &i.result),
            ("Date", &i.date),
            ("Event", &i.event),
            ("Round", &i.round),
            ("Site", &i.place),
            ("Name", &i.name),
            ("Komi", &i.komi),
            ("Handicap", &i.handicap),
            ("Rules", &i.rules),
        ];
        let variant = if i.width == i.height { format!("go-{}", i.width) } else { format!("go-{}x{}", i.width, i.height) };
        NewGame {
            family: "go".into(),
            variant,
            headers: headers.iter().filter(|h| !h.1.is_empty()).map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            moves,
            start: (start != "SZ[19:19]").then_some(start.clone()),
            result: if i.result.is_empty() { "*".into() } else { i.result.clone() },
            start_key,
            keys,
            notes,
        }
    }
}

impl NewGame {
    /// A Game Bragd played itself (an engine match): its moves as a Player writes them and the
    /// position before the first and after each (`positions`, one more than `moves`), in the
    /// Family's notation. Each position's key is as an imported game has it (`position_keys`).
    pub fn played(family: &str, variant: &str, start: Option<String>, moves: Vec<String>, positions: &[String], headers: Vec<(String, String)>, result: &str) -> NewGame {
        let mut keys = position_keys(family, positions);
        let start_key = if keys.is_empty() { 0 } else { keys.remove(0) };
        NewGame { family: family.into(), variant: variant.into(), headers, moves, start, result: result.into(), start_key, keys, notes: vec![] }
    }
}

/// The keys of a Game's positions, in order, each in its Family's notation as Bragd's games or
/// its readers write it: a chess position's Polyglot key, a go position's Zobrist key (its ko
/// point from the one before), for draughts, xiangqi and shogi a hash of the text their rules
/// crate makes of it with no move number, so the same position has one key at any move and
/// from any writer. Any other's, or a text its rules cannot read, is a hash of the text. The
/// Position store keys its rows by these.
pub fn position_keys(family: &str, positions: &[String]) -> Vec<u64> {
    let mut before: Option<Vec<u8>> = None;
    let mut key = |p: &String| match family {
        "chess" => pgn::board(p).map_or_else(|| text_key(p), |b| polyglot::key(&b)),
        "go" => match go_picture(p) {
            Some((size, stones, black_next)) => {
                let ko = before.as_ref().and_then(|b| rules_go::zobrist::ko_after(size, size, b, &stones));
                let k = rules_go::zobrist::key(size, size, &stones, black_next, ko);
                before = Some(stones);
                k
            }
            None => text_key(p),
        },
        "draughts" => rules_draughts::record::canonical(p).map_or_else(|| text_key(p), |c| text_key(&c)),
        "xiangqi" => rules_xiangqi::Position::from_fen_lenient(p).map_or_else(|| text_key(p), |b| text_key(&b.to_short_fen())),
        "shogi" => rules_shogi::record::Board::from_sfen(p).map_or_else(|| text_key(p), |b| text_key(&b.sfen())),
        _ => text_key(p),
    };
    positions.iter().map(&mut key).collect()
}

/// A go position as Bragd's games write it (`X..O/…/… b`, rows from the top): its size, its
/// stones (0 empty, 1 black, 2 white) and whether Black plays next.
fn go_picture(p: &str) -> Option<(u8, Vec<u8>, bool)> {
    let mut f = p.split_whitespace();
    let rows: Vec<&str> = f.next()?.split('/').collect();
    let size = u8::try_from(rows.len()).ok()?;
    let mut stones = Vec::with_capacity(rows.len() * rows.len());
    for row in &rows {
        if row.len() != rows.len() || !row.bytes().all(|c| b".+XxOo#".contains(&c)) {
            return None;
        }
        stones.extend(row.bytes().map(|c| match c {
            b'X' | b'x' | b'#' => 1,
            b'O' | b'o' => 2,
            _ => 0,
        }));
    }
    Some((size, stones, f.next() != Some("w")))
}

/// How an import is going, and how it ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Games read from the Foreign database.
    pub read: usize,
    /// New Games added to the Library.
    pub added: usize,
    /// Duplicates merged into a Game already there.
    pub merged: usize,
    /// Near-duplicate pairs found.
    pub near_duplicates: usize,
    /// Games that could not be read, left out.
    pub skipped: usize,
    /// Games the Source's Strip rule left out: never stored.
    pub stripped: usize,
    /// Games written for good (whole batches).
    pub committed: usize,
    pub cancelled: bool,
    /// Games the file says it has and does not: it was cut short. 0 as well where the format
    /// has no count (`Table::missing`).
    pub missing: u64,
    /// The file has more Games than `Limits` lists: only the first ones were read.
    pub capped: bool,
    /// Why the file was not read to its end; a zip's first such file.
    pub error: Option<String>,
}

impl Progress {
    /// Whether every Game of the file was read, as far as the file tells.
    pub fn whole(&self) -> bool {
        self.skipped == 0 && self.missing == 0 && !self.capped && self.error.is_none()
    }
}

/// What pruning a Library did, or would do (`Library::prune`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pruned {
    /// Games deleted, of the Games there were.
    pub games: u64,
    pub of: u64,
    /// Bytes given back to the disk; in a dry run, an estimate by the share of Games.
    pub bytes: u64,
    pub dry_run: bool,
    /// Stopped before it looked at every Game: those deleted before stay deleted.
    pub cancelled: bool,
}

/// What `add` did with a Game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    New(i64),
    /// A Duplicate of this Game, merged into it.
    Merged(i64),
}

/// A Foreign database as a stream of Games.
enum Reader {
    Table(Box<Table>),
    Go(go::Collection),
}

impl Reader {
    /// The file at `path`, read no further than `limits`.
    fn open(path: &Path, limits: Limits) -> io::Result<Reader> {
        if crate::chess::format(path) == Some(Format::Sgf) && !crate::chess::is_backgammon_sgf(path) { Ok(Reader::Go(crate::chess::go_games(path)?)) } else { Ok(Reader::Table(Box::new(Table::open_with(path, limits)?))) }
    }

    /// How the listing went, and the Games the file says it has and does not.
    fn ended(&self) -> (bragd_gamefiles::Progress, u64) {
        match self {
            Reader::Go(c) => (c.progress(), 0),
            Reader::Table(t) => (t.progress(), t.missing()),
        }
    }

    /// Games `from` to `from + n`, read on as many threads as there are cores, as `game` gives
    /// them.
    fn games(&self, from: usize, n: usize) -> Vec<Option<io::Result<NewGame>>> {
        let per = n.div_ceil(threads()).max(1);
        std::thread::scope(|s| {
            let parts: Vec<_> = (from..from + n).step_by(per).map(|at| s.spawn(move || (at..(at + per).min(from + n)).map(|i| self.game(i)).collect::<Vec<_>>())).collect();
            parts.into_iter().flat_map(|h| h.join().expect("a Game reads without panicking")).collect()
        })
    }

    /// Game `i` (from 0), once the reader has listed it; `None` past the last.
    fn game(&self, i: usize) -> Option<io::Result<NewGame>> {
        match self {
            Reader::Go(c) => {
                c.wait(i + 1);
                c.info(i)?;
                Some(c.game(i).map(|g| NewGame::from_go(&g)))
            }
            Reader::Table(t) => {
                if !listed(i, || t.progress()) {
                    return None;
                }
                let row = t.row(i as u32)?;
                // A Family read by its own rules: its turns as Bragd's entries.
                if crate::records::reads(t.format) {
                    return Some(crate::records::read_at(t, i as u32).map(|r| r.game));
                }
                Some(t.whole_game(i as u32).map(|g| {
                    let mut new = from_parsed(t.format, &g);
                    // The table's reading of the headers fills what the tags leave out: an opening
                    // named by its moves, xiangqi's Red as White, SCID's and ChessBase's names.
                    let has = |new: &NewGame, k: &str| new.headers.iter().any(|(n, v)| n.eq_ignore_ascii_case(k) && !v.trim().is_empty());
                    let elo = |e: Option<u16>| e.map(|e| e.to_string()).unwrap_or_default();
                    for (k, v) in [
                        ("White", row.white),
                        ("Black", row.black),
                        ("WhiteElo", elo(row.white_elo)),
                        ("BlackElo", elo(row.black_elo)),
                        ("Date", row.date),
                        ("Event", row.event),
                        ("ECO", row.eco),
                        ("Opening", row.opening),
                    ] {
                        if !v.is_empty() && !has(&new, k) {
                            new.headers.push((k.into(), v));
                        }
                    }
                    new
                }))
            }
        }
    }
}

/// Whether the list has game `i` (from 0), once it has come that far or is done. Games and done
/// are read from one `progress`: the last games may be listed between two.
fn listed(i: usize, mut progress: impl FnMut() -> bragd_gamefiles::Progress) -> bool {
    loop {
        let p = progress();
        if p.games > i || p.done {
            return p.games > i;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// A chess Variant's id, as `bragd_games` has it, from a PGN `Variant` tag as Lichess and others
/// write it: none, `Standard` or `From Position` is `chess`; `Chess960` or `Fischerandom` is
/// `chess960`; `King of the Hill` is `kingofthehill`. A Variant `bragd_games` does not have
/// keeps its name, in lower case without spaces or punctuation but `-` (`three-check`), so the
/// ids of the other Families (`go-19`, `draughts-brazilian`) stay as they are.
pub fn chess_variant(tag: &str) -> String {
    let plain: String = tag.chars().filter(|c| c.is_alphanumeric() || *c == '-').flat_map(char::to_lowercase).collect();
    match plain.as_str() {
        "" | "standard" | "fromposition" | "normal" => "chess".into(),
        "fischerandom" | "fischerrandom" | "960" => "chess960".into(),
        _ => plain,
    }
}

/// A parsed game as it goes into a Library, by whose games its file holds.
pub(crate) fn from_parsed(format: Format, g: &pgn::Game) -> NewGame {
    match format {
        Format::Pdn => {
            let v = bragd_gamefiles::draughts::variant(g);
            // PDN GameType numbers; one `bragd_games` does not have keeps its number.
            let name = match (v.kind, v.width) {
                (20, 10) => "draughts".to_string(),
                (21, 8) => "checkers".to_string(),
                (26, 8) => "draughts-brazilian".to_string(),
                (k, _) => format!("gametype-{k}"),
            };
            NewGame::from_family(g, "draughts", &name, "")
        }
        Format::Xiangqi => NewGame::from_family(g, "xiangqi", "xiangqi", bragd_gamefiles::xiangqi::START),
        Format::Kif | Format::Csa => NewGame::from_family(g, "shogi", "shogi", bragd_gamefiles::shogi::START),
        _ => NewGame::from_chess(g),
    }
}

/// One game's text as it streams by (`stream::games`), as it goes into a Library. A chess game
/// without an opening's name gets one by its moves, as the table of a file names it.
pub fn read_game(format: Format, text: &[u8]) -> NewGame {
    let text = bragd_gamefiles::chess::scan::text(text);
    let g = match format {
        Format::Pdn => bragd_gamefiles::draughts::parse(&text),
        Format::Xiangqi => bragd_gamefiles::xiangqi::parse(&text),
        _ => pgn::parse(&text),
    };
    let mut new = from_parsed(format, &g);
    if new.family == "chess" {
        let get = |k: &str| new.headers.iter().find(|(n, v)| n.eq_ignore_ascii_case(k) && !blank(v)).map(|(_, v)| v.trim().to_string());
        let eco = get("ECO").unwrap_or_default();
        if get("Opening").is_none() {
            match openings::by_moves(new.moves.iter().take(24).map(String::as_str)) {
                Some((code, name)) if eco.is_empty() || eco == code => {
                    if eco.is_empty() {
                        new.headers.push(("ECO".into(), code.into()));
                    }
                    new.headers.push(("Opening".into(), name.into()));
                }
                _ => new.headers.extend(openings::by_eco(&eco).map(|n| ("Opening".to_string(), n.to_string()))),
            }
        }
    }
    new
}

/// A header value that says nothing.
fn blank(v: &str) -> bool {
    let v = v.trim();
    v.is_empty() || v.chars().all(|c| matches!(c, '?' | '.' | '-'))
}

/// One Library file, open.
pub struct Library {
    conn: Connection,
    path: PathBuf,
    /// Sources whose headers win a conflict, first first (lower case).
    priority: Vec<String>,
    /// Games written in one transaction during an import.
    pub batch: usize,
    /// How many times its size a packed file may unpack to during an import (`stream::games`,
    /// `Limits::ratio`): `knowledge.max_unpack_ratio`.
    pub max_ratio: u64,
    /// The most Games of one file read through a table (`Limits::games`); a test sets fewer.
    max_games: usize,
    /// The most Games of a Slice `frequent` counts, the newest (`FREQUENT_GAMES`); a test sets fewer.
    pub(crate) frequent_games: usize,
    /// Games an import adds before it may set the indexes aside (`Bulk`); a test sets fewer.
    pub bulk_after: usize,
}

impl Library {
    /// Opens the Library at `path`, made with its tables when it is new.
    pub fn open(path: &Path) -> Result<Library> {
        let mut conn = Connection::open(path)?;
        // A new Library gives the pages of Games pruned back to the disk (`compact`). Set
        // before its first table, or it does nothing.
        conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        // The write-ahead log is cut back after an import's checkpoints, not left at its biggest.
        // A big import looks up each Game's chain of positions in `games_chain`: 64 MB keeps
        // that index of a few million Games in memory. Pages are taken only as they are read.
        conn.execute_batch("PRAGMA journal_size_limit = 67108864; PRAGMA cache_size = -65536;")?;
        key_functions(&conn)?;
        FORMAT.open(&mut conn)?;
        let lib = Library { conn, path: path.to_path_buf(), priority: DEFAULT_PRIORITY.map(String::from).to_vec(), batch: DEFAULT_BATCH, max_ratio: bragd_core::config::MAX_UNPACK_RATIO, max_games: Limits::default().games, frequent_games: crate::slice::FREQUENT_GAMES, bulk_after: BULK_AFTER };
        lib.indexes_again()?;
        Ok(lib)
    }

    /// Does what a big import left for its end, should it have been cut off before (`Bulk`):
    /// writes its positions, makes the indexes again and finds its Near-duplicates. Not while an
    /// import still holds them.
    fn indexes_again(&self) -> Result<()> {
        let have: i64 = self.conn.query_row(&format!("SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name IN ('{}')", LATER_NAMES.join("', '")), [], |r| r.get(0))?;
        // A big import cut off leaves its lock file, and maybe its indexes aside.
        if have as usize == LATER_NAMES.len() && !lock_path(&self.path).exists() {
            return Ok(());
        }
        let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock_path(&self.path))?;
        if lock.try_lock().is_ok() {
            let next: i64 = self.conn.query_row("SELECT coalesce(max(id), 0) + 1 FROM games", [], |r| r.get(0))?;
            if let Some((from, full)) = std::fs::read_to_string(lock_path(&self.path)).ok().as_deref().and_then(|t| Bulk::read_mark(t, next)) {
                index_positions(&self.conn, from)?;
                self.conn.execute_batch(LATER_INDEXES)?;
                near_from(&self.conn, from, full, NEAR_CANDIDATES)?;
                shorter_waiting(&self.conn)?;
                let _ = std::fs::remove_file(lock_path(&self.path));
                return Ok(());
            }
            // No mark that can be read: the Games it added have no rows in `positions` yet, found
            // by their last position, and its Near-duplicates are looked for from the first of
            // them, or among every Game should it have written its positions already.
            self.conn.execute_batch(
                "CREATE TEMP TABLE IF NOT EXISTS unplaced (id INTEGER PRIMARY KEY); DELETE FROM temp.unplaced;
                 INSERT INTO temp.unplaced SELECT g.id FROM games g WHERE length(g.keys) > 0
                     AND NOT EXISTS (SELECT 1 FROM positions p WHERE p.hash = key_at(g.keys, length(g.keys) / 8) AND p.ply = length(g.keys) / 8 AND p.game_id = g.id);",
            )?;
            let from: i64 = self.conn.query_row("SELECT coalesce(min(id), 1) FROM temp.unplaced", [], |r| r.get(0))?;
            self.conn.execute_batch(&format!("INSERT OR IGNORE INTO positions (hash, ply, game_id) {PLY_ROWS} WHERE g.id IN (SELECT id FROM temp.unplaced) ORDER BY 1, 2, 3; DROP TABLE temp.unplaced;"))?;
            self.conn.execute_batch(LATER_INDEXES)?;
            // shortcut: no cap on the candidates, costly for a common position, but only for a record
            // that cannot be read, where Games already linked could fill a cap before the new ones.
            near_from(&self.conn, from, true, -1)?;
            // Found by `near_from` already: only emptied.
            self.conn.execute("DELETE FROM chains_waiting", [])?;
            let _ = std::fs::remove_file(lock_path(&self.path));
            drop(lock);
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Sets which Sources win a header conflict, first first. It applies to the Games merged from now on.
    pub fn set_priority(&mut self, sources: &[&str]) {
        self.priority = sources.iter().map(|s| s.trim().to_lowercase()).collect();
    }

    /// How many Games the Library holds.
    pub fn count(&self) -> Result<u64> {
        Ok(self.conn.query_row("SELECT count(*) FROM games", [], |r| r.get::<_, i64>(0))? as u64)
    }

    /// Adds one Game from `source`, merged into its Duplicate when there is one, in a
    /// transaction of its own.
    pub fn add(&mut self, game: &NewGame, source: &str, source_ref: &str) -> Result<Added> {
        let tx = self.conn.transaction()?;
        let (added, _) = add_in(&tx, &self.priority, game, source, source_ref, true, true)?;
        tx.commit()?;
        Ok(added)
    }

    /// Imports every Game of the Foreign database at `path` as coming from `source`, `batch`
    /// Games a transaction. `progress` hears after each batch; `stop` is asked between Games,
    /// and true ends the import there: the batch under way is rolled back, the ones before stay.
    pub fn import(&mut self, path: &Path, source: &str, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(&Progress)) -> Result<Progress> {
        self.import_with(path, source, None, stop, progress)
    }

    /// `import`, leaving out the Games `rule` strips: they are counted, never stored. A PGN or
    /// PDN file, packed or not, and a zip of game files are read as a stream (`stream`), never
    /// unpacked to disk; a zip's SGF, KIF and CSA files, which hold a game or a few, are
    /// unpacked one at a time beside it and removed once read.
    pub fn import_with(&mut self, path: &Path, source: &str, rule: Option<&StripRule>, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(&Progress)) -> Result<Progress> {
        let mut all = import_routes(path, source, &mut [(self, rule)], stop, &mut |_, p| progress(p))?;
        Ok(all.remove(0))
    }

    /// The SGF, KIF and CSA files of the zip at `path`, each unpacked beside it, imported and
    /// removed, counting on from `p`.
    fn import_zip_others(&mut self, path: &Path, source: &str, rule: Option<&StripRule>, mut p: Progress, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(&Progress)) -> Result<Progress> {
        /// The most one such file may unpack to: more is taken for a zip bomb.
        const MAX: u64 = 256 << 20;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?).map_err(io::Error::other)?;
        for i in 0..zip.len() {
            let mut m = match zip.by_index(i) {
                Ok(m) => m,
                Err(e) => {
                    p.error.get_or_insert(e.to_string());
                    continue;
                }
            };
            let Some(name) = m.enclosed_name().and_then(|n| n.file_name().map(|n| n.to_string_lossy().into_owned())) else { continue };
            let lower = name.to_ascii_lowercase();
            if !m.is_file() || !(crate::stream::importable(&lower) && !crate::stream::is_text(&lower)) {
                continue;
            }
            let to = path.with_file_name(format!(".{}.{name}", path.file_name().unwrap_or_default().to_string_lossy()));
            let copied = std::fs::File::create(&to).and_then(|mut f| io::copy(&mut io::Read::take(&mut m, MAX + 1), &mut f));
            let before = p.error.take();
            let got = match copied {
                Ok(n) if n <= MAX => self.import_reader(&to, source, rule, p.clone(), stop, progress),
                Ok(_) => Err(io::Error::other(format!("unpacks to more than {MAX} bytes")).into()),
                Err(e) => Err(e.into()),
            };
            let _ = std::fs::remove_file(&to);
            // One file that cannot be read does not keep the others out.
            match got {
                Ok(got) => p = got,
                Err(Error::Io(e)) if !local_fault(&e) => p.error = Some(e.to_string()),
                Err(e) => return Err(e),
            }
            p.error = before.or(p.error.map(|e| format!("{name}: {e}")));
            if p.cancelled {
                break;
            }
        }
        Ok(p)
    }

    /// `import_with` through the table a reader makes of the file, counting on from `p`.
    fn import_reader(&mut self, path: &Path, source: &str, rule: Option<&StripRule>, mut p: Progress, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(&Progress)) -> Result<Progress> {
        let reader = Reader::open(path, Limits { games: self.max_games, ratio: self.max_ratio, ..Limits::default() })?;
        let mut bulk = Bulk::new(self)?;
        let read = self.read_batches(&reader, path, source, rule, &mut bulk, &mut p, stop, progress);
        // The indexes come back even when the import failed or was stopped.
        let near = bulk.finish(&self.conn, &self.path);
        read?;
        p.near_duplicates += near?;
        progress(&p);
        Ok(p)
    }

    /// `import_reader`'s batches, written into `p` as they are committed.
    #[allow(clippy::too_many_arguments)]
    fn read_batches(&mut self, reader: &Reader, path: &Path, source: &str, rule: Option<&StripRule>, bulk: &mut Bulk, p: &mut Progress, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(&Progress)) -> Result<()> {
        let batch = self.batch.max(1);
        let mut i = 0usize;
        // Games read ahead, a bunch at a time on every core.
        let mut ahead = std::collections::VecDeque::new();
        'batches: loop {
            let tx = self.conn.transaction()?;
            let mut done = Progress { committed: p.committed, ..p.clone() };
            for _ in 0..batch {
                if stop() {
                    p.cancelled = true;
                    // Dropped, the transaction rolls back.
                    break 'batches;
                }
                if ahead.is_empty() {
                    ahead.extend(reader.games(i, PARSE_BUNCH));
                }
                let Some(game) = ahead.pop_front().flatten() else {
                    tx.commit()?;
                    done.committed = done.added + done.merged;
                    let (ended, missing) = reader.ended();
                    done.missing += missing;
                    done.capped |= ended.capped;
                    done.error = done.error.or(ended.error);
                    *p = done;
                    break 'batches;
                };
                i += 1;
                done.read += 1;
                let Ok(game) = game else {
                    done.skipped += 1;
                    continue;
                };
                if rule.is_some_and(|r| !r.keeps(&game)) {
                    done.stripped += 1;
                    continue;
                }
                let source_ref = format!("{}#{i}", path.display());
                match add_in(&tx, &self.priority, &game, source, &source_ref, !bulk.on(), !bulk.aside)? {
                    (Added::New(_), near) => {
                        done.added += 1;
                        done.near_duplicates += near;
                    }
                    (Added::Merged(_), _) => done.merged += 1,
                }
            }
            tx.commit()?;
            done.committed = done.added + done.merged;
            *p = done;
            progress(p);
            bulk.batch_done(&self.conn, &self.path, p.added)?;
        }
        Ok(())
    }

    /// The Sources a Game came from: source, its reference, when it was fetched (Unix seconds).
    pub fn sources(&self, id: i64) -> Result<Vec<(String, String, i64)>> {
        let mut st = self.conn.prepare("SELECT source, source_ref, fetched_at FROM game_sources WHERE game_id = ? ORDER BY rowid")?;
        let rows = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A Game's merged headers.
    pub fn headers(&self, id: i64) -> Result<Map<String, Value>> {
        let json: String = self.conn.query_row("SELECT headers FROM games WHERE id = ?", [id], |r| r.get(0))?;
        Ok(serde_json::from_str(&json).unwrap_or_default())
    }

    /// Merges the headers of every Game with more than one Source again, by the priority set
    /// now: what "Dedupe now" does after the Source priority changed. `stop` is asked between
    /// Games; the Games merged before it said stop stay merged. How many Games were merged.
    pub fn merge_again(&mut self, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, usize)) -> Result<usize> {
        let ids: Vec<i64> = {
            let mut st = self.conn.prepare("SELECT game_id FROM game_sources GROUP BY game_id HAVING count(*) > 1 ORDER BY game_id")?;
            st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let mut done = 0;
        for chunk in ids.chunks(self.batch.max(1)) {
            let tx = self.conn.transaction()?;
            for id in chunk {
                if stop() {
                    tx.commit()?;
                    return Ok(done);
                }
                let result: String = tx.query_row("SELECT result FROM games WHERE id = ?", [id], |r| r.get(0))?;
                merge_headers(&tx, &self.priority, *id, &result)?;
                done += 1;
            }
            tx.commit()?;
            progress(done, ids.len());
        }
        Ok(done)
    }

    /// Bytes the Library takes on disk: its file and its write-ahead log.
    pub fn size(&self) -> u64 {
        let wal = PathBuf::from(format!("{}-wal", self.path.display()));
        [self.path.as_path(), wal.as_path()].iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum()
    }

    /// Deletes the Games no Source wants any more: those each of whose Sources has a Strip rule
    /// in `rules` (by Source id) that strips them, judged by their merged headers. A Game that
    /// another Source brought too, one without a rule or whose rule keeps it, stays. Then the
    /// space is given back (`compact`). `only`: just the Games that Source brought are looked
    /// at. `dry_run`: nothing is deleted, and `bytes` is an estimate. `stop` is asked between chunks of Games; `progress` hears Games looked at, of all.
    pub fn prune(&mut self, rules: &BTreeMap<String, StripRule>, dry_run: bool, only: Option<&str>, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(u64, u64)) -> Result<Pruned> {
        const CHUNK: i64 = 5000;
        let of = self.count()?;
        let mut out = Pruned { of, dry_run, ..Default::default() };
        let rules: BTreeMap<&str, &StripRule> = rules.iter().filter(|(_, r)| !r.is_empty()).map(|(s, r)| (s.as_str(), r)).collect();
        let (mut after, mut seen) = (0i64, 0u64);
        while !rules.is_empty() {
            if stop() {
                out.cancelled = true;
                break;
            }
            let chunk: Vec<(i64, String, i64, String, String, String)> = {
                let mut st = self.conn.prepare_cached(
                    "SELECT g.id, g.variant, g.ply_count, g.result, g.headers, group_concat(s.source, char(31)) FROM games g JOIN game_sources s ON s.game_id = g.id
                     WHERE g.id > ? GROUP BY g.id ORDER BY g.id LIMIT ?",
                )?;
                st.query_map(params![after, CHUNK], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?
            };
            let Some(last) = chunk.last() else { break };
            after = last.0;
            seen += chunk.len() as u64;
            let doomed: Vec<i64> = chunk
                .iter()
                .filter(|(_, variant, plies, result, headers, sources)| {
                    let h: Map<String, Value> = serde_json::from_str(headers).unwrap_or_default();
                    let get = |k: &str| h.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).and_then(|(_, v)| v.as_str());
                    let mut sources = sources.split('\u{1f}');
                    only.is_none_or(|o| sources.clone().any(|s| s == o)) && sources.all(|s| rules.get(s).is_some_and(|r| !r.keeps_with(get, variant, *plies as usize, result)))
                })
                .map(|c| c.0)
                .collect();
            out.games += doomed.len() as u64;
            if !dry_run && !doomed.is_empty() {
                let tx = self.conn.transaction()?;
                {
                    let mut del = tx.prepare_cached("DELETE FROM games WHERE id = ?")?;
                    let mut keys = tx.prepare_cached("SELECT keys FROM games WHERE id = ?")?;
                    let mut unplace = tx.prepare_cached("DELETE FROM positions WHERE hash = ?1 AND ply = ?2 AND game_id = ?3")?;
                    for id in &doomed {
                        // Its positions first, each found by its key: `positions` has no index by Game.
                        for (ply, k) in keys_of(&keys.query_row([id], |r| r.get::<_, Vec<u8>>(0))?).into_iter().enumerate() {
                            unplace.execute(params![k as i64, ply as i64 + 1, id])?;
                        }
                        del.execute([id])?;
                    }
                }
                tx.commit()?;
            }
            progress(seen, of);
        }
        if dry_run {
            out.bytes = (self.size() as u128 * out.games as u128 / of.max(1) as u128) as u64;
        } else if out.games > 0 {
            out.bytes = self.compact()?;
        }
        Ok(out)
    }

    /// Gives the space of deleted Games back to the disk: the bytes freed. A Library made
    /// before Libraries freed pages as they went is rewritten whole (`VACUUM`), which needs
    /// about as much free space as it takes, for a while.
    pub fn compact(&self) -> Result<u64> {
        let before = self.size();
        let incremental: i64 = self.conn.query_row("PRAGMA auto_vacuum", [], |r| r.get(0))?;
        self.conn.execute_batch(if incremental == 2 { "PRAGMA incremental_vacuum;" } else { "VACUUM;" })?;
        self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(before.saturating_sub(self.size()))
    }

    /// The Game `id`'s two players, the first Side's first, as the Games list shows them.
    pub fn sides_of(&self, id: i64) -> Result<(String, String)> {
        Ok(self.conn.query_row("SELECT white, black FROM games WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }

    /// How many Games of `family` it holds; every Game with None.
    pub fn count_of(&self, family: Option<&str>) -> Result<u64> {
        let n: i64 = match family {
            Some(f) => self.conn.prepare_cached(COUNT_OF_FAMILY)?.query_row([f], |r| r.get(0))?,
            None => self.conn.prepare_cached(COUNT_ALL)?.query_row([], |r| r.get(0))?,
        };
        Ok(n as u64)
    }

    /// The Near-duplicates of `family` (every Family with None) found, for review: the shorter
    /// Game's id, then the longer's.
    pub fn near_duplicates(&self, limit: usize, family: Option<&str>) -> Result<Vec<(i64, i64)>> {
        let mut st = self.conn.prepare("SELECT n.short_id, n.long_id FROM near_duplicates n JOIN games g ON g.id = n.short_id WHERE ?2 IS NULL OR g.family = ?2 ORDER BY n.short_id, n.long_id LIMIT ?1")?;
        let rows = st.query_map(params![limit as i64, family], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many Near-duplicate pairs of `family` there are.
    pub fn near_duplicate_count(&self, family: Option<&str>) -> Result<u64> {
        Ok(self.conn.prepare_cached(NEAR_DUPLICATES)?.query_row([family], |r| r.get::<_, i64>(0))? as u64)
    }

    /// The Games of `family` merged from more than one Source, by id, at most `limit` of them:
    /// the Duplicates found, for review.
    pub fn merged(&self, limit: usize, family: Option<&str>) -> Result<Vec<i64>> {
        let mut st = self.conn.prepare("SELECT s.game_id FROM game_sources s JOIN games g ON g.id = s.game_id WHERE ?2 IS NULL OR g.family = ?2 GROUP BY s.game_id HAVING count(*) > 1 ORDER BY s.game_id LIMIT ?1")?;
        let rows = st.query_map(params![limit as i64, family], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The Game families of the Games it holds, by key. A whole scan: asked only for a Slice
    /// that names neither a Family nor a Variant.
    pub fn families(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT DISTINCT family FROM games ORDER BY family")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// How many Games of `family` were merged from more than one Source: every Duplicate, not
    /// only the ones `merged` lists.
    pub fn merged_count(&self, family: Option<&str>) -> Result<u64> {
        Ok(self.conn.prepare_cached(DUPLICATES)?.query_row([family], |r| r.get::<_, i64>(0))? as u64)
    }

    /// A Game as kept, to show it: its Family, Variant, start position, main line and result.
    pub fn stored(&self, id: i64) -> Result<Stored> {
        let (family, variant, start, moves, result) = self.conn.query_row("SELECT family, variant, start, moves, result FROM games WHERE id = ?", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get(4)?))
        })?;
        Ok(Stored { id, family, variant, start, moves: moves.split_whitespace().map(String::from).collect(), result, headers: self.headers(id)?, notes: self.notes(id)? })
    }

    /// A Game as a list of Games shows it, in one query: what `sides_of`, `headers` and
    /// `stored` give, without its moves or Notes.
    pub fn listed(&self, id: i64) -> Result<Listed> {
        let (white, black, headers, result, moves) = self.conn.query_row("SELECT white, black, headers, result, moves FROM games WHERE id = ?", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?, r.get::<_, String>(4)?))
        })?;
        Ok(Listed { white, black, headers: serde_json::from_str(&headers).unwrap_or_default(), result, plies: moves.split_whitespace().count() })
    }

    /// A Game's Comments and NAGs: those of the Source ranked first (`priority`, then the order
    /// they came) that has any. A Duplicate's Notes are never mixed from several Sources.
    pub fn notes(&self, id: i64) -> Result<Vec<Note>> {
        let mut st = self.conn.prepare("SELECT source, notes FROM game_sources WHERE game_id = ? AND notes IS NOT NULL ORDER BY rowid")?;
        let rows: Vec<(String, String)> = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let rank = |s: &str| self.priority.iter().position(|p| p.eq_ignore_ascii_case(s.trim())).unwrap_or(self.priority.len());
        Ok(rows.iter().min_by_key(|(s, _)| rank(s)).and_then(|(_, n)| serde_json::from_str(n).ok()).unwrap_or_default())
    }
}

/// A Game as a list of Games shows it (`Library::listed`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub white: String,
    pub black: String,
    pub headers: Map<String, Value>,
    pub result: String,
    pub plies: usize,
}

/// A Game as a Library keeps it (`Library::stored`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stored {
    pub id: i64,
    pub family: String,
    pub variant: String,
    /// `None` for the Variant's usual start.
    pub start: Option<String>,
    pub moves: Vec<String>,
    pub result: String,
    pub headers: Map<String, Value>,
    /// Its Comments and NAGs by ply (`Library::notes`).
    pub notes: Vec<Note>,
}

/// Imports every Game of the Foreign database at `path`, as coming from `source`, into each
/// Library of `routes` whose Strip rule keeps it: a Game no rule keeps is stored nowhere. A
/// PGN or PDN file, packed or not, and a zip's game files are read once for all of them, each
/// Library writing its own batches (`Library::batch`) in transactions of its own. `progress`
/// hears the route's index and its progress after each of its batches; `stop` is asked between
/// Games, and true ends every import there: each batch under way is rolled back. A file that
/// could not be read to its end keeps the Games before that, and its progress says why
/// (`Progress::whole`); one that gave no Game at all is an error.
pub fn import_routes(path: &Path, source: &str, routes: &mut [(&mut Library, Option<&StripRule>)], stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, &Progress)) -> Result<Vec<Progress>> {
    let all = import_file(path, source, routes, stop, progress)?;
    match all.iter().find(|p| p.read == 0 && !p.cancelled).and_then(|p| p.error.clone()) {
        Some(e) => Err(io::Error::other(e).into()),
        None => Ok(all),
    }
}

/// `import_routes`, with a file that gave no Game among those not read to their end.
fn import_file(path: &Path, source: &str, routes: &mut [(&mut Library, Option<&StripRule>)], stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, &Progress)) -> Result<Vec<Progress>> {
    if !crate::stream::streams(path) {
        // shortcut: a file read through a table (SCID, CBH, a lone SGF) is read once per Route; read it once when a Source brings such files often.
        return routes.iter_mut().enumerate().map(|(i, (lib, rule))| lib.import_reader(path, source, rule.filter(|r| !r.is_empty()), Progress::default(), stop, &mut |p| progress(i, p))).collect();
    }
    let ways: Vec<(&Library, Option<&StripRule>)> = routes.iter().map(|(lib, rule)| (&**lib, *rule)).collect();
    let mut all = stream_into(path, source, &ways, stop, progress)?;
    if crate::stream::is_zip(path) {
        for (i, (lib, rule)) in routes.iter_mut().enumerate() {
            if !all[i].cancelled {
                all[i] = lib.import_zip_others(path, source, rule.filter(|r| !r.is_empty()), all[i].clone(), stop, &mut |p| progress(i, p))?;
            }
        }
    }
    Ok(all)
}

/// The streamed part of `import_routes`: one read of `path`, each Game offered to every way.
fn stream_into(path: &Path, source: &str, ways: &[(&Library, Option<&StripRule>)], stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, &Progress)) -> Result<Vec<Progress>> {
    // Every Library has the user's ratio; the strictest wins if they differ.
    let max_ratio = ways.iter().map(|(lib, _)| lib.max_ratio).min().unwrap_or(bragd_core::config::MAX_UNPACK_RATIO);
    /// One Library's side of the import: the last batch written, and the one under way.
    struct Way<'c> {
        conn: &'c Connection,
        path: &'c Path,
        bulk: Bulk,
        priority: &'c [String],
        batch: usize,
        rule: Option<&'c StripRule>,
        tx: Option<rusqlite::Transaction<'c>>,
        in_batch: usize,
        p: Progress,
        done: Progress,
    }
    let mut ways: Vec<Way> = ways
        .iter()
        .map(|(lib, rule)| {
            Ok(Way { conn: &lib.conn, path: &lib.path, bulk: Bulk::new(lib)?, priority: &lib.priority, batch: lib.batch.max(1), rule: rule.filter(|r| !r.is_empty()), tx: Some(lib.conn.unchecked_transaction()?), in_batch: 0, p: Progress::default(), done: Progress::default() })
        })
        .collect::<Result<_>>()?;
    let (mut failed, mut n, mut cancelled, mut gave_up) = (None::<Error>, 0usize, false, false);
    // Games too long to read whole (`scan::Head::text`): counted as not read, never stored cut.
    let mut too_long = 0usize;
    // Each Game read, offered to every way; false once one failed.
    let mut offer = |game: NewGame, source_ref: String| -> bool {
        for (i, w) in ways.iter_mut().enumerate() {
            w.done.read += 1;
            if w.rule.is_some_and(|r| !r.keeps(&game)) {
                w.done.stripped += 1;
            } else {
                match add_in(w.tx.as_ref().expect("a transaction is open"), w.priority, &game, source, &source_ref, !w.bulk.on(), !w.bulk.aside) {
                    Ok((Added::New(_), near)) => {
                        w.done.added += 1;
                        w.done.near_duplicates += near;
                    }
                    Ok((Added::Merged(_), _)) => w.done.merged += 1,
                    Err(e) => {
                        failed = Some(e);
                        return false;
                    }
                }
            }
            w.in_batch += 1;
            if w.in_batch == w.batch {
                let c = w.tx.take().expect("a transaction is open").commit().map_err(Error::from);
                // Indexes are set aside between two transactions: the next one starts without them.
                match c.and_then(|()| w.bulk.batch_done(w.conn, w.path, w.done.added)).and_then(|()| Ok(w.conn.unchecked_transaction()?)) {
                    Ok(t) => w.tx = Some(t),
                    Err(e) => {
                        failed = Some(e);
                        return false;
                    }
                }
                w.in_batch = 0;
                w.done.committed = w.done.added + w.done.merged;
                w.p = w.done.clone();
                progress(i, &w.p);
            }
        }
        true
    };
    // Games are read in turn, parsed a bunch at a time on every core, and offered in turn.
    let mut bunch: Vec<(Format, Vec<u8>, String)> = Vec::with_capacity(PARSE_BUNCH);
    let mut offer_bunch = |bunch: &mut Vec<(Format, Vec<u8>, String)>| -> bool {
        let games = parse_all(bunch);
        bunch.drain(..).zip(games).all(|((_, _, source_ref), game)| offer(game, source_ref))
    };
    let read = crate::stream::file_games(path, max_ratio, stop, &mut |member, format, text, cut| {
        if stop() {
            // The Games read before go where they would have gone one by one: the batch under
            // way is then rolled back.
            offer_bunch(&mut bunch);
            cancelled = true;
            return false;
        }
        n += 1;
        if cut {
            too_long += 1;
            return true;
        }
        let source_ref = if member.is_empty() { format!("{}#{n}", path.display()) } else { format!("{}!{member}#{n}", path.display()) };
        bunch.push((format, text.to_vec(), source_ref));
        gave_up = bunch.len() == PARSE_BUNCH && !offer_bunch(&mut bunch);
        !gave_up
    });
    if !cancelled && !gave_up {
        offer_bunch(&mut bunch);
    }
    drop(offer_bunch);
    let error = match read {
        // Stopped between two games' worth of bytes, as in a stream with no games in it.
        Err(_) if stop() => {
            cancelled = true;
            None
        }
        r => r.err().map(|e| e.to_string()),
    };
    if let Some(e) = failed {
        for mut w in ways {
            drop(w.tx.take());
            let _ = w.bulk.finish(w.conn, w.path);
        }
        return Err(e);
    }
    let mut out = Vec::with_capacity(ways.len());
    for (i, mut w) in ways.into_iter().enumerate() {
        if cancelled {
            // Dropped, the batch under way rolls back.
            drop(w.tx.take());
            w.p.cancelled = true;
        } else {
            w.tx.take().expect("a transaction is open").commit()?;
            w.done.read += too_long;
            w.done.skipped += too_long;
            w.done.committed = w.done.added + w.done.merged;
            w.done.error.clone_from(&error);
            w.p = w.done;
        }
        w.p.near_duplicates += w.bulk.finish(w.conn, w.path)?;
        progress(i, &w.p);
        out.push(w.p);
    }
    Ok(out)
}

/// Games parsed at a time during a streamed import (`parse_all`).
const PARSE_BUNCH: usize = 512;

/// The threads an import reads Games on: one a core, at most 16.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 16)
}

/// The Games of `texts` read (`read_game`), in their order, on as many threads as there are cores.
fn parse_all(texts: &[(Format, Vec<u8>, String)]) -> Vec<NewGame> {
    let per = texts.len().div_ceil(threads()).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = texts.chunks(per).map(|part| s.spawn(move || part.iter().map(|(f, t, _)| read_game(*f, t)).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|h| h.join().expect("a Game parses without panicking")).collect()
    })
}

/// `Library::add` inside the transaction `tx`; with the Near-duplicate pairs it found. `now`:
/// not in a big import (`Bulk`), so put its positions in `positions` and look for its
/// Near-duplicates now; a big import does all of it at its end. `shorter`: a big import keeps
/// its chain in `chains_waiting`, to look for the shorter Games it extends at its end; one as big
/// as the Library looks for them from the Library's Games instead (`near_from`).
fn add_in(tx: &Connection, priority: &[String], g: &NewGame, source: &str, source_ref: &str, now: bool, shorter: bool) -> Result<(Added, usize)> {
    let chain = g.chain();
    let hash = *chain.last().expect("the chain has its start") as i64;
    let moves = g.moves.join(" ");
    let n = g.moves.len();
    let fetched = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let own: Map<String, Value> = g.headers.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    let own = Value::Object(own).to_string();
    let notes = (!g.notes.is_empty()).then(|| serde_json::to_string(&g.notes).expect("Notes serialise"));
    // Cached statements: an import runs these once per Game, millions of times.
    let same: Option<i64> = tx
        .prepare_cached("SELECT id FROM games WHERE zobrist_chain_hash = ?1 AND family = ?2 AND variant = ?3 AND moves = ?4 AND start IS ?5")?
        .query_row(params![hash, g.family, g.variant, moves, g.start], |r| r.get(0))
        .optional()?;
    if let Some(id) = same {
        // The same Source and file again (a file imported or fetched again, its Games maybe moved)
        // keeps its one row, at the Game's new place, with its Notes up to date.
        let again = tx
            .prepare_cached(concat!("UPDATE game_sources SET source_ref = ?3, notes = ?4 WHERE game_id = ?1 AND source = ?2 AND ", file_of!("source_ref"), " = ", file_of!("?3")))?
            .execute(params![id, source, source_ref, notes])?;
        if again == 0 {
            tx.prepare_cached("INSERT INTO game_sources (game_id, source, source_ref, fetched_at, headers, notes) VALUES (?, ?, ?, ?, ?, ?)")?.execute(params![id, source, source_ref, fetched, own, notes])?;
        }
        merge_headers(tx, priority, id, &g.result)?;
        return Ok((Added::Merged(id), 0));
    }
    let last = *g.keys.last().unwrap_or(&g.start_key);
    // A new Game has one Source: its headers are merged here, written once with the row.
    let m = Merged::of([own.as_str()], &g.result);
    tx.prepare_cached(
        "INSERT INTO games (family, variant, headers, white, black, white_elo, black_elo, date, event, site, eco, opening, result, moves, start, ply_count, zobrist_final, zobrist_chain_hash, keys)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )?
    .execute(params![g.family, g.variant, m.headers, m.white, m.black, m.white_elo, m.black_elo, m.date, m.event, m.site, m.eco, m.opening, m.result, moves, g.start, n as i64, last as i64, hash, key_blob(&g.keys)])?;
    let id = tx.last_insert_rowid();
    tx.prepare_cached("INSERT INTO game_sources (game_id, source, source_ref, fetched_at, headers, notes) VALUES (?, ?, ?, ?, ?, ?)")?.execute(params![id, source, source_ref, fetched, own, notes])?;
    if now {
        // One statement for all its positions: some eighty a Game.
        tx.prepare_cached("INSERT OR IGNORE INTO positions (hash, ply, game_id) SELECT value, key + 1, ?1 FROM json_each(?2)")?.execute(params![id, json_keys(&g.keys)])?;
    }
    let near = if n < NEAR_MIN_PLIES {
        0
    } else if now {
        near_duplicates(tx, g, id, &moves, &chain)?
    } else {
        if shorter && n > NEAR_MIN_PLIES {
            // Appended in the order of the Games: one row a Game, not a search a ply.
            tx.prepare_cached("INSERT INTO chains_waiting (game_id, chain) VALUES (?, ?)")?.execute(params![id, key_blob(&chain[NEAR_MIN_PLIES..n])])?;
        }
        0
    };
    Ok((Added::New(id), near))
}

/// A Game shorter than this is no Near-duplicate, nor has one: an abort after `1.e4` would be
/// the start of every e4 Game in the Library.
const NEAR_MIN_PLIES: usize = 10;
/// The most candidates each search reads: a common opening position is shared by millions
/// of Games in a Lichess month.
const NEAR_CANDIDATES: i64 = 50;

/// The shorter Games a Game may be a prefix of, by the chains of its plies from
/// [`NEAR_MIN_PLIES`] on: one search of `games_chain` a ply.
const SHORTER: &str = "SELECT id, moves FROM games WHERE zobrist_chain_hash IN (SELECT value FROM json_each(?1)) AND family = ?2 AND variant = ?3 AND start IS ?4 AND id != ?5 LIMIT ?6";
/// The shorter Games the Games in `chains_waiting` may extend: every chain hash of theirs, sorted
/// first, so that `games_chain` is read in its order, once, not all over the file a ply. The
/// sorted hashes stream from the sort, with no copy of them kept: `LIMIT -1` keeps SQLite from
/// folding the sort away into the join (`estimate::SORT_BYTES_PER_GAME`).
const WAITING: &str = "SELECT w.game_id, g.id, g.family, g.variant, g.start, g.moves
     FROM (SELECT key_at(c.chain, s.value) AS hash, c.game_id FROM chains_waiting c, generate_series(1, length(c.chain) / 8) s ORDER BY 1 LIMIT -1) w
     CROSS JOIN games g ON g.zobrist_chain_hash = w.hash AND g.id != w.game_id";
/// The longer Games a Game may be the start of, by its last position: one search of `positions`.
const LONGER: &str = "SELECT g.id, g.moves FROM positions p JOIN games g ON g.id = p.game_id
     WHERE p.hash = ?1 AND p.ply = ?2 AND p.game_id >= ?8 AND p.game_id != ?7 AND g.ply_count > ?2 AND g.family = ?3 AND g.variant = ?4 AND g.start IS ?5 LIMIT ?6";

/// Records the Near-duplicates of the new Game `id`: longer Games it is a prefix of, and shorter
/// Games that are a prefix of it, of at least [`NEAR_MIN_PLIES`]. Candidates come from the
/// indexes, at most [`NEAR_CANDIDATES`] a search; the moves decide. A big import looks for both
/// at its end (`Bulk`).
fn near_duplicates(tx: &Connection, g: &NewGame, id: i64, moves: &str, chain: &[u64]) -> Result<usize> {
    let n = g.moves.len();
    let mut pairs: HashSet<(i64, i64)> = HashSet::new();
    pairs.extend(longer_of(tx, id, &g.family, &g.variant, g.start.as_deref(), n, g.keys[n - 1], 0, NEAR_CANDIDATES)?.into_iter().filter(|(_, theirs)| prefix_of(moves, theirs)).map(|(other, _)| (id, other)));
    // The chain after NEAR_MIN_PLIES … n-1 plies: a Game whose whole chain is one of them is a
    // shorter prefix.
    let mut st = tx.prepare_cached(SHORTER)?;
    let rows = st.query_map(params![json_keys(&chain[NEAR_MIN_PLIES..n]), g.family, g.variant, g.start, id, NEAR_CANDIDATES], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (other, theirs) = row?;
        if prefix_of(&theirs, moves) {
            pairs.insert((other, id));
        }
    }
    put_near(tx, pairs)
}

/// The longer Games, with their moves, that a Game of `n` plies ending in the position `last`
/// may be the start of: at most [`NEAR_CANDIDATES`] candidates, for `prefix_of` to decide.
/// `id`: the Game's own, whose own last position is left out before its row is read. Only
/// Games from `from` on are read, at most `limit` (-1: all).
#[allow(clippy::too_many_arguments)]
fn longer_of(tx: &Connection, id: i64, family: &str, variant: &str, start: Option<&str>, n: usize, last: u64, from: i64, limit: i64) -> Result<Vec<(i64, String)>> {
    let mut longer = tx.prepare_cached(LONGER)?;
    let rows = longer.query_map(params![last as i64, n as i64, family, variant, start, limit, id, from], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether the moves `short` are a strict start of the moves `long`.
fn prefix_of(short: &str, long: &str) -> bool {
    long.strip_prefix(short).is_some_and(|rest| rest.starts_with(' '))
}

/// Keys as a JSON array of the integers SQLite stores them as, for `json_each`.
fn json_keys(keys: &[u64]) -> String {
    format!("[{}]", keys.iter().map(|&k| (k as i64).to_string()).collect::<Vec<_>>().join(","))
}

/// Records the Near-duplicate pairs (short, long): how many were new.
fn put_near(tx: &Connection, pairs: impl IntoIterator<Item = (i64, i64)>) -> Result<usize> {
    let mut put = tx.prepare_cached("INSERT OR IGNORE INTO near_duplicates (short_id, long_id) VALUES (?, ?)")?;
    let mut found = 0;
    for (short, long) in pairs {
        found += put.execute(params![short, long])?;
    }
    Ok(found)
}

/// Games an import adds before it goes big (`Bulk`).
pub const BULK_AFTER: usize = 20_000;

/// A big import. Kept up Game by Game, an index takes a random place on disk for each Game, or
/// each position, which slows an import as the Library outgrows memory. Once an import has added
/// `Library::bulk_after` Games, its Games' rows in `positions` wait in their `games.keys` and go
/// in sorted at its end, and the longer Games each is the start of are looked for there, one
/// search a new Game. Their chains wait in `chains_waiting`, and the shorter Games they extend
/// are looked for at the end too, in one sorted pass over `games_chain`. Duplicates are still
/// found as the Games come, by `games_chain`. Once it has also added as many Games as the Library
/// had, it drops `LATER_INDEXES` and makes them again at its end in one sorted pass, and finds the
/// shorter Games from the Library's side instead, one search a Game of the Library: both cost the
/// whole table, so not sooner.
/// While it waits, the import holds a lock on the file `<library>-import`, which names the first
/// Game it left work for, so that another process opening the Library leaves that work to it, and
/// the next open does it should the import be cut off (`Library::indexes_again`).
struct Bulk {
    /// The Games the Library had when the import began, and how many it must add first.
    before: u64,
    after: usize,
    /// Once big: the first Game added since, and the lock.
    big: Option<(i64, std::fs::File)>,
    /// Whether `LATER_INDEXES` are aside, and the shorter Games are looked for at the end.
    aside: bool,
}

impl Bulk {
    fn new(lib: &Library) -> Result<Bulk> {
        lib.indexes_again()?;
        Ok(Bulk { before: lib.count()?, after: lib.bulk_after, big: None, aside: false })
    }

    fn on(&self) -> bool {
        self.big.is_some()
    }

    /// After a batch was written, with `added` Games added so far: goes big once the import is
    /// big enough, and sets the indexes aside once it is as big as the Library was.
    fn batch_done(&mut self, conn: &Connection, path: &Path, added: usize) -> Result<()> {
        if added < self.after {
            return Ok(());
        }
        if !self.on() {
            let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock_path(path))?;
            if lock.try_lock().is_err() {
                // Another import is big already.
                return Ok(());
            }
            let next: i64 = conn.query_row("SELECT coalesce(max(id), 0) + 1 FROM games", [], |r| r.get(0))?;
            self.big = Some((next, lock));
            self.mark()?;
        }
        if !self.aside && added as u64 >= self.before {
            self.aside = true;
            self.mark()?;
            conn.execute_batch(&LATER_NAMES.map(|n| format!("DROP INDEX IF EXISTS {n};")).concat())?;
        }
        Ok(())
    }

    /// Writes into the lock file what is left for the end: the first Game, and whether the
    /// shorter Games are looked for there too (`read_mark`).
    fn mark(&self) -> Result<()> {
        use std::io::{Seek as _, Write as _};
        let Some((from, lock)) = &self.big else { return Ok(()) };
        let mut f = lock;
        // The new text over the old first, then its length: never an empty file with work owed.
        let text = format!("{from} {}", u8::from(self.aside));
        f.rewind()?;
        f.write_all(text.as_bytes())?;
        f.set_len(text.len() as u64)?;
        f.sync_data()?;
        Ok(())
    }

    /// What `mark` wrote, in a Library whose next Game would be `next`; `None` for anything else.
    fn read_mark(text: &str, next: i64) -> Option<(i64, bool)> {
        let (from, full) = text.split_once(' ')?;
        let from: i64 = from.parse().ok().filter(|f| (1..=next).contains(f))?;
        Some((from, match full {
            "0" => false,
            "1" => true,
            _ => return None,
        }))
    }

    /// Writes the positions, makes the indexes again and finds the Near-duplicates left for the
    /// end: how many. The lock file goes once all of it is written.
    fn finish(&mut self, conn: &Connection, path: &Path) -> Result<usize> {
        let Some((from, lock)) = self.big.take() else { return Ok(0) };
        let full = std::mem::take(&mut self.aside);
        index_positions(conn, from)?;
        conn.execute_batch(LATER_INDEXES)?;
        #[cfg(test)]
        if tests::CUT_IN_FINISH.get() {
            return Err(Error::Io(io::Error::other("cut off")));
        }
        let found = near_from(conn, from, full, NEAR_CANDIDATES)? + shorter_waiting(conn)?;
        let _ = std::fs::remove_file(lock_path(path));
        drop(lock);
        Ok(found)
    }
}

/// The Near-duplicates a big import from Game `from` on left for its end (`Bulk`): how many new.
/// Each new Game as the shorter one, its longer Games by its last position, one search of
/// `positions` a Game, at most `cap` candidates (-1: all). `full`: each older Game too, as the
/// start of new Games, all of them.
fn near_from(conn: &Connection, from: i64, full: bool, cap: i64) -> Result<usize> {
    let mut found = 0;
    let tx = conn.unchecked_transaction()?;
    {
        // In the order of their last positions, so the positions are read in the order they are
        // kept, not all over the file.
        let mut st = tx.prepare("SELECT id, family, variant, start, ply_count, zobrist_final FROM games WHERE id >= ? AND ply_count >= ? ORDER BY zobrist_final")?;
        let rows = st.query_map(params![if full { 0 } else { from }, NEAR_MIN_PLIES as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?))
        })?;
        let mut moves_of = tx.prepare("SELECT moves FROM games WHERE id = ?")?;
        for row in rows {
            let (id, family, variant, start, n, last) = row?;
            // An older Game's longer ones are only new Games, as many as the import brought.
            let (min, limit) = if id >= from { (0, cap) } else { (from, -1) };
            let candidates = longer_of(&tx, id, &family, &variant, start.as_deref(), n as usize, last as u64, min, limit)?;
            if candidates.is_empty() {
                continue;
            }
            let moves: String = moves_of.query_row([id], |r| r.get(0))?;
            found += put_near(&tx, candidates.into_iter().filter(|(_, theirs)| prefix_of(&moves, theirs)).map(|(other, _)| (id, other)))?;
        }
    }
    tx.commit()?;
    Ok(found)
}

/// The shorter Games the Games in `chains_waiting` extend, in one sorted pass (`WAITING`), and
/// the table emptied: how many pairs are new.
fn shorter_waiting(conn: &Connection) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let mut pairs = vec![];
    {
        let mut st = tx.prepare_cached(WAITING)?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, String>(5)?)))?;
        // A chain hash found is nearly always a shorter Game: the new Game is read only then.
        let mut new = tx.prepare_cached("SELECT family, variant, start, moves FROM games WHERE id = ?")?;
        for row in rows {
            let (id, other, family, variant, start, theirs) = row?;
            let (f, v, s, moves): (String, String, Option<String>, String) = new.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            if (f, v, s) == (family, variant, start) && prefix_of(&theirs, &moves) {
                pairs.push((other, id));
            }
        }
    }
    let found = put_near(&tx, pairs)?;
    tx.execute("DELETE FROM chains_waiting", [])?;
    tx.commit()?;
    Ok(found)
}

/// The file a big import of the Library at `path` holds a lock on (`Bulk`).
fn lock_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}-import", path.display()))
}

/// Game `id`'s headers merged again from all its Sources: for each header, the value of the
/// Source ranked first in `priority` that has one (unknown Sources after, in the order they came).
fn merge_headers(tx: &Connection, priority: &[String], id: i64, moves_result: &str) -> Result<()> {
    let mut st = tx.prepare_cached("SELECT source, headers FROM game_sources WHERE game_id = ? ORDER BY rowid")?;
    let mut sources: Vec<(String, String)> = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let rank = |s: &str| priority.iter().position(|p| p.eq_ignore_ascii_case(s.trim())).unwrap_or(priority.len());
    sources.sort_by_key(|(s, _)| rank(s));
    let m = Merged::of(sources.iter().map(|(_, json)| json.as_str()), moves_result);
    tx.prepare_cached("UPDATE games SET headers = ?, white = ?, black = ?, white_elo = ?, black_elo = ?, date = ?, event = ?, site = ?, eco = ?, opening = ?, result = ? WHERE id = ?")?.execute(
        params![m.headers, m.white, m.black, m.white_elo, m.black_elo, m.date, m.event, m.site, m.eco, m.opening, m.result, id],
    )?;
    Ok(())
}

/// A Game's headers merged from its Sources' (`merge_headers`), and the columns read from them.
struct Merged {
    headers: String,
    white: String,
    black: String,
    white_elo: Option<i64>,
    black_elo: Option<i64>,
    date: String,
    event: String,
    site: String,
    eco: String,
    opening: String,
    result: String,
}

impl Merged {
    /// The headers of the Sources `ranked` (JSON objects, first first) merged: for each header,
    /// the first that has a value.
    fn of<'a>(ranked: impl IntoIterator<Item = &'a str>, moves_result: &str) -> Merged {
        let mut merged = Map::new();
        let mut seen: HashSet<String> = HashSet::new();
        for json in ranked {
            let Ok(Value::Object(h)) = serde_json::from_str::<Value>(json) else { continue };
            for (k, v) in h {
                if v.as_str().is_some_and(|s| !blank(s)) && seen.insert(k.to_ascii_lowercase()) {
                    merged.insert(k, v);
                }
            }
        }
        let get = |names: &[&str]| -> String {
            names.iter().find_map(|n| merged.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).and_then(|(_, v)| v.as_str())).unwrap_or("").trim().to_string()
        };
        let elo = |n: &str| get(&[n]).parse::<i64>().ok().filter(|&e| e > 0);
        Merged {
            white: get(&["White", "Red"]),
            black: get(&["Black"]),
            white_elo: elo("WhiteElo"),
            black_elo: elo("BlackElo"),
            date: get(&["Date", "UTCDate"]),
            event: get(&["Event"]),
            site: get(&["Site"]),
            eco: get(&["ECO"]),
            opening: get(&["Opening"]),
            result: Some(get(&["Result"])).filter(|r| !r.is_empty()).unwrap_or_else(|| moves_result.to_string()),
            headers: Value::Object(merged).to_string(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder in the temporary folder, gone when dropped.
    pub struct Dir(pub PathBuf);

    impl Dir {
        pub fn new(name: &str) -> Dir {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!("bragd-library-{name}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The Game of The Century (Byrne – Fischer, 1956), its first 41 moves and the result.
    pub const CENTURY: &str = "1. Nf3 Nf6 2. c4 g6 3. Nc3 Bg7 4. d4 O-O 5. Bf4 d5 6. Qb3 dxc4 7. Qxc4 c6 8. e4 Nbd7 9. Rd1 Nb6 10. Qc5 Bg4 11. Bg5 Na4 12. Qa3 Nxc3 13. bxc3 Nxe4 14. Bxe7 Qb6 15. Bc4 Nxc3 16. Bc5 Rfe8+ 17. Kf1 Be6 18. Bxb6 Bxc4+ 19. Kg1 Ne2+ 20. Kf1 Nxd4+ 21. Kg1 Ne2+ 22. Kf1 Nc3+ 23. Kg1 axb6 24. Qb4 Ra4 25. Qxb6 Nxd1 26. h3 Rxa2 27. Kh2 Nxf2 28. Re1 Rxe1 29. Qd8+ Bf8 30. Nxe1 Bd5 31. Nf3 Ne4 32. Qb8 b5 33. h4 h5 34. Ne5 Kg7 35. Kg1 Bc5+ 36. Kf1 Ng3+ 37. Ke1 Bb4+ 38. Kd1 Bb3+ 39. Kc1 Ne2+ 40. Kb1 Nc3+ 41. Kc1 Rc2#";

    thread_local! {
        /// Cuts a big import off inside its end, after its positions are written (`Bulk::finish`).
        pub(super) static CUT_IN_FINISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub fn pgn(tags: &[(&str, &str)], moves: &str, result: &str) -> String {
        let mut s: String = tags.iter().map(|(k, v)| format!("[{k} \"{v}\"]\n")).collect();
        s.push_str(&format!("[Result \"{result}\"]\n\n{moves} {result}\n\n"));
        s
    }

    /// A PGN with Comments and NAGs: the game's comment before the first move, a move's comment
    /// with its glyph, one after a later move. German, for *Translate*.
    pub const ANNOTATED: &str = include_str!("../tests/annotated.pgn");

    /// A Family's Games are counted through `games_family`: no step of a whole scan, however
    /// many Games of other Families the Library holds (#705).
    #[test]
    fn a_family_is_counted_without_a_scan() {
        let d = Dir::new("count-of");
        let mut lib = Library::open(&d.0.join("c.bragd")).unwrap();
        let firsts = ["a3", "a4", "b3", "b4", "c3", "c4", "d3", "d4", "e3", "e4", "f3", "f4", "g3", "g4", "h3", "h4", "Na3", "Nc3", "Nf3", "Nh3"];
        for (i, m) in firsts.iter().enumerate() {
            lib.add(&NewGame::from_chess(&pgn::parse(&pgn(&[], &format!("1. {m}"), "*"))), "mine", &format!("a.pgn#{i}")).unwrap();
        }
        lib.add(&NewGame::from_go(&go::parse(b"(;FF[4]GM[1]SZ[9];B[df];W[cf])")), "mine", "b.sgf#1").unwrap();
        assert_eq!((lib.count_of(Some("go")).unwrap(), lib.count_of(Some("chess")).unwrap(), lib.count_of(None).unwrap()), (1, 20, 21));
        let st = lib.conn().prepare_cached(COUNT_OF_FAMILY).unwrap();
        assert_eq!(st.get_status(rusqlite::StatementStatus::FullscanStep), 0, "rows stepped through by a whole scan");
    }

    /// A Library of `n` Games, each from two Sources and each the start of a longer Game: `n`
    /// Duplicates and `n` Near-duplicate pairs, all chess.
    fn duplicated(name: &str, n: usize) -> (Dir, Library) {
        let d = Dir::new(name);
        let mut lib = Library::open(&d.0.join("d.bragd")).unwrap();
        let firsts = ["a3", "a4", "b3", "b4", "d3", "d4", "e3", "e4", "f3", "f4", "g3", "g4", "h3", "h4"];
        for (i, m) in firsts[..n].iter().enumerate() {
            let short = format!("1. {m} Nf6 2. Nc3 Nc6 3. Nb1 Nb8 4. Nc3 Nc6 5. Nb1 Nb8 6. Nc3 Nc6");
            let game = |moves: &str| NewGame::from_chess(&pgn::parse(&pgn(&[], moves, "*")));
            lib.add(&game(&short), "mine", &format!("a.pgn#{i}")).unwrap();
            lib.add(&game(&short), "twic", &format!("b.pgn#{i}")).unwrap();
            lib.add(&game(&format!("{short} 7. Nb1 Nb8")), "mine", &format!("c.pgn#{i}")).unwrap();
        }
        (d, lib)
    }

    /// The Libraries page counts Duplicates and Near-duplicates with the same work whatever the
    /// Library holds: no row of `game_sources` or `near_duplicates` is stepped through (#756).
    #[test]
    fn duplicates_are_counted_without_reading_them() {
        let steps = |n: usize| {
            let (_d, lib) = duplicated(&format!("dup-count-{n}"), n);
            let got = (lib.merged_count(None).unwrap(), lib.merged_count(Some("chess")).unwrap(), lib.near_duplicate_count(None).unwrap(), lib.near_duplicate_count(Some("chess")).unwrap(), lib.merged_count(Some("go")).unwrap(), lib.near_duplicate_count(Some("go")).unwrap());
            assert_eq!(got, (n as u64, n as u64, n as u64, n as u64, 0, 0));
            [DUPLICATES, NEAR_DUPLICATES].map(|q| lib.conn().prepare_cached(q).unwrap().get_status(rusqlite::StatementStatus::VmStep))
        };
        let (small, big) = (steps(2), steps(14));
        assert!(small.iter().all(|&s| s > 0), "the counts did not run the kept statements");
        assert_eq!(small, big, "the work grew with the Library");
    }

    /// The kept counts follow every way a Duplicate or a Near-duplicate comes and goes: as
    /// counted from the rows themselves (#756).
    #[test]
    fn duplicate_counts_follow_deletes() {
        let (_d, lib) = duplicated("dup-follow", 6);
        let c = lib.conn();
        let kept = || (lib.merged_count(Some("chess")).unwrap(), lib.near_duplicate_count(Some("chess")).unwrap(), lib.merged_count(None).unwrap(), lib.near_duplicate_count(None).unwrap());
        let counted = || -> (u64, u64) {
            let m: i64 = c.query_row("SELECT count(*) FROM (SELECT 1 FROM game_sources GROUP BY game_id HAVING count(*) > 1)", [], |r| r.get(0)).unwrap();
            let n: i64 = c.query_row("SELECT count(*) FROM near_duplicates", [], |r| r.get(0)).unwrap();
            (m as u64, n as u64)
        };
        let check = |want: (u64, u64)| {
            assert_eq!(counted(), want);
            assert_eq!(kept(), (want.0, want.1, want.0, want.1));
        };
        check((6, 6));
        // A shorter Game deleted: its Duplicate and its pair go.
        c.execute("DELETE FROM games WHERE id = (SELECT min(short_id) FROM near_duplicates)", []).unwrap();
        check((5, 5));
        // A longer Game deleted: the pair goes, the shorter Game's Duplicate stays.
        c.execute("DELETE FROM games WHERE id = (SELECT min(long_id) FROM near_duplicates)", []).unwrap();
        check((5, 4));
        // One of a Duplicate's two Sources deleted: it is a Duplicate no more.
        c.execute("DELETE FROM game_sources WHERE source = 'twic' AND game_id = (SELECT max(short_id) FROM near_duplicates)", []).unwrap();
        check((4, 4));
        c.execute("DELETE FROM near_duplicates WHERE short_id = (SELECT max(short_id) FROM near_duplicates)", []).unwrap();
        check((4, 3));
    }

    /// An imported Game's Comments and NAGs come back with it, keyed by ply, from PGN and SGF.
    #[test]
    fn imported_notes_come_back() {
        let d = Dir::new("notes");
        let file = d.0.join("opera.pgn");
        std::fs::write(&file, ANNOTATED).unwrap();
        let mut lib = Library::open(&d.0.join("n.bragd")).unwrap();
        lib.import(&file, "mine", &|| false, &mut |_| {}).unwrap();
        let s = lib.stored(1).unwrap();
        let note = |ply: usize, c: &str, nags: &[u8]| Note { ply, comment: c.into(), nags: nags.to_vec() };
        assert_eq!(s.notes, [note(0, "Gespielt in der Oper.", &[]), note(4, "Weiß hätte hier besser den Springer ziehen sollen.", &[6]), note(7, "Ein guter Zug.", &[])]);
        let sgf = NewGame::from_go(&go::parse(b"(;FF[4]GM[1]SZ[9]C[Start];B[df];W[cf]C[Gote])"));
        assert_eq!(sgf.notes, [note(0, "Start", &[]), note(2, "Gote", &[])]);
        let kif = from_parsed(Format::Csa, &bragd_gamefiles::shogi::parse("V2.2\nPI\n+\n+7776FU\n'** a comment\n-3334FU\n%TORYO\n", Format::Csa));
        assert_eq!(kif.notes, [note(1, "a comment", &[])]);
        // Commands are not Comments: a Lichess move's clock and evaluation alone leave no Note.
        let lichess = NewGame::from_chess(&pgn::parse("1. e4 { [%eval 0.17] [%clk 0:03:00] } e5 { Sharp [%clk 0:02:58] reply. }"));
        assert_eq!(lichess.notes, [note(2, "Sharp reply.", &[])]);
    }

    /// A Game's list row, read in one query, says what its three reads said.
    #[test]
    fn a_listed_game_is_its_stored_one() {
        let d = Dir::new("listed");
        let mut lib = Library::open(&d.0.join("l.bragd")).unwrap();
        lib.add(&NewGame::from_chess(&pgn::parse(&pgn(&[("White", "Byrne"), ("Black", "Fischer"), ("Event", "Rosenwald")], CENTURY, "0-1"))), "mine", "century").unwrap();
        let (l, s) = (lib.listed(1).unwrap(), lib.stored(1).unwrap());
        assert_eq!((l.white.as_str(), l.black.as_str()), ("Byrne", "Fischer"));
        assert_eq!((l.headers, l.result, l.plies), (s.headers, s.result, s.moves.len()));
        assert_eq!(l.plies, 82);
        assert!(lib.listed(2).is_err());
    }

    /// A Duplicate keeps the Notes of the Source ranked first that has any, never a mix.
    #[test]
    fn a_duplicates_notes_come_from_one_source() {
        let d = Dir::new("notes-dup");
        let mut lib = Library::open(&d.0.join("n.bragd")).unwrap();
        let mut bare = NewGame::from_chess(&pgn::parse(ANNOTATED));
        bare.notes.clear();
        let mut other = bare.clone();
        other.notes = vec![Note { ply: 1, comment: "From TWIC".into(), nags: vec![] }];
        lib.add(&bare, "mine", "a").unwrap();
        assert_eq!(lib.stored(1).unwrap().notes, []);
        lib.add(&NewGame::from_chess(&pgn::parse(ANNOTATED)), "mine", "b").unwrap();
        assert_eq!(lib.stored(1).unwrap().notes[0].comment, "Gespielt in der Oper.");
        lib.add(&other, "twic", "c").unwrap();
        assert_eq!(lib.stored(1).unwrap().notes, other.notes, "twic is ranked first");
    }

    /// A go Game played and its SGF have the same position keys, ko point included, and the
    /// same position reached by another move order is found by its key.
    #[test]
    fn go_positions_are_keyed_by_zobrist() {
        let entries = ["d4", "c4", "e3", "b3", "d2", "c2", "a9", "d3", "c3"];
        let positions: Vec<String> = (0..=entries.len()).map(|k| bragd_games::replay("go-9", None, &entries[..k]).unwrap().position).collect();
        let played = NewGame::played("go", "go-9", None, entries.map(String::from).to_vec(), &positions, vec![], "*");
        let sgf = "(;FF[4]GM[1]SZ[9];B[df];W[cf];B[eg];W[bg];B[dh];W[ch];B[aa];W[dg];B[cg])";
        let imported = NewGame::from_go(&go::parse(sgf.as_bytes()));
        assert_eq!((played.start_key, &played.keys), (imported.start_key, &imported.keys));
        // Black's c3 takes d3 and makes a ko: the key is not the same board without it.
        let last = go_picture(&positions[9]).unwrap();
        assert_ne!(imported.keys[8], rules_go::zobrist::key(9, 9, &last.1, last.2, None));
        // The same four stones in another order: another Game, the same position.
        let other = NewGame::from_go(&go::parse(b"(;FF[4]GM[1]SZ[9];B[dh];W[ch];B[df];W[cf])"));
        let first = NewGame::from_go(&go::parse(b"(;FF[4]GM[1]SZ[9];B[df];W[cf];B[dh];W[ch])"));
        assert_eq!(other.keys[3], first.keys[3]);
        assert_ne!(other.chain(), first.chain());
    }

    /// A chess Game an engine match played is the same Game as its PGN imported: one Duplicate.
    #[test]
    fn a_played_game_is_the_imported_one() {
        let sans = ["e4", "e5", "Nf3", "Nc6"];
        let mut b = pgn::board(pgn::START).unwrap();
        let mut fens = vec![pgn::fen(&b)];
        for s in sans {
            b = b.make_move(pgn::san_move(&b, s).unwrap());
            fens.push(pgn::fen(&b));
        }
        let played = NewGame::played("chess", "chess", None, sans.map(String::from).to_vec(), &fens, vec![("White".into(), "A".into())], "1/2-1/2");
        let imported = NewGame::from_chess(&pgn::parse(&pgn(&[("White", "A")], "1. e4 e5 2. Nf3 Nc6", "1/2-1/2")));
        assert_eq!(played.chain(), imported.chain());
        let d = Dir::new("played");
        let mut lib = Library::open(&d.0.join("m.bragd")).unwrap();
        lib.add(&played, "match", "1").unwrap();
        lib.add(&imported, "pgn", "x").unwrap();
        assert_eq!(lib.count().unwrap(), 1);
        // A text its Family's rules cannot read is keyed by the text itself.
        let other = NewGame::played("xiangqi", "xiangqi", None, vec!["h2e2".into()], &["a".into(), "b".into()], vec![], "*");
        assert_eq!((other.start_key, other.keys.clone()), (text_key("a"), vec![text_key("b")]));
        assert_eq!(lib.families().unwrap(), ["chess"]);
        lib.add(&other, "match", "2").unwrap();
        assert_eq!(lib.families().unwrap(), ["chess", "xiangqi"]);
    }

    /// Draughts, xiangqi and shogi: a position has one key whatever the moves that led to it,
    /// its move number, and whether a game file or Bragd's own game wrote it; another position
    /// has another.
    #[test]
    fn a_position_has_one_key_however_it_was_reached() {
        let cases: [(&str, [&str; 4], [&str; 4], &[&str], String); 3] = [
            ("draughts", ["31-26", "20-25", "33-29", "17-21"], ["33-29", "17-21", "31-26", "20-25"], &[], rules_draughts::record::Board::start(rules_draughts::record::INTERNATIONAL).fen()),
            ("xiangqi", ["h3e3", "h10g8", "h1g3", "b10c8"], ["h3e3", "b10c8", "h1g3", "h10g8"], &["h3h4", "h8h7", "h4h3", "h7h8"], bragd_gamefiles::xiangqi::parse("1. Che3 *").start),
            ("shogi", ["7g7f", "3c3d", "2g2f", "8c8d"], ["2g2f", "8c8d", "7g7f", "3c3d"], &["4i4h", "6a6b", "4h4i", "6b6a"], bragd_gamefiles::shogi::START.to_string()),
        ];
        for (family, a, b, back, reader_start) in cases {
            let texts = |moves: &[&str]| (0..=moves.len()).map(|i| bragd_games::replay(family, None, &moves[..i]).unwrap().position).collect::<Vec<_>>();
            let (ta, tb) = (texts(&a), texts(&b));
            let (ka, kb) = (position_keys(family, &ta), position_keys(family, &tb));
            assert_eq!(ka[4], kb[4], "{family}: one position by two move orders");
            assert_eq!(ka[0], position_keys(family, &[reader_start])[0], "{family}: a game file's start is Bragd's");
            if !back.is_empty() {
                assert_eq!(position_keys(family, &texts(back))[4], ka[0], "{family}: the start again, four moves on");
            }
            let mut all = ka.clone();
            all.sort();
            all.dedup();
            assert_eq!(all.len(), 5, "{family}: other positions, other keys");
            for i in 1..4 {
                assert_eq!(ka[i] == kb[i], ta[i] == tb[i], "{family}: move {i} of the two orders");
            }
        }
    }

    fn import(lib: &mut Library, path: &Path, source: &str) -> Progress {
        lib.import(path, source, &|| false, &mut |_| {}).unwrap()
    }

    /// A file fetched again with a new Game at its top keeps one Source row per old Game, at
    /// its new place, and none of them becomes a merged Game (#532).
    #[test]
    fn a_file_fetched_again_with_games_moved_keeps_one_source_row() {
        let d = Dir::new("moved");
        let club = d.0.join("club.pgn");
        let a = pgn(&[("White", "Anna")], CENTURY, "0-1");
        let b = pgn(&[("White", "Bo")], "1. e4 e5 2. Nf3 Nc6", "*");
        let c = pgn(&[("White", "Cy")], "1. d4 d5", "*");
        std::fs::write(&club, format!("{a}{b}")).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        assert_eq!(import(&mut lib, &club, "club").added, 2);
        std::fs::write(&club, format!("{c}{a}{b}")).unwrap();
        let p = import(&mut lib, &club, "club");
        assert_eq!((p.added, p.merged), (1, 2));
        for id in [1, 2] {
            let s = lib.sources(id).unwrap();
            assert_eq!(s.len(), 1, "Game {id}: {s:?}");
            assert_eq!(s[0].1, format!("{}#{}", club.display(), id + 1), "Game {id} is at its new place");
        }
        assert_eq!(lib.merged_count(None).unwrap(), 0);
        assert_eq!(lib.merged(10, None).unwrap(), Vec::<i64>::new());
    }

    /// The last games and the end of the list can come just after a look that had neither.
    #[test]
    fn games_listed_as_the_list_ends_are_read() {
        let at = |games, done| bragd_gamefiles::Progress { games, done, ..Default::default() };
        let mut looks = [at(0, false), at(2, true)].into_iter();
        assert!(listed(1, || looks.next().expect("the second look has the game")));
        assert!(!listed(2, || at(2, true)), "past the last");
        assert!(listed(0, || at(1, false)), "a list under way");
    }

    #[test]
    fn the_same_game_from_two_sources_is_kept_once() {
        let d = Dir::new("dupe");
        let twic = d.0.join("twic.pgn");
        let lichess = d.0.join("lichess.pgn");
        std::fs::write(&twic, pgn(&[("White", "Byrne, Donald"), ("Black", "Fischer, Robert James"), ("Event", "Rosenwald Memorial"), ("Date", "1956.10.17")], CENTURY, "0-1")).unwrap();
        // Lichess spells the names its own way, writes moves in long form, and has a header TWIC has not.
        let long = CENTURY.replacen("1. Nf3 Nf6", "1. Ng1f3 Ng8f6", 1);
        std::fs::write(&lichess, pgn(&[("White", "D. Byrne"), ("Black", "R. Fischer"), ("Event", "?"), ("Date", "1956.??.??"), ("WhiteElo", "2400")], &long, "0-1")).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        assert_eq!(import(&mut lib, &lichess, "lichess").added, 1);
        let p = import(&mut lib, &twic, "twic");
        assert_eq!((p.added, p.merged), (0, 1));
        assert_eq!(lib.count().unwrap(), 1);
        let sources: Vec<String> = lib.sources(1).unwrap().into_iter().map(|s| s.0).collect();
        assert_eq!(sources, ["lichess", "twic"]);
        // TWIC ranks first: its spelling wins, though it came second; Lichess fills the gap.
        let h = lib.headers(1).unwrap();
        assert_eq!(h["White"], "Byrne, Donald");
        assert_eq!(h["Date"], "1956.10.17");
        assert_eq!(h["Event"], "Rosenwald Memorial");
        assert_eq!(h["WhiteElo"], "2400");
        let (white, elo): (String, i64) = lib.conn().query_row("SELECT white, white_elo FROM games", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((white.as_str(), elo), ("Byrne, Donald", 2400));
        // Importing the same file again records nothing new.
        assert_eq!(import(&mut lib, &twic, "twic").merged, 1);
        assert_eq!(lib.sources(1).unwrap().len(), 2);
        assert_eq!(lib.merged(10, None).unwrap(), [1]);
        assert_eq!((lib.merged(0, None).unwrap().len(), lib.merged_count(None).unwrap()), (0, 1), "counted past the list's limit");
        // Counted for its Family's page only.
        assert_eq!((lib.merged(10, Some("go")).unwrap().len(), lib.merged_count(Some("go")).unwrap(), lib.merged_count(Some("chess")).unwrap()), (0, 0, 1));
        assert_eq!((lib.count_of(Some("chess")).unwrap(), lib.count_of(Some("go")).unwrap(), lib.count_of(None).unwrap()), (1, 0, 1));
        let s = lib.stored(1).unwrap();
        assert_eq!((s.family.as_str(), s.variant.as_str(), s.start.as_deref(), s.moves.len()), ("chess", "chess", None, 82));
        assert_eq!(&s.moves[..2], ["Nf3", "Nf6"]);
        // With Lichess ranked first, merging again gives Lichess's spelling.
        lib.set_priority(&["lichess", "twic"]);
        assert_eq!(lib.merge_again(&|| false, &mut |_, _| {}).unwrap(), 1);
        assert_eq!(lib.headers(1).unwrap()["White"], "D. Byrne");
    }

    #[test]
    fn source_priority_is_configurable() {
        let d = Dir::new("priority");
        let a = d.0.join("a.pgn");
        let b = d.0.join("b.pgn");
        std::fs::write(&a, pgn(&[("White", "Byrne, Donald")], CENTURY, "0-1")).unwrap();
        std::fs::write(&b, pgn(&[("White", "D. Byrne")], CENTURY, "0-1")).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        lib.set_priority(&["lichess", "twic"]);
        import(&mut lib, &a, "twic");
        import(&mut lib, &b, "lichess");
        assert_eq!(lib.headers(1).unwrap()["White"], "D. Byrne");
        // An unknown Source ranks after the named ones.
        let c = d.0.join("c.pgn");
        std::fs::write(&c, pgn(&[("White", "Byrne D")], CENTURY, "0-1")).unwrap();
        import(&mut lib, &c, "club");
        assert_eq!(lib.headers(1).unwrap()["White"], "D. Byrne");
    }

    #[test]
    fn a_game_cut_at_move_40_is_a_near_duplicate() {
        let d = Dir::new("near");
        let cut = &CENTURY[..CENTURY.find(" 41.").unwrap()];
        let full = d.0.join("full.pgn");
        let short = d.0.join("short.pgn");
        std::fs::write(&full, pgn(&[("White", "Byrne, Donald")], CENTURY, "0-1")).unwrap();
        std::fs::write(&short, pgn(&[("White", "Byrne, Donald")], cut, "*")).unwrap();
        // Either order finds it.
        for (first, second) in [(&full, &short), (&short, &full)] {
            let mut lib = Library::open(&d.0.join(format!("{}.bragd", first.file_stem().unwrap().to_string_lossy()))).unwrap();
            import(&mut lib, first, "twic");
            let p = import(&mut lib, second, "twic");
            assert_eq!((p.added, p.merged, p.near_duplicates), (1, 0, 1));
            assert_eq!(lib.count().unwrap(), 2, "never merged");
            let plies: Vec<i64> = lib.near_duplicates(usize::MAX, None).unwrap().iter().map(|&(s, _)| lib.conn().query_row("SELECT ply_count FROM games WHERE id = ?", [s], |r| r.get(0)).unwrap()).collect();
            assert_eq!(plies, [80], "the shorter one is the one cut after move 40");
            let long: i64 = lib.conn().query_row("SELECT ply_count FROM games WHERE id = ?", [lib.near_duplicates(usize::MAX, None).unwrap()[0].1], |r| r.get(0)).unwrap();
            assert_eq!(long, 82, "every move of the whole game played");
            assert_eq!((lib.near_duplicate_count(None).unwrap(), lib.near_duplicates(0, None).unwrap().len()), (1, 0));
            assert_eq!((lib.near_duplicate_count(Some("chess")).unwrap(), lib.near_duplicate_count(Some("shogi")).unwrap(), lib.near_duplicates(9, Some("shogi")).unwrap().len()), (1, 0, 0));
        }
    }

    /// Counted in candidates read, not in time: 80 Games share the position after a 10-ply
    /// opening, and an abort after 2 plies shares the start of all of them.
    #[test]
    fn a_short_game_reads_a_bounded_number_of_near_duplicate_candidates() {
        let d = Dir::new("near-bound");
        let p = d.0.join("games.pgn");
        let opening = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7";
        let mut text = String::new();
        for w in ["Re1", "d3", "d4", "c3", "Nc3", "Qe2", "h3", "a3", "b3", "g3"] {
            for b in ["b5", "d6", "O-O", "h6", "a5", "g6", "b6", "Rb8"] {
                text += &pgn(&[], &format!("{opening} 6. {w} {b}"), "*");
            }
        }
        std::fs::write(&p, text).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        assert_eq!(import(&mut lib, &p, "lichess").added, 80);
        let abort = d.0.join("abort.pgn");
        std::fs::write(&abort, pgn(&[], "1. e4 e5", "*")).unwrap();
        assert_eq!(import(&mut lib, &abort, "lichess").near_duplicates, 0, "too short to be a copy of anything");
        let cut = d.0.join("cut.pgn");
        std::fs::write(&cut, pgn(&[], opening, "*")).unwrap();
        assert_eq!(import(&mut lib, &cut, "lichess").near_duplicates, NEAR_CANDIDATES as usize);
    }

    #[test]
    fn different_games_do_not_merge() {
        let d = Dir::new("different");
        let p = d.0.join("games.pgn");
        // Same opening, then apart at the last move; and a game by transposition to the same position.
        let other_end = CENTURY.replace("41. Kc1 Rc2#", "41. Kc1 Ra1+");
        let text = [
            pgn(&[("White", "Byrne, Donald")], CENTURY, "0-1"),
            pgn(&[("White", "Byrne, Donald")], &other_end, "*"),
            pgn(&[], "1. e4 e5 2. Nf3 Nc6", "*"),
            pgn(&[], "1. Nf3 Nc6 2. e4 e5", "*"),
        ]
        .concat();
        std::fs::write(&p, text).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        let got = import(&mut lib, &p, "twic");
        assert_eq!((got.added, got.merged, got.near_duplicates), (4, 0, 0));
        // The two transposed games share their last position, not their chain.
        let finals: Vec<(i64, i64)> = lib.conn().prepare("SELECT zobrist_final, zobrist_chain_hash FROM games WHERE id IN (3, 4)").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(finals[0].0, finals[1].0);
        assert_ne!(finals[0].1, finals[1].1);
    }

    #[test]
    fn imports_go_in_batches_and_stop_when_asked() {
        let d = Dir::new("batches");
        let p = d.0.join("many.pgn");
        // 25 games, each a knight dance one longer than the last.
        let text: String = (0..25).map(|i| pgn(&[("White", &format!("p{i}"))], &format!("1. a3 a6 {}", "Nf3 Nf6 Ng1 Ng8 ".repeat(i)), "*")).collect();
        std::fs::write(&p, text).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        lib.batch = 10;
        let mut heard = vec![];
        let asked = std::cell::Cell::new(0);
        let got = lib
            .import(&p, "twic", &|| {
                asked.set(asked.get() + 1);
                asked.get() > 15
            }, &mut |p| heard.push(p.committed))
            .unwrap();
        assert!(got.cancelled);
        assert_eq!(got.committed, 10, "the second batch was rolled back");
        assert_eq!(lib.count().unwrap(), 10);
        assert_eq!(heard[0], 10);
        // Whole, with progress after each batch.
        let mut heard = vec![];
        let mut lib = Library::open(&d.0.join("all.bragd")).unwrap();
        lib.batch = 10;
        let got = lib.import(&p, "twic", &|| false, &mut |p| heard.push(p.read)).unwrap();
        assert_eq!((got.read, got.cancelled), (25, false));
        assert_eq!(heard, [10, 20, 25]);
        assert_eq!(lib.count().unwrap(), 25);
    }

    #[test]
    fn every_family_imports() {
        let d = Dir::new("families");
        let files = [
            ("g.sgf", "(;FF[4]GM[1]SZ[19]PB[Shusaku]PW[Gennan]RE[B+2];B[qd];W[dc];B[pq])(;FF[4]GM[1]SZ[19]PB[Shusaku]PW[Gennan]RE[B+2];B[qd];W[dc];B[pq])".to_string(), "go", "go-19"),
            ("n.sgf", "(;FF[4]GM[1]SZ[9]PB[A]PW[B]RE[W+R];B[ee];W[cc])".to_string(), "go", "go-9"),
            ("g.pdn", "[White \"Anna\"]\n[Black \"Bram\"]\n[Result \"2-0\"]\n\n1. 32-28 19-23 2. 28x19 14x23 2-0\n".to_string(), "draughts", "draughts"),
            ("e.pdn", "[GameType \"21\"]\n[White \"Anna\"]\n[Black \"Bram\"]\n[Result \"2-0\"]\n\n1. 11-15 23-19 2-0\n".to_string(), "draughts", "checkers"),
            ("g.csa", "N+Habu\nN-Sato\nPI\n+\n+7776FU\n-3334FU\n%TORYO\n".to_string(), "shogi", "shogi"),
            ("x.pgn", "[Game \"Chinese Chess\"]\n[Red \"Hu\"]\n[Black \"Lin\"]\n[Result \"1-0\"]\n\n1. h2e2 h9g7 2. h0g2 1-0\n".to_string(), "xiangqi", "xiangqi"),
            ("c.pgn", "[Variant \"Chess960\"]\n[White \"A\"]\n[FEN \"bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w HFhf - 0 1\"]\n[SetUp \"1\"]\n\n1. e4 e5 *\n".to_string(), "chess", "chess960"),
            ("s.pgn", "[Variant \"Standard\"]\n[White \"A\"]\n\n1. d4 d5 *\n".to_string(), "chess", "chess"),
        ];
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        for (name, text, family, variant) in files {
            let p = d.0.join(name);
            std::fs::write(&p, text).unwrap();
            let got = import(&mut lib, &p, "club");
            assert!(got.added == 1 && got.skipped == 0, "{name}: {got:?}");
            let (f, v, plies, white): (String, String, i64, String) = lib.conn().query_row("SELECT family, variant, ply_count, white FROM games ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
            assert_eq!((f.as_str(), v.as_str()), (family, variant), "{name}");
            // Bragd's Variant ids are `bragd_games`' own.
            assert_eq!(bragd_games::Variant::from_key(&v).map(|x| bragd_games::Family::from_key(&f).is_some_and(|fam| fam.variants().any(|i| i.variant == x))), Some(true), "{name}: {v}");
            assert!(plies >= 2 && !white.is_empty(), "{name}: {plies} {white}");
        }
        // The go file's two games are one Game, with one Source row for the file: its last place.
        assert_eq!(lib.sources(1).unwrap().into_iter().map(|s| s.1).collect::<Vec<_>>(), [format!("{}#2", d.0.join("g.sgf").display())]);
    }

    /// A real ChessBase database, from the fixtures: it goes in through the same table.
    #[test]
    fn a_chessbase_database_imports() {
        let d = Dir::new("cbh");
        let cbh = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bragd-gamefiles/src/chess/cbh-test/Games.cbh");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        let got = import(&mut lib, &cbh, "chessbase");
        assert!(got.added >= 1 && got.skipped == 0, "{got:?}");
        let positions: i64 = lib.conn().query_row("SELECT count(*) FROM positions", [], |r| r.get(0)).unwrap();
        assert!(positions > 0);
    }

    /// The test SCID database in `d`, its file ending in `cut` left with `len` bytes.
    fn cut_scid(d: &Path, cut: &str, len: u64) -> PathBuf {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bragd-gamefiles/src/chess/scid-test/test");
        std::fs::create_dir_all(d).unwrap();
        let v = &cut[2..];
        for ext in ["si", "sg", "sn"].map(|e| format!("{e}{v}")) {
            std::fs::copy(from.with_extension(&ext), d.join("t").with_extension(&ext)).unwrap();
        }
        std::fs::OpenOptions::new().write(true).open(d.join("t").with_extension(cut)).unwrap().set_len(len).unwrap();
        d.join("t").with_extension(format!("si{v}"))
    }

    /// SCID 4's index says how many games it should have; SCID 5's cannot, but ends in the
    /// middle of one.
    #[test]
    fn an_index_cut_short_is_not_the_whole_file() {
        let d = Dir::new("cut-index");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        let got = import(&mut lib, &cut_scid(&d.0.join("4"), "si4", 1592 / 2), "club");
        assert_eq!((got.read, got.missing, got.error.clone(), got.whole()), (13, 17, None, false));
        assert_eq!(got.added + got.merged, 13, "those read stay");
        let got = import(&mut lib, &cut_scid(&d.0.join("5"), "si5", 13 * 56 + 5), "club");
        assert_eq!((got.read, got.missing, got.whole()), (13, 0, false));
        assert!(got.error.unwrap().contains("middle of a game"));
        for whole in [cut_scid(&d.0.join("w4"), "si4", 1592), cut_scid(&d.0.join("w5"), "si5", 1680)] {
            let got = import(&mut lib, &whole, "club");
            assert!(got.read == 30 && got.whole(), "{got:?}");
        }
    }

    #[test]
    fn games_whose_moves_are_not_there_are_counted_and_left_out() {
        let d = Dir::new("cut-games");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        for (n, cut) in ["sg4", "sg5"].into_iter().enumerate() {
            let got = import(&mut lib, &cut_scid(&d.0.join(n.to_string()), cut, 5466 / 2), "club");
            assert!(got.skipped > 0 && got.skipped < 30 && !got.whole(), "{cut}: {got:?}");
            assert_eq!((got.read, got.added + got.merged + got.skipped), (30, 30), "{cut}");
        }
    }

    /// A Game with a comment longer than a line can be read is never stored cut short: it is
    /// counted as a Game that could not be read, packed or not, and the Game after it comes whole.
    #[test]
    fn a_game_too_long_to_read_whole_is_counted_not_stored_cut() {
        let d = Dir::new("too-long");
        let long = pgn(&[("Event", "a"), ("White", "Anna")], &format!("1. e4 {{{}}} e5 2. Nf3", "x".repeat(2 << 20)), "*");
        let text = format!("{long}{}", pgn(&[("Event", "b"), ("White", "Bo")], "1. d4 d5", "*"));
        for (name, bytes) in [("a.pgn", text.clone().into_bytes()), ("a.pgn.gz", crate::stream::tests::gz(&text))] {
            let mut lib = Library::open(&d.0.join(format!("{name}.bragd"))).unwrap();
            let path = d.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            let got = import(&mut lib, &path, "club");
            assert_eq!((got.read, got.added, got.skipped, got.whole()), (2, 1, 1, false), "{name}: {got:?}");
            assert_eq!(lib.count().unwrap(), 1, "{name}");
        }
    }

    /// A Game of a file read as a table (KIF, CSA, backgammon, tafl) that is longer than a Game can be
    /// read whole is counted as a Game that could not be read, never stored cut short (#767); the
    /// Games of a match after it are read (#775).
    #[test]
    fn a_table_game_too_long_to_read_whole_is_counted_not_stored_cut() {
        let d = Dir::new("table-too-long");
        let pad = |lead: &str| format!("{lead}{}\n", "x".repeat(999)).repeat(17_000);
        let csa = format!("V2.2\nPI\n+\n+7776FU\n{}-3334FU\n%TORYO\n/\nV2.2\nPI\n+\n+2627FU\n%TORYO\n", pad("'"));
        let kif = format!("手合割：平手\n手数----指手--\n{}   1 ７六歩(77)\n", pad("*"));
        let turn = "  1) 31: 8/5 6/5                    42: 8/4 6/4\n";
        let mat = format!(" 0 point match\n\n Game 1\n Anna : 0                       Bram : 0\n{turn}      Wins 1 point\n\n Game 2\n Anna : 1                       Bram : 0\n{}\n Game 3\n Cleo : 1                       Dag : 1\n  1) 42: 8/4 6/4                    31: 8/5 6/5\n      Wins 1 point\n", turn.repeat(360_000));
        let otg = format!("[attackers:Anna]\n[defenders:Bram]\n[rules:dim:7 name:Brandubh start:/3t3/3t3/3T3/ttTKTtt/3T3/3t3/3t3/]\n\n1. b4-b6 e4-e6\n[{}]\n", pad(""));
        for (name, text, want) in [("a.csa", csa, (2, 1, 1)), ("a.kif", kif, (1, 0, 1)), ("a.mat", mat, (3, 2, 1)), ("a.otg", otg, (1, 0, 1))] {
            let mut lib = Library::open(&d.0.join(format!("{name}.bragd"))).unwrap();
            let path = d.0.join(name);
            std::fs::write(&path, text).unwrap();
            let got = import(&mut lib, &path, "club");
            assert_eq!((got.read, got.added, got.skipped, got.capped), (want.0, want.1, want.2, false), "{name}: {got:?}");
            assert_eq!(lib.count().unwrap(), want.1 as u64, "{name}");
        }
    }

    /// A names file cut short: the Games come, with what the file says of why it is not whole.
    #[test]
    fn a_names_file_cut_short_is_not_the_whole_file() {
        let d = Dir::new("cut-names");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        for (cut, len) in [("sn4", 558 / 2), ("sn5", 618 / 2)] {
            let got = import(&mut lib, &cut_scid(&d.0.join(cut), cut, len), "club");
            assert_eq!((got.read, got.whole()), (30, false), "{cut}");
            assert!(got.error.as_deref().is_some_and(|e| e.contains("names file")), "{cut}: {got:?}");
        }
    }

    /// The test ChessBase database in `d`, its header's count set to `stated`, its file ending in
    /// `cut` left with `len` bytes (all of it for `None`).
    fn cut_cbh(d: &Path, stated: u32, cut: &str, len: Option<u64>) -> PathBuf {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bragd-gamefiles/src/chess/cbh-test/Games");
        std::fs::create_dir_all(d).unwrap();
        for ext in ["cbh", "cbg", "cba", "cbp", "cbt"] {
            std::fs::copy(from.with_extension(ext), d.join("t").with_extension(ext)).unwrap();
        }
        let cbh = d.join("t.cbh");
        let mut bytes = std::fs::read(&cbh).unwrap();
        bytes[6..10].copy_from_slice(&stated.to_be_bytes());
        std::fs::write(&cbh, bytes).unwrap();
        if let Some(len) = len {
            std::fs::OpenOptions::new().write(true).open(d.join("t").with_extension(cut)).unwrap().set_len(len).unwrap();
        }
        cbh
    }

    /// A ChessBase header file whose own record says more records than it holds, or whose last
    /// is cut in two; a moves file cut before a game's moves: none of them is the whole file.
    #[test]
    fn a_chessbase_database_cut_short_is_not_the_whole_file() {
        let d = Dir::new("cut-cbh");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        for (n, stated) in [0, 3].into_iter().enumerate() {
            let got = import(&mut lib, &cut_cbh(&d.0.join(format!("w{n}")), stated, "cbh", None), "club");
            assert!(got.read == 1 && got.whole(), "{stated}: {got:?}");
        }
        let got = import(&mut lib, &cut_cbh(&d.0.join("more"), 9, "cbh", None), "club");
        assert_eq!((got.read, got.missing, got.whole()), (1, 6, false));
        let got = import(&mut lib, &cut_cbh(&d.0.join("half"), 3, "cbh", Some(2 * 46 + 20)), "club");
        assert_eq!((got.read, got.missing, got.whole()), (1, 1, false));
        let got = import(&mut lib, &cut_cbh(&d.0.join("moves"), 3, "cbg", Some(0)), "club");
        assert_eq!((got.read, got.skipped, got.whole()), (1, 1, false));
    }

    #[test]
    fn a_file_past_the_limit_says_only_its_first_games_came() {
        let d = Dir::new("capped");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        lib.max_games = 5;
        let got = import(&mut lib, &cut_scid(&d.0, "si4", 1592), "club");
        assert_eq!((got.read, got.capped, got.whole()), (5, true, false));
    }

    /// A packed download that ends too soon: the games before that stay, also those of the
    /// batch under way, and the reason is kept. One that gives no game is an error.
    #[test]
    fn a_stream_cut_short_keeps_its_games_and_says_so() {
        use crate::stream::tests::{bz2, gz, zst};
        let d = Dir::new("cut-stream");
        // Games no packer can shrink to one block: half the bytes hold some of them.
        let mut seed = 7u64;
        let text: String = (0..12_000)
            .map(|i| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                pgn(&[("White", &format!("p{i} {seed:x}")), ("Black", &format!("{:x}", seed.rotate_left(17)))], "1. e4 e5", "*")
            })
            .collect();
        let pdn = text.replace("1. e4 e5", "1. 32-28 19-23");
        for (name, bytes) in [("a.pgn.gz", gz(&text)), ("a.pgn.zst", zst(&text)), ("a.pgn.bz2", bz2(&text)), ("a.pdn.gz", gz(&pdn))] {
            let p = d.0.join(name);
            std::fs::write(&p, &bytes[..bytes.len() / 2]).unwrap();
            let mut lib = Library::open(&d.0.join(format!("{name}.bragd"))).unwrap();
            lib.batch = 1_000_000;
            let got = import(&mut lib, &p, "club");
            assert!(got.read > 0 && got.read < 12_000 && got.error.is_some() && !got.cancelled, "{name}: {got:?}");
            assert_eq!(got.committed, got.read, "{name}");
            std::fs::write(&p, &bytes[..20]).unwrap();
            assert!(lib.import(&p, "club", &|| false, &mut |_| {}).is_err(), "{name}: nothing in it");
        }
    }

    /// One damaged file in a zip of SGF files is named, and the others still come in.
    #[test]
    fn a_damaged_file_in_a_zip_is_named_and_the_others_come_in() {
        let d = Dir::new("cut-zip");
        let sgf = |w: &str| format!("(;FF[4]GM[1]SZ[19]PB[Shusaku]PW[{w}];B[qd];W[dc])");
        let mut zip = crate::stream::tests::zip_of(&[("a.sgf", sgf("Anna").as_bytes()), ("b.sgf", b""), ("c.sgf", sgf("Carl").as_bytes()), ("d.pgn", pgn(&[("White", "Dora")], "1. e4 e5", "*").as_bytes())]);
        let p = d.0.join("kgs.zip");
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        std::fs::write(&p, &zip).unwrap();
        let got = import(&mut lib, &p, "kgs");
        assert!(got.read == 3 && got.whole(), "an empty SGF file holds no Game: {got:?}");
        // The first file's packed bytes spoilt.
        let at = zip.windows(5).position(|w| w == b"a.sgf").unwrap() + 5;
        zip[at..at + 8].fill(0xff);
        std::fs::write(&p, &zip).unwrap();
        let got = import(&mut lib, &p, "kgs");
        assert_eq!((got.read, got.whole()), (2, false));
        assert!(got.error.as_deref().is_some_and(|e| e.starts_with("a.sgf: ")), "{got:?}");
    }

    #[test]
    fn chess_positions_are_polyglot_keys() {
        let g = pgn::parse("1. e4 *");
        let new = NewGame::from_chess(&g);
        // The Polyglot specification's key after 1.e4.
        assert_eq!(new.keys, [0x823c_9b50_fd11_4196]);
        assert_eq!(new.start_key, 0x463b_9618_1691_fc9c);
        assert_eq!(new.start, None);
    }

    /// 400 different weak Games (both 1200), a strong one (both 2500), and two weak ones
    /// that other tests look for.
    fn lichess_month() -> String {
        let white = ["a3", "a4", "b3", "b4", "c3", "c4", "d3", "d4", "e3", "e4", "f3", "f4", "g3", "g4", "h3", "h4", "Na3", "Nc3", "Nf3", "Nh3"];
        let black = ["a6", "a5", "b6", "b5", "c6", "c5", "d6", "d5", "e6", "e5", "f6", "f5", "g6", "g5", "h6", "h5", "Na6", "Nc6", "Nf6", "Nh6"];
        let weak = [("WhiteElo", "1200"), ("BlackElo", "1200"), ("Event", "Rated Blitz game"), ("Site", "https://lichess.org/abcdefgh"), ("TimeControl", "180+0")];
        let mut s = String::new();
        for w in white {
            for b in black {
                s.push_str(&pgn(&weak, &format!("1. {w} {b} 2. Kf2"), "*"));
            }
        }
        s.push_str(&pgn(&[("White", "Strong"), ("WhiteElo", "2500"), ("BlackElo", "2500")], CENTURY, "0-1"));
        s.push_str(&pgn(&[("White", "Weak one")], "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6", "*").replace("[White ", "[WhiteElo \"1200\"]\n[BlackElo \"1200\"]\n[White "));
        s.push_str(&pgn(&[("White", "Weak two"), ("WhiteElo", "1200"), ("BlackElo", "1200")], "1. d4 d5 2. c4 e6 3. Nc3 Nf6", "*"));
        s
    }

    fn strong() -> BTreeMap<String, StripRule> {
        [("lichess".to_string(), StripRule { min_rating: Some(2000), ..Default::default() })].into()
    }

    #[test]
    fn a_strip_rule_keeps_stripped_games_out_as_they_stream_in() {
        let d = Dir::new("strip-in");
        let p = d.0.join("lichess_db_standard_rated_2024-01.pgn.bz2");
        std::fs::write(&p, crate::stream::tests::bz2(&lichess_month())).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        let got = lib.import_with(&p, "lichess", strong().get("lichess"), &|| false, &mut |_| {}).unwrap();
        assert_eq!((got.read, got.stripped, got.added), (403, 402, 1));
        assert_eq!(lib.count().unwrap(), 1);
        assert_eq!(lib.headers(1).unwrap()["White"], "Strong");
        // An empty rule strips nothing.
        let got = lib.import_with(&p, "lichess", Some(&StripRule::default()), &|| false, &mut |_| {}).unwrap();
        assert_eq!((got.stripped, got.added, got.merged), (0, 402, 1));
    }

    #[test]
    fn a_game_wanted_by_another_source_survives_pruning() {
        let d = Dir::new("prune");
        let lichess = d.0.join("lichess.pgn.zst");
        std::fs::write(&lichess, crate::stream::tests::zst(&lichess_month())).unwrap();
        // TWIC has "Weak two" too, without ratings; its zip has a go game beside.
        let twic = d.0.join("twic1600g.zip");
        let two = pgn(&[("White", "Weak two")], "1. d4 d5 2. c4 e6 3. Nc3 Nf6", "*");
        std::fs::write(&twic, crate::stream::tests::zip_of(&[("twic1600.pgn", two.as_bytes()), ("g.sgf", b"(;FF[4]GM[1]SZ[19]PB[Shusaku]PW[Gennan];B[qd];W[dc])")])).unwrap();
        let mut lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        assert_eq!(import(&mut lib, &lichess, "lichess").added, 403);
        let got = import(&mut lib, &twic, "twic");
        assert_eq!((got.read, got.merged, got.added), (2, 1, 1), "the go game came out of the zip too");
        assert_eq!(std::fs::read_dir(&d.0).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with('.')).count(), 0, "nothing left unpacked");
        let before = lib.size();
        assert_eq!(lib.prune(&strong(), true, Some("twic"), &|| false, &mut |_, _| {}).unwrap().games, 0, "only the Games TWIC brought");
        let dry = lib.prune(&strong(), true, None, &|| false, &mut |_, _| {}).unwrap();
        assert_eq!((dry.games, dry.of, dry.dry_run), (401, 404, true));
        assert!(dry.bytes > 0 && dry.bytes < before);
        assert_eq!(lib.count().unwrap(), 404, "a dry run deletes nothing");
        let mut heard = vec![];
        let done = lib.prune(&strong(), false, None, &|| false, &mut |n, of| heard.push((n, of))).unwrap();
        assert_eq!(done.games, 401);
        assert_eq!(heard.last(), Some(&(404, 404)));
        assert!(done.bytes > 0 && lib.size() < before, "{} freed", done.bytes);
        let left: Vec<String> = lib.conn().prepare("SELECT white FROM games ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(left, ["Strong", "Weak two", "Gennan"], "TWIC still wants Weak two; the go game has no rule");
        let positions: i64 = lib.conn().query_row("SELECT count(*) FROM positions WHERE game_id NOT IN (SELECT id FROM games)", [], |r| r.get(0)).unwrap();
        assert_eq!(positions, 0, "a deleted Game takes its positions with it");
        // No rules, nothing goes.
        assert_eq!(lib.prune(&BTreeMap::new(), false, None, &|| false, &mut |_, _| {}).unwrap().games, 0);
    }

    /// `n` chess Games of random legal moves, 20 to 99 plies, their first plies from few moves
    /// so that openings are shared as in a real file, by players of 50 names.
    fn random_games(n: usize) -> Vec<(String, String)> {
        random_games_of(n, |r| 20 + r % 80)
    }

    /// `n` chess Games of random legal moves as `random_games`, of `plies(random)` plies each
    /// (fewer should one end in mate).
    fn random_games_of(n: usize, plies: impl Fn(u64) -> u64) -> Vec<(String, String)> {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        (0..n)
            .map(|g| {
                let mut b = rules_chess::Position::starting();
                let mut moves = vec![];
                for ply in 0..plies(next()) {
                    let legal = rules_chess::movegen::legal_moves(&b);
                    let legal = legal.as_slice();
                    if legal.is_empty() {
                        break;
                    }
                    let mv = legal[(next() % if ply < 6 { 2.min(legal.len() as u64) } else { legal.len() as u64 }) as usize];
                    moves.push(format!("{}{}", if ply % 2 == 0 { format!("{}. ", ply / 2 + 1) } else { String::new() }, pgn::san(&b, mv)));
                    b = b.make_move(mv);
                }
                let text = pgn(&[("White", &format!("Player {}", next() % 50)), ("Black", &format!("Player {}", next() % 50)), ("Round", &g.to_string())], &moves.join(" "), "*");
                (text, moves.join(" "))
            })
            .collect()
    }

    /// Pages written to the write-ahead log by importing `file` into a new Library that sets its
    /// indexes aside after `bulk_after` Games, and the Library, with what the import found.
    fn import_counting_pages(d: &Dir, name: &str, file: &Path, bulk_after: usize, aside: &mut bool) -> (i64, Library, Progress) {
        let mut lib = Library::open(&d.0.join(name)).unwrap();
        (lib.batch, lib.bulk_after) = (50, bulk_after);
        // Nothing is copied back to the file until the end: the log holds every page written.
        lib.conn.execute_batch("PRAGMA wal_autocheckpoint = 0;").unwrap();
        let conn = Connection::open(lib.path()).unwrap();
        let p = lib
            .import(file, "mine", &|| false, &mut |_| {
                let left: i64 = conn.query_row(&format!("SELECT count(*) FROM sqlite_master WHERE name IN ('{}')", LATER_NAMES.join("', '")), [], |r| r.get(0)).unwrap();
                *aside |= left == 0;
            })
            .unwrap();
        let pages: i64 = lib.conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| r.get(1)).unwrap();
        (pages, lib, p)
    }

    /// The first `plies` plies of a Game's moves (as `random_games` gives them) as a PGN game.
    fn cut(moves: &str, plies: usize, white: &str) -> String {
        let short: Vec<&str> = moves.split(' ').filter(|w| !w.ends_with('.')).take(plies).collect();
        let short: String = short.chunks(2).enumerate().map(|(i, m)| format!("{}. {} ", i + 1, m.join(" "))).collect();
        pgn(&[("White", white)], short.trim(), "*")
    }

    /// The work SQLite did (VM steps) for the Near-duplicate searches of a big import of 200
    /// Games of `plies` plies each into a new Library.
    fn near_search_steps(d: &Dir, plies: u64) -> i64 {
        let file = d.0.join(format!("{plies}.pgn"));
        std::fs::write(&file, random_games_of(200, |_| plies).into_iter().map(|g| g.0).collect::<String>()).unwrap();
        let mut lib = Library::open(&d.0.join(format!("{plies}.bragd"))).unwrap();
        // One Game before the import goes big, so nearly all of it is done the big way.
        (lib.batch, lib.bulk_after) = (1, 0);
        lib.conn.set_prepared_statement_cache_capacity(64);
        assert_eq!(import(&mut lib, &file, "mine").added, 200);
        [SHORTER, LONGER].iter().map(|sql| i64::from(lib.conn.prepare_cached(sql).unwrap().get_status(rusqlite::StatementStatus::VmStep))).sum()
    }

    /// A big import looks for Near-duplicates with one search a Game, however long its Games:
    /// not one search a ply.
    #[test]
    fn a_big_import_searches_once_a_game_for_near_duplicates() {
        let d = Dir::new("near-steps");
        let (short, long) = (near_search_steps(&d, 20), near_search_steps(&d, 100));
        assert!(long < short * 2, "{long} steps for Games of 100 plies, {short} for 20");
    }

    /// An import into a Library bigger than it keeps its indexes, but still writes its Games'
    /// positions in one sorted pass at its end, and finds the Near-duplicates both ways.
    #[test]
    fn an_import_into_a_bigger_library_writes_its_positions_at_its_end() {
        let d = Dir::new("into-big");
        let games = random_games(400);
        // The Library: 300 Games, the first 12 plies of Game 350, and all of Game 360.
        let mut text: String = games[..300].iter().map(|g| g.0.clone()).collect();
        text.push_str(&cut(&games[350].1, 12, "Old short"));
        text.push_str(&games[360].0);
        let file = d.0.join("old.pgn");
        std::fs::write(&file, text).unwrap();
        let path = d.0.join("lib.bragd");
        let mut lib = Library::open(&path).unwrap();
        lib.bulk_after = usize::MAX;
        import(&mut lib, &file, "mine");
        // The import: 99 Games (Game 360 again among them), and the first 12 plies of Game 360.
        let mut text: String = games[300..399].iter().map(|g| g.0.clone()).collect();
        text.push_str(&cut(&games[360].1, 12, "New short"));
        let file = d.0.join("new.pgn");
        std::fs::write(&file, text).unwrap();
        (lib.batch, lib.bulk_after) = (10, 20);
        lib.conn.set_prepared_statement_cache_capacity(64);
        lib.conn.prepare_cached(LONGER).unwrap().reset_status(rusqlite::StatementStatus::Run);
        let conn = Connection::open(&path).unwrap();
        let (mut aside, mut waiting) = (false, false);
        let p = lib
            .import(&file, "mine", &|| false, &mut |_| {
                let left: i64 = conn.query_row(&format!("SELECT count(*) FROM sqlite_master WHERE name IN ('{}')", LATER_NAMES.join("', '")), [], |r| r.get(0)).unwrap();
                aside |= left == 0;
                let (rows, plies): (i64, i64) = conn.query_row("SELECT (SELECT count(*) FROM positions), (SELECT sum(ply_count) FROM games)", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
                waiting |= rows < plies;
            })
            .unwrap();
        assert!(!aside, "the Library is bigger than the import: its indexes stay");
        assert!(waiting, "the new Games' positions wait for the end");
        assert_eq!((p.added, p.merged, p.near_duplicates), (99, 1, 2));
        let searches = lib.conn.prepare_cached(LONGER).unwrap().get_status(rusqlite::StatementStatus::Run);
        assert!(searches as usize <= p.added, "{searches} searches for the longer Games: one a new Game, none for the Library's own");
        let (rows, plies): (i64, i64) = lib.conn.query_row("SELECT (SELECT count(*) FROM positions), (SELECT sum(ply_count) FROM games)", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(rows, plies, "every ply of every Game, once");
        assert!(!lock_path(&path).exists(), "the lock is gone with the import");
    }

    /// A big import into a bigger Library looks for the shorter Games its new Games extend at its
    /// end, in one search for the whole import: not one search of `games_chain` a ply per Game as
    /// each comes.
    #[test]
    fn a_big_import_into_a_bigger_library_looks_for_shorter_games_at_its_end() {
        let d = Dir::new("shorter-at-end");
        let games = random_games(400);
        // The Library: 300 Games, and the first 12 plies of Game 350.
        let mut text: String = games[..300].iter().map(|g| g.0.clone()).collect();
        text.push_str(&cut(&games[350].1, 12, "Old short"));
        let file = d.0.join("old.pgn");
        std::fs::write(&file, text).unwrap();
        let path = d.0.join("lib.bragd");
        let mut lib = Library::open(&path).unwrap();
        lib.bulk_after = usize::MAX;
        import(&mut lib, &file, "mine");
        // The import: Games 300 to 389, the first 15 plies of Game 380 (a new Game earlier in
        // the import extends it), and Games 390 to 399.
        let mut text: String = games[300..390].iter().map(|g| g.0.clone()).collect();
        text.push_str(&cut(&games[380].1, 15, "New short"));
        text.extend(games[390..400].iter().map(|g| g.0.clone()));
        let file = d.0.join("new.pgn");
        std::fs::write(&file, text).unwrap();
        (lib.batch, lib.bulk_after) = (10, 20);
        lib.conn.set_prepared_statement_cache_capacity(64);
        lib.conn.prepare_cached(SHORTER).unwrap().reset_status(rusqlite::StatementStatus::Run);
        let p = import(&mut lib, &file, "mine");
        assert_eq!(p.added, 101);
        let searches = lib.conn.prepare_cached(SHORTER).unwrap().get_status(rusqlite::StatementStatus::Run);
        assert!(searches <= 20, "{searches} searches for shorter Games as the Games came: only before the import went big");
        let want: HashSet<(String, String)> = [("Old short".to_string(), plain(&games[350].1)), ("New short".to_string(), plain(&games[380].1))].into();
        assert_eq!(pairs(&lib), want);
        assert_eq!(p.near_duplicates, 2);
        assert_eq!(lib.near_duplicate_count(Some("chess")).unwrap(), 2, "the pairs found at the end are counted");
        let passes = lib.conn.prepare_cached(WAITING).unwrap().get_status(rusqlite::StatementStatus::Run);
        assert_eq!(passes, 1, "one search at the end for the whole import");
        let waiting: i64 = lib.conn.query_row("SELECT count(*) FROM chains_waiting", [], |r| r.get(0)).unwrap();
        assert_eq!(waiting, 0, "nothing is left waiting");
    }

    /// The end of a big import reads its sorted chain hashes as they come out of the sort, with no
    /// copy of them on disk, and `games_chain` in their order.
    #[test]
    fn the_shorter_games_are_looked_for_without_a_copy_of_the_sorted_chains() {
        let d = Dir::new("waiting-plan");
        let lib = Library::open(&d.0.join("lib.bragd")).unwrap();
        let plan: Vec<String> = lib.conn.prepare(&format!("EXPLAIN QUERY PLAN {WAITING}")).unwrap().query_map([], |r| r.get(3)).unwrap().map(|r| r.unwrap()).collect();
        assert!(plan.iter().any(|l| l.starts_with("CO-ROUTINE")), "{plan:?}");
        assert!(plan.iter().any(|l| l == "USE TEMP B-TREE FOR ORDER BY"), "sorted first: {plan:?}");
        assert!(!plan.iter().any(|l| l.starts_with("MATERIALIZE")), "{plan:?}");
        assert!(plan.iter().any(|l| l.starts_with("SEARCH g USING INDEX games_chain")), "{plan:?}");
    }

    /// The Near-duplicate pairs of a Library as (the shorter Game's White, the longer Game's moves).
    fn pairs(lib: &Library) -> HashSet<(String, String)> {
        let mut st = lib.conn.prepare("SELECT s.white, l.moves FROM near_duplicates n JOIN games s ON s.id = n.short_id JOIN games l ON l.id = n.long_id").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect()
    }

    /// Moves as `random_games` gives them, without their numbers, as a Library keeps them.
    fn plain(moves: &str) -> String {
        moves.split(' ').filter(|w| !w.ends_with('.')).collect::<Vec<_>>().join(" ")
    }

    /// A big import cut off, between two Games or inside its end, leaves its work for the next
    /// open, which writes its positions, makes its indexes and finds its Near-duplicates: in an
    /// import smaller than the Library, and one bigger.
    #[test]
    fn a_big_import_cut_off_finds_its_near_duplicates_on_the_next_open() {
        let d = Dir::new("cut-off");
        let games = random_games(400);
        // What the lock file holds when the Library is opened again: as the import left it, or a
        // record that cannot be read.
        let cases = [(300, false, None), (300, true, None), (0, false, None), (0, true, None), (0, true, Some(&b""[..])), (0, false, Some(&b""[..])), (300, true, Some(&b"x 1"[..])), (0, true, Some(&b"999999 1"[..])), (0, true, Some(&b"1 2"[..])), (0, true, Some(&b"\xff\xfe"[..]))];
        for (i, (library, inside, record)) in cases.into_iter().enumerate() {
            // The Library: some Games, the first 12 plies of Game 350, and all of Game 360.
            let mut text: String = games[..library].iter().map(|g| g.0.clone()).collect();
            text.push_str(&cut(&games[350].1, 12, "Old short"));
            text.push_str(&games[360].0);
            let file = d.0.join("old.pgn");
            std::fs::write(&file, text).unwrap();
            let path = d.0.join(format!("{i}.bragd"));
            let mut lib = Library::open(&path).unwrap();
            lib.bulk_after = usize::MAX;
            import(&mut lib, &file, "mine");
            // The import: Games 300 to 349, the first 12 plies of Game 360, Games 350 to 398.
            let mut text: String = games[300..350].iter().map(|g| g.0.clone()).collect();
            text.push_str(&cut(&games[360].1, 12, "New short"));
            text.extend(games[350..399].iter().map(|g| g.0.clone()));
            let file = d.0.join("new.pgn");
            std::fs::write(&file, text).unwrap();
            (lib.batch, lib.bulk_after) = (10, 20);
            if inside {
                CUT_IN_FINISH.set(true);
                assert!(lib.import(&file, "mine", &|| false, &mut |_| {}).is_err());
                CUT_IN_FINISH.set(false);
            } else {
                let cut_off = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    lib.import(&file, "mine", &|| false, &mut |p| assert!(p.added < 70, "cut off")).unwrap();
                }));
                assert!(cut_off.is_err());
            }
            drop(lib);
            assert!(lock_path(&path).exists(), "{library} {inside}: the import left its work");
            if let Some(record) = record {
                std::fs::write(lock_path(&path), record).unwrap();
            }
            let lib = Library::open(&path).unwrap();
            let want: HashSet<(String, String)> = [("Old short".to_string(), plain(&games[350].1)), ("New short".to_string(), plain(&games[360].1))].into();
            assert_eq!(pairs(&lib), want, "{library} {inside}");
            let (rows, plies): (i64, i64) = lib.conn.query_row("SELECT (SELECT count(*) FROM positions), (SELECT sum(ply_count) FROM games)", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
            assert_eq!(rows, plies, "{library} {inside}: every ply of every Game, once");
            let left: i64 = lib.conn.query_row(&format!("SELECT count(*) FROM sqlite_master WHERE name IN ('{}')", LATER_NAMES.join("', '")), [], |r| r.get(0)).unwrap();
            assert_eq!(left as usize, LATER_NAMES.len(), "{library} {inside}: every index is back");
            assert!(!lock_path(&path).exists(), "{library} {inside}: the work is done");
            let waiting: i64 = lib.conn.query_row("SELECT count(*) FROM chains_waiting", [], |r| r.get(0)).unwrap();
            assert_eq!(waiting, 0, "{library} {inside}: nothing is left waiting");
        }
        // A record that cannot be read after a cut inside the end: a Game of the Library already
        // linked to 60 others, which would fill a search's candidates, gets its 100 new ones too.
        let (short, long) = extensions(160);
        let path = d.0.join("extended.bragd");
        let file = d.0.join("old.pgn");
        std::fs::write(&file, random_games(10).into_iter().map(|g| g.0).collect::<String>() + &short + &long[..60].concat()).unwrap();
        let mut lib = Library::open(&path).unwrap();
        lib.bulk_after = usize::MAX;
        import(&mut lib, &file, "mine");
        let file = d.0.join("new.pgn");
        std::fs::write(&file, long[60..].concat()).unwrap();
        (lib.batch, lib.bulk_after) = (10, 20);
        CUT_IN_FINISH.set(true);
        assert!(lib.import(&file, "mine", &|| false, &mut |_| {}).is_err());
        CUT_IN_FINISH.set(false);
        drop(lib);
        std::fs::write(lock_path(&path), b"").unwrap();
        let lib = Library::open(&path).unwrap();
        assert_eq!(pairs(&lib).iter().filter(|(white, _)| white == "Short").count(), 160);
    }

    /// A Game of 12 plies, and `n` Games that each play those 12 plies and 30 random ones.
    fn extensions(n: usize) -> (String, Vec<String>) {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let numbered = |sans: &[String]| sans.chunks(2).enumerate().map(|(i, m)| format!("{}. {}", i + 1, m.join(" "))).collect::<Vec<_>>().join(" ");
        let mut b = rules_chess::Position::starting();
        let mut sans = vec![];
        for _ in 0..12 {
            let mv = rules_chess::movegen::legal_moves(&b).as_slice()[0];
            sans.push(pgn::san(&b, mv));
            b = b.make_move(mv);
        }
        let long = (0..n)
            .map(|_| {
                let (mut b, mut sans) = (b, sans.clone());
                for _ in 0..30 {
                    let legal = rules_chess::movegen::legal_moves(&b);
                    let legal = legal.as_slice();
                    if legal.is_empty() {
                        break;
                    }
                    let mv = legal[(next() % legal.len() as u64) as usize];
                    sans.push(pgn::san(&b, mv));
                    b = b.make_move(mv);
                }
                pgn(&[("White", "Long")], &numbered(&sans), "*")
            })
            .collect();
        (pgn(&[("White", "Short")], &numbered(&sans), "*"), long)
    }

    /// A Game of the Library that more new Games extend than a search reads candidates
    /// (`NEAR_CANDIDATES`) is linked to every one of them: by an import as big as the Library, and
    /// by one smaller.
    #[test]
    fn a_big_import_links_an_old_game_to_every_new_game_extending_it() {
        let d = Dir::new("extended");
        let (short, long) = extensions(100);
        for library in [10, 200] {
            let path = d.0.join(format!("{library}.bragd"));
            let file = d.0.join("old.pgn");
            std::fs::write(&file, random_games(library).into_iter().map(|g| g.0).collect::<String>() + &short).unwrap();
            let mut lib = Library::open(&path).unwrap();
            lib.bulk_after = usize::MAX;
            import(&mut lib, &file, "mine");
            let file = d.0.join("new.pgn");
            std::fs::write(&file, long.concat()).unwrap();
            (lib.batch, lib.bulk_after) = (10, 20);
            let p = import(&mut lib, &file, "mine");
            assert_eq!((p.added, p.near_duplicates), (100, 100), "{library}");
            assert_eq!(pairs(&lib).len(), 100, "{library}");
        }
    }

    /// A big import sets its indexes aside and makes them again once, at its end: it writes far
    /// fewer pages a Game than one keeping every index up as each Game comes, and finds the same
    /// Duplicates, Near-duplicates (one whose longer Game came first, too) and positions.
    #[test]
    fn a_big_import_writes_its_indexes_once() {
        let d = Dir::new("bulk");
        let games = random_games(1200);
        let mut text: String = games.iter().map(|g| g.0.clone()).collect();
        // A Duplicate, and the first 12 plies of Game 3 as a Near-duplicate after it.
        text.push_str(&games[7].0);
        let short: Vec<&str> = games[3].1.split(' ').filter(|w| !w.ends_with('.')).take(12).collect();
        let short: String = short.chunks(2).enumerate().map(|(i, m)| format!("{}. {} ", i + 1, m.join(" "))).collect();
        text.push_str(&pgn(&[("White", "Cut short")], short.trim(), "*"));
        let file = d.0.join("big.pgn");
        std::fs::write(&file, text).unwrap();
        let (mut kept_aside, mut bulk_aside) = (false, false);
        let (kept_pages, kept, k) = import_counting_pages(&d, "kept.bragd", &file, usize::MAX, &mut kept_aside);
        let (bulk_pages, bulk, b) = import_counting_pages(&d, "bulk.bragd", &file, 100, &mut bulk_aside);
        assert!(!kept_aside && bulk_aside, "only the big import set its indexes aside");
        assert!(bulk_pages * 3 < kept_pages, "{bulk_pages} pages written with the indexes aside, {kept_pages} without");
        assert_eq!((b.read, b.added, b.merged, b.near_duplicates), (k.read, k.added, k.merged, k.near_duplicates));
        assert_eq!((b.added, b.merged), (1201, 1));
        let cut = bulk.find(&crate::slice::Query { players: vec!["Cut short".into()], ..Default::default() }).unwrap()[0];
        assert_eq!(bulk.near_duplicates(10, None).unwrap(), [(cut, 4)]);
        assert_eq!(kept.near_duplicates(10, None).unwrap(), [(cut, 4)]);
        let left: i64 = bulk.conn.query_row(&format!("SELECT count(*) FROM sqlite_master WHERE name IN ('{}')", LATER_NAMES.join("', '")), [], |r| r.get(0)).unwrap();
        assert_eq!(left as usize, LATER_NAMES.len(), "every index is back");
        let key = bulk.keys(500, 30).unwrap()[29];
        let at = crate::slice::Query { position: Some(key), ..Default::default() };
        assert_eq!(bulk.find(&at).unwrap(), kept.find(&at).unwrap());
        assert!(!lock_path(bulk.path()).exists(), "the lock is gone with the import");
    }

    /// A ply's position takes a Library about 28 bytes: 8 in its Game's `games.keys`, the rest in
    /// the `positions` tree, kept up Game by Game or filled in order by a big import. It took about
    /// 37, a row in Game order and its index by key, before the keys moved into the Game (#671).
    #[test]
    fn a_ply_takes_few_bytes_for_its_position() {
        let d = Dir::new("bytes");
        let file = d.0.join("g.pgn");
        std::fs::write(&file, random_games(400).into_iter().map(|g| g.0).collect::<String>()).unwrap();
        for (name, bulk_after) in [("kept.bragd", usize::MAX), ("bulk.bragd", 100)] {
            let (_, lib, _) = import_counting_pages(&d, name, &file, bulk_after, &mut false);
            let (tree, keys, plies): (i64, i64, i64) = lib
                .conn
                .query_row("SELECT (SELECT sum(pgsize) FROM dbstat WHERE name LIKE 'positions%'), (SELECT sum(length(keys)) FROM games), (SELECT sum(ply_count) FROM games)", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .unwrap();
            let per_ply = (tree + keys) as f64 / plies as f64;
            assert!(per_ply < 32.0, "{name}: {per_ply:.1} B a ply");
        }
    }

    /// Indexes an import set aside and did not make again (it was cut off), and the positions of
    /// the Games it added, come back when the Library is opened, unless an import still holds them.
    #[test]
    fn indexes_set_aside_come_back_on_open() {
        let d = Dir::new("aside");
        let path = d.0.join("lib.bragd");
        let mut lib = Library::open(&path).unwrap();
        for (i, (text, _)) in random_games(3).iter().enumerate() {
            lib.add(&NewGame::from_chess(&pgn::parse(text)), "mine", &format!("r#{i}")).unwrap();
        }
        let key = lib.keys(2, 20).unwrap()[19];
        let at = crate::slice::Query { position: Some(key), ..Default::default() };
        assert_eq!(lib.find(&at).unwrap(), [2]);
        // As a big import cut off after Game 1 leaves them, with Game 3 added meanwhile by
        // another window.
        lib.conn.execute_batch("DROP INDEX games_eco; DELETE FROM positions WHERE game_id = 2;").unwrap();
        drop(lib);
        let missing = |lib: &Library| -> i64 { lib.conn.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'games_eco'", [], |r| r.get::<_, i64>(0)).unwrap() };
        let lock = std::fs::File::create(lock_path(&path)).unwrap();
        lock.lock().unwrap();
        let held = Library::open(&path).unwrap();
        assert_eq!((missing(&held), held.find(&at).unwrap()), (0, vec![]), "an import still has them aside");
        drop((held, lock));
        let lib = Library::open(&path).unwrap();
        assert_eq!((missing(&lib), lib.find(&at).unwrap()), (1, vec![2]));
        let rows: i64 = lib.conn.query_row("SELECT count(*) FROM positions", [], |r| r.get(0)).unwrap();
        let plies: i64 = lib.conn.query_row("SELECT sum(ply_count) FROM games", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, plies, "every ply of every Game, once");
        // As a big import into a bigger Library cut off leaves them: its indexes kept, its lock file there.
        lib.conn.execute_batch("DELETE FROM positions WHERE game_id = 2;").unwrap();
        drop(lib);
        std::fs::File::create(lock_path(&path)).unwrap();
        let lib = Library::open(&path).unwrap();
        assert_eq!(lib.find(&at).unwrap(), [2]);
        assert!(!lock_path(&path).exists());
    }
}
