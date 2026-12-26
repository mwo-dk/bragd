//! The games table: one row (`Rec`) a game of a games file, made from the games pass (`scan`)
//! by an `Indexer`, so that a file of millions of games can be listed, filtered and sorted
//! (`query`) without reading its games again. A game's moves are read when it is opened.
//!
//! A row is `ROW` bytes on the disk (`Rec::put`, `Rec::get`, read back with `get` and `each`
//! from any `Read + Seek`). Names (players, events, openings, sites, results as written) are
//! kept apart, each once, by an id from 0 in the order they were first met; `u32::MAX` is no
//! name. The pass (`Pass`) stops at `Limits`; the rows and names can be kept in two files
//! (`Kept`). Where those files are, and how names are sorted and searched (`Names`), are the
//! caller's.

use std::collections::HashMap;
use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::Format;
use super::scan::{BLACK, BLACK_ELO, DATE, EVENT, Head, RESULT, SITE, WHITE, WHITE_ELO};

/// A row's bytes on the disk.
pub const ROW: usize = 52;
/// Rows read at a time when the table is gone through (`each`).
const CHUNK: usize = 1 << 16;
/// What a name costs in memory while a file is read: its entry in the lookup of the names met,
/// by their hash (`Indexer`; the names themselves go to the caller).
pub const NAME_COST: usize = 32;

/// One game in the table.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rec {
    /// Where the game is: its byte offset in the (unpacked) file; a SCID game's number; a
    /// ChessBase game's record.
    pub offset: u64,
    pub len: u32,
    pub white: u32,
    pub black: u32,
    pub event: u32,
    /// The opening's name; `u32::MAX` for none, as every name.
    pub opening: u32,
    /// yyyymmdd, unknown parts 0.
    pub date: u32,
    /// The result as written (draughts writes `2-0`); `u32::MAX` for chess.
    pub result_name: u32,
    pub white_elo: u16,
    pub black_elo: u16,
    /// 'A'..'E' as 1..5 times 100 plus the number, 0 for none.
    pub eco: u16,
    pub plies: u16,
    /// 1 White won, 2 Black won, 3 a draw, 0 anything else.
    pub result: u8,
    pub site: u32,
}

impl Rec {
    /// The row's `ROW` bytes, little-endian: offset (8), len, white, black, event, opening, date,
    /// result_name (4 each), white_elo, black_elo, eco, plies (2 each), result (1), 3 zero bytes,
    /// site (4).
    pub fn put(&self, b: &mut [u8; ROW]) {
        b[..8].copy_from_slice(&self.offset.to_le_bytes());
        for (i, v) in [self.len, self.white, self.black, self.event, self.opening, self.date, self.result_name].into_iter().enumerate() {
            b[8 + 4 * i..12 + 4 * i].copy_from_slice(&v.to_le_bytes());
        }
        for (i, v) in [self.white_elo, self.black_elo, self.eco, self.plies].into_iter().enumerate() {
            b[36 + 2 * i..38 + 2 * i].copy_from_slice(&v.to_le_bytes());
        }
        b[44] = self.result;
        b[45..48].fill(0);
        b[48..52].copy_from_slice(&self.site.to_le_bytes());
    }

    /// The row `put` wrote.
    pub fn get(b: &[u8; ROW]) -> Rec {
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        Rec {
            offset: u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
            len: u32_at(8),
            white: u32_at(12),
            black: u32_at(16),
            event: u32_at(20),
            opening: u32_at(24),
            date: u32_at(28),
            result_name: u32_at(32),
            white_elo: u16_at(36),
            black_elo: u16_at(38),
            eco: u16_at(40),
            plies: u16_at(42),
            result: b[44],
            site: u32_at(48),
        }
    }
}

/// Row `i` of the `count` rows `r` holds; none past them.
pub fn get(r: &mut (impl Read + Seek), i: u32, count: u32) -> io::Result<Option<Rec>> {
    if i >= count {
        return Ok(None);
    }
    let mut b = [0u8; ROW];
    r.seek(SeekFrom::Start(i as u64 * ROW as u64))?;
    r.read_exact(&mut b)?;
    Ok(Some(Rec::get(&b)))
}

/// The first `count` rows `r` holds, in order, read a chunk at a time.
pub fn each(r: &mut (impl Read + Seek), count: u32, mut each: impl FnMut(u32, &Rec)) -> io::Result<()> {
    r.seek(SeekFrom::Start(0))?;
    let mut buf = vec![0u8; CHUNK * ROW];
    let mut i = 0u32;
    while i < count {
        let n = (count - i).min(CHUNK as u32) as usize;
        r.read_exact(&mut buf[..n * ROW])?;
        for c in buf[..n * ROW].as_chunks::<ROW>().0 {
            each(i, &Rec::get(c));
            i += 1;
        }
    }
    Ok(())
}

pub fn result_code(r: &str) -> u8 {
    match r {
        "1-0" | "2-0" => 1,
        "0-1" | "0-2" => 2,
        "1/2-1/2" | "½-½" | "1-1" => 3,
        _ => 0,
    }
}

pub fn result_text(r: u8) -> &'static str {
    ["*", "1-0", "0-1", "½-½"][r as usize & 3]
}

pub fn date_code(d: &str) -> u32 {
    let mut parts = d.split(['.', '-', '/']).map(|p| p.trim().parse::<u32>().unwrap_or(0));
    let y = parts.next().unwrap_or(0).min(9999);
    let m = parts.next().unwrap_or(0).min(12);
    let day = parts.next().unwrap_or(0).min(31);
    y * 10000 + m * 100 + day
}

pub fn date_text(d: u32) -> String {
    let (y, m, day) = (d / 10000, d / 100 % 100, d % 100);
    match (y, m, day) {
        (0, _, _) => String::new(),
        (y, 0, _) => format!("{y}"),
        (y, m, 0) => format!("{y}.{m:02}"),
        (y, m, d) => format!("{y}.{m:02}.{d:02}"),
    }
}

pub fn eco_code(e: &str) -> u16 {
    let b = e.trim().as_bytes();
    if b.len() == 3 && (b'A'..=b'E').contains(&b[0].to_ascii_uppercase()) && b[1].is_ascii_digit() && b[2].is_ascii_digit() {
        (b[0].to_ascii_uppercase() - b'A' + 1) as u16 * 100 + ((b[1] - b'0') * 10 + b[2] - b'0') as u16
    } else {
        0
    }
}

/// The ECO code `eco_code` made; none for a code no row of it holds (bytes read from anywhere).
pub fn eco_text(e: u16) -> String {
    match e / 100 {
        n @ 1..=5 => format!("{}{:02}", (b'A' + n as u8 - 1) as char, e % 100),
        _ => String::new(),
    }
}

/// Makes the rows of the games the games pass (`scan`) hands over, and interns their names:
/// each new name is kept for the caller (`take_fresh`) with its id, the ones met before only by
/// a 64-bit hash, seeded for this pass (two names alike in it, one in billions, would show as
/// one). Limits are checked by the pass (`Pass`).
pub struct Indexer {
    chess: bool,
    seed: RandomState,
    ids: HashMap<u64, u32>,
    fresh: Vec<(u32, Box<str>)>,
}

impl Indexer {
    pub fn new(format: Format) -> Indexer {
        Indexer { chess: format == Format::Pgn, seed: RandomState::new(), ids: HashMap::new(), fresh: vec![] }
    }

    /// Names met so far.
    pub fn names(&self) -> u32 {
        self.ids.len() as u32
    }

    /// The names met since the last call, with their ids, in order.
    pub fn take_fresh(&mut self) -> Vec<(u32, Box<str>)> {
        std::mem::take(&mut self.fresh)
    }

    fn intern(&mut self, s: &str) -> u32 {
        let s = s.trim();
        if s.is_empty() || s == "?" {
            return u32::MAX;
        }
        let next = self.ids.len() as u32;
        let fresh = &mut self.fresh;
        *self.ids.entry(self.seed.hash_one(s)).or_insert_with(|| {
            fresh.push((next, s.into()));
            next
        })
    }

    /// The row of game `h`.
    pub fn rec(&mut self, h: &Head) -> Rec {
        let (eco, opening) = h.opening();
        Rec {
            offset: h.offset,
            // Kept past `MAX_GAME`, so a reader can tell a game it can only read cut short.
            len: h.len.min(u32::MAX as u64) as u32,
            white: self.intern(h.tag(WHITE)),
            black: self.intern(h.tag(BLACK)),
            event: self.intern(h.tag(EVENT)),
            site: self.intern(h.tag(SITE)),
            opening: self.intern(&opening),
            date: date_code(h.tag(DATE)),
            white_elo: h.tag(WHITE_ELO).parse().unwrap_or(0),
            black_elo: h.tag(BLACK_ELO).parse().unwrap_or(0),
            eco: eco_code(&eco),
            plies: h.plies.min(u16::MAX as u32) as u16,
            result: result_code(h.tag(RESULT)),
            result_name: if self.chess { u32::MAX } else { self.intern(h.tag(RESULT)) },
        }
    }
}

/// What listing one file may cost (`Pass`): a file of endless games, of a new long name in each
/// game, or a small packed file that unpacks to terabytes, stops at the limit with the games
/// listed so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Games in the table.
    pub games: u32,
    /// Bytes of memory the table may hold: each name (players, events, openings) counts twice
    /// its bytes (the list and the lookup) and 64 more, and each row held in memory (no
    /// `Pass::keep_rows`) its size.
    pub memory: usize,
    /// Half-moves of the games listed, in all (a backgammon match's actions, which a reader may
    /// keep for all its games).
    pub plies: usize,
    /// How many times its packed size a packed file may unpack to; the caller's to heed.
    pub ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { games: u32::MAX, memory: 256 << 20, plies: usize::MAX, ratio: 50 }
    }
}

/// The games pass: the rows of the games the scan hands over (`Indexer`) and their new names,
/// checked against `Limits` as they come. A game past a limit is not taken, and the pass is
/// capped. The caller takes `recs` and `names` as it goes, to keep them (`Kept`) or hold them.
pub struct Pass {
    indexer: Indexer,
    limits: Limits,
    /// Whether the rows go to the caller's files, so cost no memory.
    rows_kept: bool,
    games: u32,
    plies: usize,
    cost: usize,
    capped: bool,
    /// The rows taken since the caller last emptied it.
    pub recs: Vec<Rec>,
    /// The names met since the caller last emptied it, in the order of their ids.
    pub names: Vec<Box<str>>,
}

impl Pass {
    pub fn new(format: Format, limits: Limits) -> Pass {
        Pass { indexer: Indexer::new(format), limits, rows_kept: false, games: 0, plies: 0, cost: 0, capped: false, recs: vec![], names: vec![] }
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    /// The rows from here on go to the caller's files: they cost no memory.
    pub fn keep_rows(&mut self) {
        self.rows_kept = true;
    }

    /// The memory the table holds so far, as `Limits::memory` counts it.
    pub fn cost(&self) -> usize {
        self.cost
    }

    /// Whether the pass stopped at a limit.
    pub fn capped(&self) -> bool {
        self.capped
    }

    /// The caller stopped the pass at a limit of its own.
    pub fn cap(&mut self) {
        self.capped = true;
    }

    /// Takes game `h` into the table, its offset counted from `base`, unless a limit is reached:
    /// false then, and the pass capped.
    pub fn add(&mut self, h: &Head, base: u64) -> bool {
        let l = self.limits;
        if self.games >= l.games || self.cost >= l.memory || self.plies.saturating_add(h.plies as usize) > l.plies {
            self.capped = true;
            return false;
        }
        let mut r = self.indexer.rec(h);
        r.offset += base;
        self.recs.push(r);
        self.games += 1;
        self.plies += h.plies as usize;
        if !self.rows_kept {
            self.cost += std::mem::size_of::<Rec>();
        }
        for (_, n) in self.indexer.take_fresh() {
            self.cost += 2 * n.len() + 64;
            self.names.push(n);
        }
        true
    }
}

/// The start of a kept table's names file (`Kept`); the byte after it is `VERSION`.
const MAGIC: &[u8; 7] = b"BRGAMES";
/// The kept table's version: one more when its rows or names change.
pub const VERSION: u8 = 2;

/// A games table kept in two files: `rows`, each game's `ROW` bytes (`Rec::put`) in the file's
/// order; and `names`, `MAGIC`, the `VERSION` byte, then each name as a little-endian `u32`
/// length and its UTF-8 bytes, then `u32::MAX` and the number of rows (`u32`). The end is
/// written last (`finish`), so names with no end hold no whole table.
pub struct Kept {
    rows: File,
    names: File,
    count: u32,
}

/// What a kept table's files hold (`stored`).
#[derive(Debug, PartialEq)]
pub enum Stored {
    /// A whole table of this version: its number of rows and its names.
    Whole { count: u32, names: Vec<Box<str>> },
    /// A table of a newer version: left as it is.
    Newer,
    /// No whole table: an older version, one cut short, or anything else.
    Unfinished,
}

/// What `names` and `rows` (`None`: no rows file) hold.
pub fn stored(rows: Option<&File>, mut names: &File) -> io::Result<Stored> {
    let mut b = vec![];
    names.seek(SeekFrom::Start(0))?;
    names.read_to_end(&mut b)?;
    let Some((&version, mut rest)) = b.strip_prefix(MAGIC.as_slice()).and_then(|r| r.split_first()) else { return Ok(Stored::Unfinished) };
    if version > VERSION {
        return Ok(Stored::Newer);
    }
    if version < VERSION {
        return Ok(Stored::Unfinished);
    }
    let mut out = vec![];
    while let Some((len, r)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len);
        if len == u32::MAX {
            let (Ok(count), Some(rows)) = (<[u8; 4]>::try_from(r), rows) else { return Ok(Stored::Unfinished) };
            let count = u32::from_le_bytes(count);
            let fits = rows.metadata()?.len() == u64::from(count) * ROW as u64;
            return Ok(if fits { Stored::Whole { count, names: out } } else { Stored::Unfinished });
        }
        let Some((s, r)) = r.split_at_checked(len as usize) else { return Ok(Stored::Unfinished) };
        let Ok(s) = std::str::from_utf8(s) else { return Ok(Stored::Unfinished) };
        out.push(s.into());
        rest = r;
    }
    Ok(Stored::Unfinished)
}

impl Kept {
    /// A table to write in `rows` and `names`, which are emptied first.
    pub fn start(rows: File, mut names: File) -> io::Result<Kept> {
        rows.set_len(0)?;
        names.set_len(0)?;
        names.seek(SeekFrom::Start(0))?;
        names.write_all(MAGIC)?;
        names.write_all(&[VERSION])?;
        Ok(Kept { rows, names, count: 0 })
    }

    /// The whole table of `count` rows `stored` found in `rows` and `names`, to read.
    pub fn whole(rows: File, names: File, count: u32) -> Kept {
        Kept { rows, names, count }
    }

    /// The rows file, to read rows from (`get`, `each`).
    pub fn rows(&self) -> &File {
        &self.rows
    }

    /// Rows written.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Writes `recs` after the rows so far, and `names` after the names so far.
    pub fn push(&mut self, recs: &[Rec], names: &[Box<str>]) -> io::Result<()> {
        let mut b = Vec::with_capacity(recs.len() * ROW);
        for r in recs {
            let mut row = [0; ROW];
            r.put(&mut row);
            b.extend_from_slice(&row);
        }
        (&self.rows).seek(SeekFrom::Start(u64::from(self.count) * ROW as u64))?;
        (&self.rows).write_all(&b)?;
        self.count += recs.len() as u32;
        b.clear();
        for n in names {
            b.extend_from_slice(&(n.len() as u32).to_le_bytes());
            b.extend_from_slice(n.as_bytes());
        }
        (&self.names).seek(SeekFrom::End(0))?;
        (&self.names).write_all(&b)
    }

    /// The pass read the whole file: the end of the names, and both files synced. Only a whole
    /// file's table is finished; one cut at a limit is made again next time.
    pub fn finish(&mut self) -> io::Result<()> {
        let mut end = u32::MAX.to_le_bytes().to_vec();
        end.extend_from_slice(&self.count.to_le_bytes());
        (&self.names).seek(SeekFrom::End(0))?;
        (&self.names).write_all(&end)?;
        self.rows.sync_all()?;
        self.names.sync_all()
    }
}

/// What the table shows: which games, in what order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    /// In White's or Black's name.
    pub player: String,
    /// In the opening's name, or the start of its ECO code.
    pub opening: String,
    /// `1-0`, `0-1`, `1/2-1/2`, or empty for any.
    pub result: String,
    pub from: Option<u16>,
    pub to: Option<u16>,
    /// Both players rated at least this.
    pub elo: Option<u16>,
    /// Only the games that reach this position (a FEN), by the position index (`positions`);
    /// empty for any.
    pub position: String,
    pub sort: Sort,
    pub desc: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Number,
    White,
    Black,
    WhiteElo,
    BlackElo,
    Result,
    Date,
    Event,
    Eco,
    Opening,
    Moves,
}

impl Sort {
    pub const ALL: [Sort; 11] = [
        Sort::Number,
        Sort::White,
        Sort::WhiteElo,
        Sort::Black,
        Sort::BlackElo,
        Sort::Result,
        Sort::Date,
        Sort::Event,
        Sort::Eco,
        Sort::Opening,
        Sort::Moves,
    ];
}

/// A game as the table shows it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Row {
    /// Its place in the file, from 1.
    pub n: u32,
    pub white: String,
    pub black: String,
    pub white_elo: Option<u16>,
    pub black_elo: Option<u16>,
    pub result: String,
    pub date: String,
    pub event: String,
    pub eco: String,
    pub opening: String,
    /// Full moves; tricks for bridge; every move for shogi.
    pub moves: u32,
}

/// Row `r`, game `i` of a file of `format`, as the table shows it, its names by `name`.
pub fn row(i: u32, r: &Rec, format: Format, name: &dyn Fn(u32) -> String) -> Row {
    Row {
        n: i + 1,
        white: name(r.white),
        black: name(r.black),
        white_elo: (r.white_elo > 0).then_some(r.white_elo),
        black_elo: (r.black_elo > 0).then_some(r.black_elo),
        result: if format == Format::Pgn || r.result_name == u32::MAX { result_text(r.result).into() } else { name(r.result_name) },
        date: date_text(r.date),
        event: name(r.event),
        eco: eco_text(r.eco),
        opening: name(r.opening),
        // Shogi counts every move; chess, draughts and xiangqi a move of each side as one.
        // Bridge counts the tricks played; backgammon its actions (turns and cube actions); tafl
        // each side's move as one.
        moves: if matches!(format, Format::Kif | Format::Csa | Format::Pbn | Format::Senet | Format::Ur | Format::Backgammon | Format::Tafl) { r.plies as u32 } else { (r.plies as u32).div_ceil(2) },
    }
}

/// The table's names, as the caller keeps them.
pub trait Names {
    /// By id, whether the name holds `needle` (in lower case).
    fn matching(&self, needle: &str) -> Vec<bool>;
    /// By id, the name's place among all names in their sort order; `u32::MAX` for none.
    fn ranks(&self) -> Arc<Vec<u32>>;
}

/// The games of the `count` rows that `q` lets through, in its order: their indices (from 0).
/// `rows` goes through the rows once, in order; `within` is the games that reach `q.position`
/// (by the position index), in the file's order: `None` when the query names no position. What
/// stays in memory is 4 bytes a game let through (8 while they are sorted) and a byte a name.
pub fn query(q: &Query, count: u32, rows: &mut dyn FnMut(&mut dyn FnMut(u32, &Rec)) -> io::Result<()>, names: &dyn Names, within: Option<&[u32]>) -> io::Result<Vec<u32>> {
    let all = Query { sort: q.sort, desc: q.desc, ..Query::default() };
    let position = q.position.trim();
    let within = within.filter(|_| !position.is_empty());
    if within.is_none() && *q == all && q.sort == Sort::Number {
        // Every game in the file's order: nothing to read.
        let ids = 0..count;
        return Ok(if q.desc { ids.rev().collect() } else { ids.collect() });
    }
    // A position asked about without the games that reach it: none.
    if !position.is_empty() && within.is_none_or(|w| w.is_empty()) {
        return Ok(vec![]);
    }
    if let Some(w) = within
        && q.sort == Sort::Number
        && *q == (Query { position: q.position.clone(), ..all.clone() })
    {
        // Those games in the file's order: nothing else to read.
        let ids = w.iter().copied().filter(|&i| i < count);
        return Ok(if q.desc { ids.rev().collect() } else { ids.collect() });
    }
    let player = q.player.trim().to_lowercase();
    let opening = q.opening.trim().to_lowercase();
    // The names that match, looked at once each rather than per game.
    let players = if player.is_empty() { vec![] } else { names.matching(&player) };
    let openings = if opening.is_empty() { vec![] } else { names.matching(&opening) };
    let result = result_code(q.result.trim());
    let hit = |ids: &Vec<bool>, i: u32| ids.get(i as usize).copied().unwrap_or(false);
    let pass = |i: u32, r: &Rec| {
        i < count
            && within.is_none_or(|w| w.binary_search(&i).is_ok())
            && (player.is_empty() || hit(&players, r.white) || hit(&players, r.black))
            && (opening.is_empty() || hit(&openings, r.opening) || eco_text(r.eco).to_lowercase().starts_with(&opening))
            && (q.result.trim().is_empty() || r.result == result)
            && q.from.is_none_or(|y| r.date / 10000 >= y as u32)
            && q.to.is_none_or(|y| r.date / 10000 <= y as u32 && r.date > 0)
            && q.elo.is_none_or(|e| r.white_elo.min(r.black_elo) >= e)
    };
    let rank = matches!(q.sort, Sort::White | Sort::Black | Sort::Event | Sort::Opening).then(|| names.ranks());
    // Every key fits in 32 bits: a name's rank (none last), an Elo, a date as yyyymmdd.
    let key = |r: &Rec| -> u32 {
        let name = |id: u32| rank.as_ref().and_then(|k| k.get(id as usize).copied()).unwrap_or(u32::MAX);
        match q.sort {
            Sort::Number => 0,
            Sort::White => name(r.white),
            Sort::Black => name(r.black),
            Sort::Event => name(r.event),
            Sort::Opening => name(r.opening),
            Sort::WhiteElo => r.white_elo as u32,
            Sort::BlackElo => r.black_elo as u32,
            Sort::Result => r.result as u32,
            Sort::Date => r.date,
            Sort::Eco => r.eco as u32,
            Sort::Moves => r.plies as u32,
        }
    };
    let mut ids: Vec<u32> = if q.sort == Sort::Number {
        let mut ids = vec![];
        rows(&mut |i, r| {
            if pass(i, r) {
                ids.push(i);
            }
        })?;
        ids
    } else {
        // The key above the game's number: sorted, equal keys stay in the file's order.
        let mut keyed: Vec<u64> = vec![];
        rows(&mut |i, r| {
            if pass(i, r) {
                keyed.push((key(r) as u64) << 32 | i as u64);
            }
        })?;
        keyed.sort_unstable();
        keyed.into_iter().map(|k| k as u32).collect()
    };
    if q.desc {
        ids.reverse();
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn a_row_back_as_it_went() {
        let r = Rec { offset: 1 << 40, len: 7, white: 1, black: 2, event: 3, opening: u32::MAX, date: 20240102, result_name: 9, white_elo: 2800, black_elo: 1, eco: 342, plies: 99, result: 3, site: 5 };
        let mut b = [0xAAu8; ROW];
        r.put(&mut b);
        assert_eq!(&b[45..48], [0, 0, 0]);
        assert_eq!(Rec::get(&b), r);
        // Rows on any source: by number, and all in order.
        let mut file = vec![];
        for i in 0..3u64 {
            Rec { offset: i, ..r }.put(&mut b);
            file.extend_from_slice(&b);
        }
        let mut c = Cursor::new(file);
        assert_eq!(get(&mut c, 2, 3).unwrap().map(|r| r.offset), Some(2));
        assert_eq!(get(&mut c, 3, 3).unwrap(), None);
        let mut seen = vec![];
        each(&mut c, 3, |i, r| seen.push((i, r.offset))).unwrap();
        assert_eq!(seen, [(0, 0), (1, 1), (2, 2)]);
        // A source shorter than it says: an error, not a panic.
        assert!(each(&mut c, 4, |_, _| {}).is_err());
    }

    #[test]
    fn codes_back_as_shown() {
        assert_eq!((result_code("2-0"), result_code("½-½"), result_code("x")), (1, 3, 0));
        assert_eq!((date_text(date_code("1858.11.02")), date_text(date_code("1999.??.??")), date_text(date_code("??"))), ("1858.11.02".into(), "1999".into(), String::new()));
        assert_eq!((eco_text(eco_code("c33")), eco_code("F00"), eco_text(0)), ("C33".into(), 0, String::new()));
        // A row's bytes from anywhere: no code past E99 is shown, and none panics.
        assert_eq!((eco_text(19100), eco_text(44700), eco_text(u16::MAX), eco_text(99)), (String::new(), String::new(), String::new(), String::new()));
    }

    /// A kept table is whole only once finished; one of an older version or cut short is
    /// not, and one of a newer version says so.
    #[test]
    fn a_kept_table_is_whole_once_finished() {
        let path = |k: &str| std::env::temp_dir().join(format!("bragd-gamefiles-kept-{}.{k}", std::process::id()));
        let open = |k: &str| File::options().read(true).write(true).create(true).truncate(false).open(path(k)).unwrap();
        let r = Rec { offset: 7, len: 3, white: 0, black: 1, ..Default::default() };
        let mut k = Kept::start(open("rows"), open("names")).unwrap();
        k.push(&[r, r], &["a".into()]).unwrap();
        k.push(&[r], &["b".into()]).unwrap();
        assert_eq!(stored(Some(&open("rows")), &open("names")).unwrap(), Stored::Unfinished, "no end yet");
        k.finish().unwrap();
        assert_eq!(get(&mut k.rows(), 2, k.count()).unwrap(), Some(r));
        assert_eq!(stored(Some(&open("rows")), &open("names")).unwrap(), Stored::Whole { count: 3, names: vec!["a".into(), "b".into()] });
        assert_eq!(stored(None, &open("names")).unwrap(), Stored::Unfinished, "no rows");
        let b = std::fs::read(path("names")).unwrap();
        for (version, want) in [(VERSION + 1, Stored::Newer), (VERSION - 1, Stored::Unfinished)] {
            let mut v = b.clone();
            v[7] = version;
            std::fs::write(path("names"), &v).unwrap();
            assert_eq!(stored(Some(&open("rows")), &open("names")).unwrap(), want);
        }
        std::fs::write(path("names"), &b[..b.len() - 1]).unwrap();
        assert_eq!(stored(Some(&open("rows")), &open("names")).unwrap(), Stored::Unfinished, "cut short");
        // Started again: emptied.
        let k = Kept::start(open("rows"), open("names")).unwrap();
        assert_eq!((k.count(), std::fs::metadata(path("rows")).unwrap().len()), (0, 0));
        for f in ["rows", "names"] {
            std::fs::remove_file(path(f)).unwrap();
        }
    }

    /// The pass stops at each limit, and rows kept in files cost no memory.
    #[test]
    fn the_pass_stops_at_its_limits() {
        let head = |name: &str, plies: u32| {
            let mut h = Head { offset: 0, len: 1, tags: Default::default(), plies, sans: vec![], text: vec![], format: Format::Pgn };
            h.tags[WHITE] = name.into();
            h
        };
        let run = |limits: Limits, kept: bool| {
            let mut p = Pass::new(Format::Pgn, limits);
            if kept {
                p.keep_rows();
            }
            let n = (0..1000).take_while(|i| p.add(&head(&format!("p{i}"), 10), 0)).count();
            (n, p.capped())
        };
        assert_eq!(run(Limits::default(), false), (1000, false));
        assert_eq!(run(Limits { games: 5, ..Limits::default() }, false), (5, true));
        assert_eq!(run(Limits { plies: 95, ..Limits::default() }, false), (9, true));
        // A row held and a name of 2 bytes: 10 of them fill the memory; kept rows leave room.
        let memory = 10 * (std::mem::size_of::<Rec>() + 2 * 2 + 64);
        assert_eq!(run(Limits { memory, ..Limits::default() }, false), (10, true));
        let (kept, capped) = run(Limits { memory, ..Limits::default() }, true);
        assert!(capped && kept > 10, "{kept}");
    }

    struct Mem(Vec<Box<str>>);
    impl Names for Mem {
        fn matching(&self, needle: &str) -> Vec<bool> {
            self.0.iter().map(|n| n.to_lowercase().contains(needle)).collect()
        }
        fn ranks(&self) -> Arc<Vec<u32>> {
            let mut order: Vec<u32> = (0..self.0.len() as u32).collect();
            order.sort_by_key(|&i| self.0[i as usize].to_lowercase());
            let mut rank = vec![0; order.len()];
            for (r, &i) in order.iter().enumerate() {
                rank[i as usize] = r as u32;
            }
            Arc::new(rank)
        }
    }

    /// Rows and names made from a file, filtered and sorted as the table shows them.
    #[test]
    fn a_table_queried() {
        let text = "[White \"Tal\"]\n[Black \"Botvinnik\"]\n[Result \"1-0\"]\n[Date \"1960.03.15\"]\n[WhiteElo \"2700\"]\n[BlackElo \"2650\"]\n\n1. e4 e6 1-0\n\n[White \"Anand\"]\n[Black \"Tal\"]\n[Result \"0-1\"]\n[Date \"1990\"]\n\n1. d4 d5 2. c4 0-1\n\n[White \"Botvinnik\"]\n[Black \"?\"]\n[Result \"*\"]\n\n1. c4 *\n";
        let mut ix = Indexer::new(Format::Pgn);
        let mut recs = vec![];
        super::super::scan::scan(text.as_bytes(), &AtomicBool::new(false), Format::Pgn, true, false, |h| {
            recs.push(ix.rec(h));
            true
        })
        .unwrap();
        let mut names: Vec<Box<str>> = vec![];
        for (id, n) in ix.take_fresh() {
            assert_eq!(id as usize, names.len(), "ids in the order met");
            names.push(n);
        }
        assert_eq!(ix.names() as usize, names.len());
        assert!(ix.take_fresh().is_empty());
        assert_eq!(recs[2].black, u32::MAX, "`?` is no name");
        let names = Mem(names);
        let mut rows = |f: &mut dyn FnMut(u32, &Rec)| -> io::Result<()> {
            for (i, r) in recs.iter().enumerate() {
                f(i as u32, r);
            }
            Ok(())
        };
        let q = |q: Query, within: Option<&[u32]>, rows: &mut dyn FnMut(&mut dyn FnMut(u32, &Rec)) -> io::Result<()>| query(&q, 3, rows, &names, within).unwrap();
        assert_eq!(q(Query::default(), None, &mut rows), [0, 1, 2]);
        assert_eq!(q(Query { desc: true, ..Query::default() }, None, &mut rows), [2, 1, 0]);
        assert_eq!(q(Query { player: " TAL ".into(), ..Query::default() }, None, &mut rows), [0, 1]);
        assert_eq!(q(Query { result: "0-1".into(), ..Query::default() }, None, &mut rows), [1]);
        assert_eq!(q(Query { from: Some(1980), ..Query::default() }, None, &mut rows), [1]);
        assert_eq!(q(Query { elo: Some(2600), ..Query::default() }, None, &mut rows), [0]);
        // By White's name; none sorts last, equal names in the file's order.
        assert_eq!(q(Query { sort: Sort::White, ..Query::default() }, None, &mut rows), [1, 2, 0]);
        assert_eq!(q(Query { sort: Sort::Black, ..Query::default() }, None, &mut rows), [0, 1, 2]);
        assert_eq!(q(Query { sort: Sort::Date, desc: true, ..Query::default() }, None, &mut rows), [1, 0, 2]);
        // A position: the games that reach it, or none without them.
        let pos = Query { position: "8/8/8/8/8/8/8/K6k w - - 0 1".into(), ..Query::default() };
        assert_eq!(q(pos.clone(), Some(&[0, 2]), &mut rows), [0, 2]);
        assert_eq!(q(pos.clone(), None, &mut rows), Vec::<u32>::new());
        assert_eq!(q(Query { player: "botv".into(), ..pos }, Some(&[0, 2]), &mut rows), [0, 2]);
        let row0 = row(0, &recs[0], Format::Pgn, &|id| names.0.get(id as usize).map_or(String::new(), |n| n.to_string()));
        assert_eq!((row0.white.as_str(), row0.result.as_str(), row0.date.as_str(), row0.moves, row0.white_elo), ("Tal", "1-0", "1960.03.15", 1, Some(2700)));
    }
}
