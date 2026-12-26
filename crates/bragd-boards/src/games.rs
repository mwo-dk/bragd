//! A file's games: listed by one pass the host drives, shown by range, filtered and sorted, each
//! opened by number; the opening tree and position search from a position index. The rows can be
//! kept in the host's files instead of memory (`Games::keep`), and the games read from a source
//! that only streams (`Games::stream`).

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bragd_gamefiles::Files;
use bragd_gamefiles::chess::positions::{self, Index, TreeMove};
use bragd_gamefiles::chess::scan::{self, MAX_GAME};
use bragd_gamefiles::chess::table::{self, Indexer, Query, ROW, Rec, Row};
use bragd_gamefiles::chess::{Format, cbh, scid};

use crate::{Count, Game, Work};

/// The games of one file, or of one SCID or ChessBase database.
pub struct Games<S> {
    from: From<S>,
    format: Format,
    list: List,
    kept: Option<Kept>,
    /// Where the pass goes on in the source.
    next: u64,
    /// A stream's packed size ([`Games::packed`]), and the bytes read from it so far.
    packed: Option<u64>,
    streamed: u64,
    done: bool,
    /// The games the query lets through, in its order; `None`: every game in the file's order.
    order: Option<Vec<u32>>,
    index: Option<(Index, u32)>,
    work: Work,
}

enum From<S> {
    /// Text games in a range of the host's source.
    Text(S, Range<u64>),
    Scid(scid::Base),
    ChessBase(Box<Files>),
    /// Text games the host streams in (`Games::more_from`): the bytes read past the last game
    /// listed, where the pass goes on.
    Stream(Vec<u8>),
}

/// What one file may cost the host (`Games::limit`): a file of endless games, of a new long
/// name in each game, or a small packed file that unpacks to terabytes, stops at the limit with
/// the games listed so far. The defaults are bragd-library's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Games in the table.
    pub games: u32,
    /// Bytes of memory the table may hold: each name (players, events, openings) counts twice
    /// its bytes (the list and the lookup) and 64 more, and each row held in memory (no
    /// [`Games::keep`]) its size. A call to [`Games::more_from`] reads no more than what is
    /// left of it.
    pub memory: usize,
    /// How many times its packed size a streamed file may unpack to ([`Games::packed`]).
    pub ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { games: u32::MAX, memory: 256 << 20, ratio: 50 }
    }
}

/// The pass's rows and names, and what they cost against the limits.
struct List {
    /// The rows listed; with `kept`, only those of the call to `more` under way.
    recs: Vec<Rec>,
    names: Vec<Box<str>>,
    indexer: Indexer,
    limits: Limits,
    /// Whether the rows go to the kept files, so cost no memory.
    kept: bool,
    /// Games listed, and the memory they cost.
    games: u32,
    cost: usize,
    capped: bool,
}

impl List {
    /// Takes the game `h` into the table, its offset counted from `base`, unless a limit is
    /// reached: false then, and the list capped.
    fn add(&mut self, h: &scan::Head, base: u64) -> bool {
        if self.games >= self.limits.games || self.cost >= self.limits.memory {
            self.capped = true;
            return false;
        }
        let mut r = self.indexer.rec(h);
        r.offset += base;
        self.recs.push(r);
        self.games += 1;
        if !self.kept {
            self.cost += std::mem::size_of::<Rec>();
        }
        for (_, n) in self.indexer.take_fresh() {
            self.cost += 2 * n.len() + 64;
            self.names.push(n);
        }
        true
    }
}

/// The rows and names kept in the host's files (`Games::keep`).
struct Kept {
    rows: File,
    names: File,
    /// Rows in `rows`.
    count: u32,
    /// Names written to `names`.
    names_written: usize,
}

/// The start of a names file `Games::keep` writes; its last byte is the version. Then each name
/// as a little-endian `u32` length and its UTF-8 bytes; once the pass is done, `u32::MAX` and the
/// number of rows.
const NAMES: &[u8; 8] = b"BBGAMES\x01";

/// A stream read through with its bytes kept, so the pass can go on after the last game listed.
struct Tape<'a, R> {
    r: R,
    seen: &'a mut Vec<u8>,
}

impl<R: Read> Read for Tape<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.r.read(b)?;
        self.seen.extend_from_slice(&b[..n]);
        Ok(n)
    }
}

fn text_format(format: Format) -> io::Result<()> {
    if !matches!(format, Format::Pgn | Format::Pdn | Format::Xiangqi | Format::Kif | Format::Csa) {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "no board games of this format"));
    }
    Ok(())
}

/// The names in `names`, and the number of rows, when the two files hold a whole table of this
/// version.
fn whole(rows: &File, mut names: &File) -> io::Result<Option<(u32, Vec<Box<str>>)>> {
    let mut b = vec![];
    names.seek(SeekFrom::Start(0))?;
    names.read_to_end(&mut b)?;
    let Some(mut rest) = b.strip_prefix(NAMES) else { return Ok(None) };
    let mut out = vec![];
    while let Some((len, r)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len);
        if len == u32::MAX {
            let count = match r.try_into() {
                Ok(c) => u32::from_le_bytes(c),
                Err(_) => return Ok(None),
            };
            return Ok((rows.metadata()?.len() == count as u64 * ROW as u64).then_some((count, out)));
        }
        let Some((s, r)) = r.split_at_checked(len as usize) else { return Ok(None) };
        let Ok(s) = std::str::from_utf8(s) else { return Ok(None) };
        out.push(s.into());
        rest = r;
    }
    Ok(None)
}

impl Games<io::Empty> {
    /// The games of a source that only streams, such as an unpacker: a file of `format`, as
    /// [`Games::open`]. The host hands the source in to [`Games::more_from`] and
    /// [`Games::game_from`]; [`Games::more`] and [`Games::game`] give an error.
    pub fn stream(format: Format) -> io::Result<Games<io::Empty>> {
        text_format(format)?;
        Ok(Games::with(From::Stream(vec![]), format, 0))
    }
}

impl<S: Read + Seek> Games<S> {
    /// The games in `range` of `source` (a whole file is `0..len`), a file of `format`: PGN,
    /// PDN, xiangqi PGN, KIF or CSA. Nothing is read until [`Games::more`].
    pub fn open(source: S, range: Range<u64>, format: Format) -> io::Result<Games<S>> {
        text_format(format)?;
        let next = range.start;
        Ok(Games::with(From::Text(source, range), format, next))
    }

    /// A SCID database (`v5`: SCID 5's `.si5`, else SCID 4's `.si4`), its files opened by
    /// `files` by their endings. Its games are listed from its index at the first
    /// [`Games::more`], and each read by seeking to it.
    pub fn scid(files: Box<Files>, v5: bool) -> io::Result<Games<S>> {
        Ok(Games::with(From::Scid(scid::Base::open(files, v5)?), Format::Pgn, 0))
    }

    /// A ChessBase database (`.cbh` and the files beside it), opened by `files`, as
    /// [`Games::scid`].
    pub fn chessbase(files: Box<Files>) -> Games<S> {
        Games::with(From::ChessBase(files), Format::Pgn, 0)
    }

    fn with(from: From<S>, format: Format, next: u64) -> Games<S> {
        let list = List { recs: vec![], names: vec![], indexer: Indexer::new(format), limits: Limits::default(), kept: false, games: 0, cost: 0, capped: false };
        Games { from, format, list, kept: None, next, packed: None, streamed: 0, done: false, order: None, index: None, work: Work::default() }
    }

    /// Sets what the pass may cost ([`Limits`]; by default 256 MiB of memory for names, rows held
    /// in memory and a stream's bytes between games, no cap on games, and a ratio of 50).
    pub fn limit(&mut self, limits: Limits) {
        self.list.limits = limits;
    }

    /// Tells the packed size of the file a stream ([`Games::stream`]) unpacks: the pass then
    /// stops, capped, once it has read [`Limits::ratio`] times that. A host that unpacks a file
    /// says so here, or bounds the unpacked bytes itself.
    pub fn packed(&mut self, len: u64) {
        self.packed = Some(len);
    }

    /// Whether the pass stopped at a limit ([`Games::limit`]): the table then holds only the
    /// games listed before it, and a kept table is not finished, so it is made again next time.
    pub fn capped(&self) -> bool {
        self.list.capped
    }

    /// Lists up to `games` more games; true once every game is listed. A host calls it on its
    /// own thread or between ticks, and shows the count as "at least" until then. A SCID or
    /// ChessBase database is listed whole in one call.
    pub fn more(&mut self, games: u32) -> io::Result<bool> {
        if self.done || games == 0 {
            return Ok(self.done);
        }
        let stop = AtomicBool::new(false);
        let (list, work) = (&mut self.list, &mut self.work);
        // `base`: where the scan began in the source, which its offsets count from.
        let mut add = |h: &scan::Head, base: u64| {
            let took = list.add(h, base);
            work.games_listed += took as u64;
            took
        };
        match &mut self.from {
            From::Text(source, range) => {
                source.seek(SeekFrom::Start(self.next))?;
                let base = self.next;
                let r = BufReader::with_capacity(64 << 10, source.take(range.end.saturating_sub(base)));
                let (mut listed, mut end) = (0u32, None);
                scan::scan(r, &stop, self.format, true, false, |h| {
                    if !add(h, base) {
                        return false;
                    }
                    listed += 1;
                    end = Some(base + h.offset + h.len);
                    listed < games
                })?;
                // Fewer than asked: the pass reached the end of the range, or a limit.
                match end {
                    Some(e) if listed >= games && e < range.end && e > base && !self.list.capped => self.next = e,
                    _ => self.done = true,
                }
            }
            From::Scid(base) => {
                scan::scid_heads(base, &stop, &Default::default(), |h| add(h, 0))?;
                self.done = true;
            }
            From::Stream(_) => return Err(io::Error::new(io::ErrorKind::Unsupported, "a stream is read by Games::more_from")),
            From::ChessBase(files) => {
                let mut head = scan::Head { offset: 0, len: 0, tags: Default::default(), plies: 0, sans: vec![], text: vec![], format: Format::Pgn };
                cbh::scan(files, &|| false, &|_| (), |l| {
                    head.offset = l.record as u64;
                    head.plies = l.moves.saturating_mul(2);
                    for t in &mut head.tags {
                        t.clear();
                    }
                    for (k, v) in &l.tags {
                        if let Some(i) = scan::WANTED.iter().position(|w| w.eq_ignore_ascii_case(k)) {
                            head.tags[i].clone_from(v);
                        }
                    }
                    add(&head, 0)
                })?;
                self.done = true;
            }
        }
        // shortcut: a SCID or ChessBase database's rows are all held until here, as it is listed in one call; batch them if one is ever too big.
        self.flush()?;
        Ok(self.done)
    }

    /// Lists up to `games` more games of a stream ([`Games::stream`]), read on from `source`,
    /// which is the same stream each call, where the last call left it; true once every game
    /// is listed. The bytes of one call's games are held until it returns.
    pub fn more_from(&mut self, source: &mut impl Read, games: u32) -> io::Result<bool> {
        let From::Stream(carry) = &mut self.from else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a stream: use Games::more"));
        };
        if self.done || games == 0 {
            return Ok(self.done);
        }
        let (base, format, stop) = (self.next, self.format, AtomicBool::new(false));
        let (list, work) = (&mut self.list, &mut self.work);
        let mut seen = vec![];
        // The call holds every byte it reads until it returns, so it reads no more than the
        // memory still free, nor past the ratio's allowance. One byte past either shows that
        // the stream unpacks too far or holds too much between games.
        let ratio_left = self.packed.map_or(u64::MAX, |p| p.saturating_mul(list.limits.ratio).saturating_add(1).saturating_sub(self.streamed));
        let free = list.limits.memory.saturating_sub(list.cost).saturating_sub(carry.len()) as u64;
        let allowed = ratio_left.min(free.saturating_add(1));
        let mut source = source.take(allowed);
        let tape = Tape { r: carry.as_slice().chain(&mut source), seen: &mut seen };
        let (mut listed, mut end) = (0u32, None);
        scan::scan(BufReader::with_capacity(64 << 10, tape), &stop, format, true, false, |h| {
            if !list.add(h, base) {
                return false;
            }
            work.games_listed += 1;
            listed += 1;
            end = Some(base + h.offset + h.len);
            listed < games
        })?;
        let read = allowed - source.limit();
        self.streamed += read;
        // Past the allowance, and the games ran out before the count asked for: capped.
        if read == allowed && listed < games {
            self.list.capped = true;
        }
        match end {
            Some(e) if listed >= games && e > base && !self.list.capped => {
                *carry = seen.get((e - base) as usize..).unwrap_or_default().to_vec();
                self.next = e;
            }
            _ => self.done = true,
        }
        self.flush()?;
        Ok(self.done)
    }

    /// Keeps the rows in `rows` and the names in `names`, files the host keeps for this source,
    /// open to read and write, instead of in memory: each row is read back by seeking when it is
    /// shown. True when the files already hold the whole table from an earlier pass, which is
    /// then done without reading the source. Otherwise they are emptied, the rows listed so far
    /// are written there, and the pass writes on; the files hold a whole table once it is done.
    /// The names stay in memory too, for the query. Whether the files are this source's is the
    /// host's to know.
    pub fn keep(&mut self, rows: File, names: File) -> io::Result<bool> {
        if let Some((count, n)) = whole(&rows, &names)? {
            (self.list.names, self.done, self.order) = (n, true, None);
            self.list.recs.clear();
            self.kept = Some(Kept { rows, names_written: self.list.names.len(), names, count });
            return Ok(true);
        }
        rows.set_len(0)?;
        names.set_len(0)?;
        (&names).seek(SeekFrom::Start(0))?;
        (&names).write_all(NAMES)?;
        self.kept = Some(Kept { rows, names, count: 0, names_written: 0 });
        self.list.kept = true;
        self.flush()?;
        Ok(false)
    }

    /// Writes the rows listed and the names met to the kept files, and the end once the pass is
    /// done.
    fn flush(&mut self) -> io::Result<()> {
        let Some(k) = &mut self.kept else { return Ok(()) };
        let mut b = Vec::with_capacity(self.list.recs.len() * ROW);
        for r in &self.list.recs {
            let mut row = [0; ROW];
            r.put(&mut row);
            b.extend_from_slice(&row);
        }
        (&k.rows).seek(SeekFrom::Start(k.count as u64 * ROW as u64))?;
        (&k.rows).write_all(&b)?;
        k.count += self.list.recs.len() as u32;
        self.list.recs.clear();
        b.clear();
        for n in self.list.names.get(k.names_written..).unwrap_or_default() {
            b.extend_from_slice(&(n.len() as u32).to_le_bytes());
            b.extend_from_slice(n.as_bytes());
        }
        // Only a whole table is finished: one cut at a limit is made again next time.
        if self.done && !self.list.capped {
            b.extend_from_slice(&u32::MAX.to_le_bytes());
            b.extend_from_slice(&k.count.to_le_bytes());
        }
        (&k.names).seek(SeekFrom::End(0))?;
        (&k.names).write_all(&b)?;
        k.names_written = self.list.names.len();
        Ok(())
    }

    /// Games listed so far.
    fn listed(&self) -> u32 {
        self.kept.as_ref().map_or(0, |k| k.count) + self.list.recs.len() as u32
    }

    /// Game `g`'s row, from memory or the kept file.
    fn rec(&self, g: u32) -> io::Result<Option<Rec>> {
        match &self.kept {
            Some(k) => table::get(&mut &k.rows, g, k.count),
            None => Ok(self.list.recs.get(g as usize).copied()),
        }
    }

    /// How many games the table shows: those the query lets through, or all; at least so many
    /// until every game is listed.
    pub fn count(&self) -> Count {
        let n = self.order.as_ref().map_or(self.listed() as u64, |o| o.len() as u64);
        Count { n, exact: self.done }
    }

    /// The table's rows `from` to `from + n` (at most 1,000), in its order, into `out`, which
    /// is emptied first. Kept rows ([`Games::keep`]) are read by seeking, one read each.
    pub fn rows(&self, from: u64, n: u64, out: &mut Vec<Row>) {
        out.clear();
        let name = |id: u32| self.list.names.get(id as usize).map_or(String::new(), |n| n.to_string());
        let end = from.saturating_add(n.min(1000)).min(self.count().n);
        for i in from..end {
            let g = self.number(i).unwrap_or(u32::MAX);
            if let Ok(Some(r)) = self.rec(g) {
                out.push(table::row(g, &r, self.format, &name));
            }
        }
    }

    /// The game shown at row `i` of the table: its number in the file, from 0.
    pub fn number(&self, i: u64) -> Option<u32> {
        match &self.order {
            Some(o) => o.get(i as usize).copied(),
            None => (i < self.listed() as u64).then_some(i as u32),
        }
    }

    /// Shows only the games `q` lets through, in its order; a query on a position needs the
    /// position index ([`Games::set_index`]) and finds none without it. Made again from the
    /// games listed so far: a host sets it again when the pass is done.
    pub fn set_query(&mut self, q: &Query) -> io::Result<()> {
        let within = match (&self.index, q.position.trim()) {
            (_, "") => None,
            (Some((idx, _)), fen) => Some(positions::key_of(self.format, fen).map_or(Ok(vec![]), |k| idx.reaching(k))?),
            (None, _) => Some(vec![]),
        };
        let (recs, kept) = (&self.list.recs, &self.kept);
        let mut rows = |each: &mut dyn FnMut(u32, &Rec)| -> io::Result<()> {
            if let Some(k) = kept {
                return table::each(&mut &k.rows, k.count, |i, r| each(i, r));
            }
            for (i, r) in recs.iter().enumerate() {
                each(i as u32, r);
            }
            Ok(())
        };
        let all = *q == Query::default();
        let order = table::query(q, self.listed(), &mut rows, &Names(&self.list.names), within.as_deref())?;
        self.order = (!all).then_some(order);
        Ok(())
    }

    /// Game `n` of the file (from 0), read now and played out.
    pub fn game(&mut self, n: u32) -> io::Result<Game> {
        let r = self.rec(n)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such game"))?;
        let text = match &mut self.from {
            From::Text(source, range) => {
                let len = (r.len as u64).min(MAX_GAME as u64).min(range.end.saturating_sub(r.offset));
                source.seek(SeekFrom::Start(r.offset))?;
                let mut buf = Vec::with_capacity(len as usize);
                source.take(len).read_to_end(&mut buf)?;
                buf
            }
            From::Scid(base) => base.pgn(r.offset as u32)?.into_bytes(),
            From::ChessBase(files) => cbh::pgn(files, r.offset as u32)?.into_bytes(),
            From::Stream(_) => return Err(io::Error::new(io::ErrorKind::Unsupported, "a stream's game is read by Games::game_from")),
        };
        Ok(self.opened(&text))
    }

    /// Game `n` of a text file or stream (from 0), read from `source`, which is at byte `at` of
    /// it: 0 for a stream unpacked again from its start, or where the last call left it, or a
    /// seek point the host keeps. The source is read on to the game, never back; the game
    /// and where the source is now, to hand in again for a later game.
    pub fn game_from(&mut self, n: u32, source: &mut impl Read, at: u64) -> io::Result<(Game, u64)> {
        if matches!(self.from, From::Scid(_) | From::ChessBase(_)) {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "a database's game is read by Games::game"));
        }
        let r = self.rec(n)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such game"))?;
        let Some(skip) = r.offset.checked_sub(at) else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the source is past this game: read it again from its start"));
        };
        if io::copy(&mut source.by_ref().take(skip), &mut io::sink())? < skip {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut text = vec![];
        source.take((r.len as u64).min(MAX_GAME as u64)).read_to_end(&mut text)?;
        Ok((self.opened(&text), r.offset + text.len() as u64))
    }

    fn opened(&mut self, text: &[u8]) -> Game {
        let g = Game::open(self.format, text);
        self.work.games_parsed += 1;
        self.work.moves_played += g.work().moves_played;
        g
    }

    /// The work done so far: games listed and read, the index's reads, the tree's rows.
    pub fn work(&self) -> Work {
        Work { index_reads: self.index.as_ref().map_or(0, |(i, _)| i.reads()), ..self.work }
    }

    /// The position index of these games, built by the host with
    /// `bragd_gamefiles::chess::positions` once the pass is done, to `depth` moves (0: whole
    /// games). Until it is set, [`Games::tree`] and [`Games::reaching`] give `None`: no search
    /// before the index is done.
    pub fn set_index(&mut self, index: Index, depth: u32) {
        self.index = Some((index, depth));
    }

    /// Whether the position index is set: whether the opening tree and position search can be
    /// shown.
    pub fn has_index(&self) -> bool {
        self.index.is_some()
    }

    /// The opening tree of position `fen` (chess or xiangqi FEN): its rows `from` to `from + n`,
    /// the most played first, into `out` (emptied first); the number of rows and of games that
    /// reach the position. `None` without an index.
    pub fn tree(&mut self, fen: &str, from: u64, n: u64, out: &mut Vec<TreeMove>) -> io::Result<Option<(u64, u32)>> {
        out.clear();
        let Some((idx, depth)) = &self.index else { return Ok(None) };
        let rec = |g: u32| self.rec(g).ok().flatten();
        let name = |id: u32| self.list.names.get(id as usize).map_or(String::new(), |n| n.to_string());
        let t = if self.format == Format::Xiangqi {
            positions::tree(&positions::Xiangqi, idx, fen, *depth, &rec, &name)?
        } else {
            positions::tree(&positions::Chess, idx, fen, *depth, &rec, &name)?
        };
        self.work.tree_rows += t.moves.len() as u64;
        let rows = t.moves.len() as u64;
        out.extend(t.moves.into_iter().skip(from as usize).take(n.min(1000) as usize));
        Ok(Some((rows, t.games)))
    }

    /// The games that reach position `fen`, in the file's order, from game number `from` on:
    /// at most `n` (1,000) of them into `out` (emptied first), found by seeking in the index, so
    /// a later page costs about what the first does. `None` without an index.
    pub fn reaching(&self, fen: &str, from: u32, n: u32, out: &mut Vec<u32>) -> io::Result<Option<()>> {
        out.clear();
        let Some((idx, _)) = &self.index else { return Ok(None) };
        let Some(key) = positions::key_of(self.format, fen) else { return Ok(Some(())) };
        let n = n.min(1000) as usize;
        if n > 0 {
            idx.entries_from(key, from, |g, _| {
                if out.last() != Some(&g) {
                    out.push(g);
                }
                out.len() < n
            })?;
        }
        Ok(Some(()))
    }
}

/// The games' names as the table sorts and searches them.
struct Names<'a>(&'a [Box<str>]);

impl table::Names for Names<'_> {
    fn matching(&self, needle: &str) -> Vec<bool> {
        self.0.iter().map(|n| n.to_lowercase().contains(needle)).collect()
    }

    fn ranks(&self) -> Arc<Vec<u32>> {
        // shortcut: case-folded order, not a language's alphabet; upgrade to a collator if a host asks.
        let keys: Vec<String> = self.0.iter().map(|n| n.to_lowercase()).collect();
        let mut order: Vec<u32> = (0..keys.len() as u32).collect();
        order.sort_by(|&a, &b| keys[a as usize].cmp(&keys[b as usize]));
        let mut rank = vec![0; order.len()];
        for (r, &i) in order.iter().enumerate() {
            rank[i as usize] = r as u32;
        }
        Arc::new(rank)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Event;
    use std::io::Cursor;

    fn game(i: u32, moves: &str) -> String {
        format!("[White \"W{i}\"]\n[Black \"B{}\"]\n[Result \"1-0\"]\n[Date \"{}.01.01\"]\n\n{moves} 1-0\n\n", i % 7, 1990 + i % 30)
    }

    fn file(n: u32) -> Vec<u8> {
        (0..n).map(|i| game(i, if i % 3 == 0 { "1. d4 d5" } else { "1. e4 e5 2. Nf3" })).collect::<String>().into_bytes()
    }

    #[test]
    fn games_listed_by_parts_counted_at_least_until_done() {
        let bytes = file(2500);
        // A range in a bigger source: bytes before and after it are not the file's.
        let mut source = b"junk before\n".to_vec();
        let start = source.len() as u64;
        source.extend_from_slice(&bytes);
        let end = source.len() as u64;
        source.extend_from_slice(b"[White \"Not\"]\n\n1. a4 *\n");
        let mut games = Games::open(Cursor::new(source), start..end, Format::Pgn).unwrap();
        assert_eq!(games.count(), Count { n: 0, exact: false });
        assert!(!games.more(1000).unwrap());
        assert_eq!(games.count(), Count { n: 1000, exact: false });
        let mut rows = vec![];
        games.rows(998, 5, &mut rows);
        assert_eq!(rows.iter().map(|r| r.white.as_str()).collect::<Vec<_>>(), ["W998", "W999"]);
        while !games.more(1000).unwrap() {}
        assert_eq!(games.count(), Count { n: 2500, exact: true });
        assert_eq!(games.work().games_listed, 2500);
        games.rows(1000, 2000, &mut rows);
        assert_eq!((rows.len(), rows[0].white.as_str(), rows[0].n), (1000, "W1000", 1001));
        let g = games.game(2499).unwrap();
        assert_eq!((g.view().tags[0].1.as_str(), g.view().line.len()), ("W2499", 2));
        assert_eq!(games.work().games_parsed, 1);
        // Filtered and sorted.
        let q = Query { player: "w12".into(), sort: table::Sort::White, desc: true, ..Query::default() };
        games.set_query(&q).unwrap();
        assert_eq!(games.count().n, 111);
        games.rows(0, 1, &mut rows);
        assert_eq!(rows[0].white, "W1299");
        games.set_query(&Query::default()).unwrap();
        assert_eq!(games.count().n, 2500);
        assert!(Games::open(Cursor::new(vec![]), 0..0, Format::Senet).is_err());
    }

    /// The position index of `bytes`' games, as a host builds it.
    fn index(games: &Games<Cursor<Vec<u8>>>, bytes: &[u8]) -> Index {
        let mut entries = vec![];
        let mut n = 0u32;
        scan::scan(bytes, &AtomicBool::new(false), Format::Pgn, false, true, |h| {
            positions::walk(&positions::Chess, &scan::text(&h.text), positions::plies(0), |k, c| entries.push(positions::entry(k, n, c)));
            n += 1;
            true
        })
        .unwrap();
        entries.sort_unstable();
        let mut w = positions::Writer::new(vec![]);
        let mut t = positions::TreePart::new(vec![]);
        let info = |g: u32| games.rec(g).ok().flatten().map(|r| positions::Info::of(&r));
        for &e in &entries {
            w.push(e).unwrap();
            t.push(e, &info).unwrap();
        }
        let (postings, blocks, _) = w.finish().unwrap();
        let blocks: Vec<u8> = blocks.iter().flat_map(|(k, at)| [k.to_le_bytes(), at.to_le_bytes()]).flatten().collect();
        Index::open(&blocks, Box::new(Cursor::new(postings)), Box::new(Cursor::new(t.finish().unwrap()))).unwrap()
    }

    #[test]
    fn the_tree_and_a_search_once_the_index_is_there() {
        let bytes = file(9000);
        let mut games = Games::open(Cursor::new(bytes.clone()), 0..bytes.len() as u64, Format::Pgn).unwrap();
        while !games.more(4000).unwrap() {}
        let mut tree = vec![];
        let start = bragd_gamefiles::chess::pgn::START;
        assert_eq!(games.tree(start, 0, 10, &mut tree).unwrap(), None, "no index, no tree");
        let mut found = vec![];
        assert_eq!(games.reaching(start, 0, 10, &mut found).unwrap(), None);
        let idx = index(&games, &bytes);
        games.set_index(idx, 0);
        assert!(games.has_index());
        assert_eq!(games.tree(start, 0, 10, &mut tree).unwrap(), Some((2, 9000)));
        assert_eq!(tree.iter().map(|m| (m.san.as_str(), m.games)).collect::<Vec<_>>(), [("e4", 6000), ("d4", 3000)]);
        assert_eq!(games.tree(start, 1, 10, &mut tree).unwrap(), Some((2, 9000)));
        assert_eq!(tree[0].san, "d4");
        assert_eq!(games.work().tree_rows, 4);
        // The games after 1. e4, paged: a page far in costs about what the first does.
        let mut b = rules_chess::Position::starting();
        b = b.make_move(bragd_gamefiles::chess::pgn::san_move(&b, "e4").unwrap());
        let e4 = bragd_gamefiles::chess::pgn::fen(&b);
        let r0 = games.work().index_reads;
        games.reaching(&e4, 0, 50, &mut found).unwrap();
        let first = games.work().index_reads - r0;
        assert_eq!(found[..3], [1, 2, 4]);
        games.reaching(&e4, 8900, 50, &mut found).unwrap();
        let late = games.work().index_reads - r0 - first;
        assert_eq!((found[0], found.len()), (8900, 50));
        assert!(late <= first + 3, "first page {first} reads, a late one {late}");
        // A query on the position goes through the index.
        games.set_query(&Query { position: e4.clone(), ..Query::default() }).unwrap();
        assert_eq!(games.count().n, 6000);
        // Opened from the table, the game steps and plays.
        let mut g = games.game(1).unwrap();
        assert!(g.apply(Event::Last));
        assert_eq!(g.view().step, 3);
    }

    /// A source that counts the bytes read from it.
    struct Counted<R> {
        r: R,
        read: u64,
    }

    impl<R: Read> Read for Counted<R> {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let n = self.r.read(b)?;
            self.read += n as u64;
            Ok(n)
        }
    }

    impl<R: Seek> Seek for Counted<R> {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.r.seek(to)
        }
    }

    /// Two files to keep a table in, under the system's temporary folder, and their paths.
    fn files(name: &str) -> [(File, std::path::PathBuf); 2] {
        ["rows", "names"].map(|k| {
            let p = temp(name, k);
            (File::options().read(true).write(true).create(true).truncate(false).open(&p).unwrap(), p)
        })
    }

    fn temp(name: &str, k: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("bragd-boards-{}-{name}.{k}", std::process::id()))
    }

    /// Removes the files `files(name)` makes when the test ends, passed or failed.
    struct Gone(&'static str);

    impl Drop for Gone {
        fn drop(&mut self) {
            for k in ["rows", "names"] {
                let _ = std::fs::remove_file(temp(self.0, k));
            }
        }
    }

    #[test]
    fn rows_kept_on_disk_and_reopened_without_reading_the_file() {
        let bytes = file(2500);
        let open = || Games::open(Counted { r: Cursor::new(bytes.clone()), read: 0 }, 0..bytes.len() as u64, Format::Pgn).unwrap();
        let _gone = Gone("kept");
        let [(rows, rp), (names, np)] = files("kept");
        let mut games = open();
        assert!(!games.more(100).unwrap());
        // Rows listed before are written out too.
        assert!(!games.keep(rows, names).unwrap());
        assert_eq!(games.count(), Count { n: 100, exact: false });
        while !games.more(1000).unwrap() {
            assert_eq!(games.list.recs.len(), 0, "no row held in memory between calls");
        }
        assert_eq!((games.list.recs.len(), games.count()), (0, Count { n: 2500, exact: true }));
        assert_eq!(std::fs::metadata(&rp).unwrap().len(), 2500 * ROW as u64);
        let mut out = vec![];
        games.rows(999, 2, &mut out);
        assert_eq!(out.iter().map(|r| (r.white.as_str(), r.n)).collect::<Vec<_>>(), [("W999", 1000), ("W1000", 1001)]);
        games.set_query(&Query { player: "w12".into(), sort: table::Sort::White, desc: true, ..Query::default() }).unwrap();
        assert_eq!(games.count().n, 111);
        games.rows(0, 1, &mut out);
        assert_eq!(out[0].white, "W1299");
        drop(games);

        // Opened again: the table is there, and not a byte of the file is read for it.
        let mut again = open();
        let [(rows, _), (names, _)] = files("kept");
        assert!(again.keep(rows, names).unwrap());
        assert_eq!(again.count(), Count { n: 2500, exact: true });
        assert_eq!(again.work().games_listed, 0);
        assert!(again.more(1000).unwrap());
        again.rows(2499, 1, &mut out);
        assert_eq!(out[0].white, "W2499");
        let g = again.game(2499).unwrap();
        assert_eq!(g.view().tags[0].1, "W2499");
        let one = again.rec(2499).unwrap().unwrap().len as u64;
        assert!(one > 0 && again.source_read() == one, "only the game opened is read: {} bytes", again.source_read());

        // A table cut short (no end written) is made again.
        let [(rows, _), (names, _)] = files("kept");
        names.set_len(std::fs::metadata(&np).unwrap().len() - 4).unwrap();
        let mut cut = open();
        assert!(!cut.keep(rows, names).unwrap());
        assert_eq!(cut.count().n, 0);
        drop((again, cut));
    }

    impl<R> Games<Counted<R>> {
        fn source_read(&self) -> u64 {
            match &self.from {
                From::Text(s, _) => s.read,
                _ => 0,
            }
        }
    }

    #[test]
    fn a_stream_listed_by_parts_and_its_games_read_on() {
        let bytes = file(2500);
        let mut games = Games::stream(Format::Pgn).unwrap();
        assert!(games.more(10).is_err() && games.game(0).is_err());
        // A source that only streams: no Seek.
        let mut source = &bytes[..];
        assert!(!games.more_from(&mut source, 1000).unwrap());
        assert_eq!(games.count(), Count { n: 1000, exact: false });
        while !games.more_from(&mut source, 1000).unwrap() {}
        assert_eq!(games.count(), Count { n: 2500, exact: true });
        let mut out = vec![];
        games.rows(999, 2, &mut out);
        assert_eq!(out.iter().map(|r| r.white.as_str()).collect::<Vec<_>>(), ["W999", "W1000"]);
        assert!(games.rows_match(&bytes));

        // Read from a fresh stream, then on from where it is: no byte twice.
        let mut s = Counted { r: &bytes[..], read: 0 };
        let (g, at) = games.game_from(2000, &mut s, 0).unwrap();
        assert_eq!(g.view().tags[0].1, "W2000");
        let (g, at2) = games.game_from(2001, &mut s, at).unwrap();
        assert_eq!(g.view().tags[0].1, "W2001");
        assert_eq!((s.read, at2), (at2, at2));
        assert_eq!(games.game_from(5, &mut s, at2).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(games.work().games_parsed, 2);
        assert_eq!(Games::open(Cursor::new(bytes), 0..0, Format::Pgn).unwrap().more_from(&mut &b""[..], 1).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }

    impl<S: Read + Seek> Games<S> {
        /// Whether every row's place is where its game starts in `bytes`.
        fn rows_match(&self, bytes: &[u8]) -> bool {
            (0..self.listed()).all(|g| {
                let r = self.rec(g).unwrap().unwrap();
                bytes[r.offset as usize..].starts_with(format!("[White \"W{g}\"]").as_bytes())
            })
        }
    }

    #[test]
    fn a_file_of_long_names_stops_at_the_names_budget() {
        // 2,000 games, each with a White name of its own as long as a tag keeps: 8 MB of names.
        let long = "x".repeat(bragd_gamefiles::chess::pgn::MAX_TAG - 8);
        let bytes: Vec<u8> = (0..2000).flat_map(|g| format!("[White \"{g} {long}\"]\n[Black \"B\"]\n\n1. e4 *\n\n").into_bytes()).collect();
        let limits = Limits { memory: 1 << 20, ..Limits::default() };
        let mut games = Games::open(Cursor::new(bytes.clone()), 0..bytes.len() as u64, Format::Pgn).unwrap();
        games.limit(limits);
        assert!(!games.capped());
        assert!(games.more(u32::MAX).unwrap());
        // Each name costs twice its bytes and 64 more: 1 MiB holds about 128 of them.
        let n = games.work().games_listed;
        assert!(games.capped() && (120..=130).contains(&n), "{n} games listed");
        assert_eq!(games.count(), Count { n, exact: true });

        // Streamed, the same; a kept table cut short is not finished, so it is made again.
        let _gone = Gone("capped");
        let [(rows, _), (names, _)] = files("capped");
        let mut s = Games::stream(Format::Pgn).unwrap();
        s.limit(limits);
        assert!(!s.keep(rows, names).unwrap());
        let mut source = &bytes[..];
        while !s.more_from(&mut source, 100).unwrap() {}
        // Kept rows cost no memory, so a few more fit.
        let kept_n = s.work().games_listed;
        assert!(s.capped() && (n..n + 10).contains(&kept_n), "{kept_n} games listed");
        let [(rows, _), (names, _)] = files("capped");
        assert!(!Games::stream(Format::Pgn).unwrap().keep(rows, names).unwrap());

        // A cap on games stops there too.
        let mut few = Games::open(Cursor::new(bytes.clone()), 0..bytes.len() as u64, Format::Pgn).unwrap();
        few.limit(Limits { games: 10, ..Limits::default() });
        assert!(few.more(u32::MAX).unwrap() && few.capped());
        assert_eq!(few.count().n, 10);
    }

    #[test]
    fn tiny_games_stop_at_the_memory_budget_and_a_stream_at_its_ratio() {
        // 100,000 games with the same one name: each row held in memory counts.
        let bytes = "[White \"a\"]\n\n1. e4 *\n\n".repeat(100_000).into_bytes();
        let row = std::mem::size_of::<Rec>();
        let mut games = Games::stream(Format::Pgn).unwrap();
        games.limit(Limits { memory: 1000 * row, ..Limits::default() });
        let mut source = &bytes[..];
        while !games.more_from(&mut source, 300).unwrap() {}
        let n = games.work().games_listed;
        assert!(games.capped() && (990..=1000).contains(&n), "{n} games listed");

        // Said to unpack from 1,000 bytes, the stream stops at 50 times that.
        let mut s = Games::stream(Format::Pgn).unwrap();
        s.packed(1000);
        let mut source = &bytes[..];
        while !s.more_from(&mut source, 1000).unwrap() {}
        let n = s.work().games_listed;
        // 50,001 bytes hold 2,272 games of 22 bytes, and the start of one more.
        assert!(s.capped() && (2272..=2273).contains(&n), "{n} games listed");
        assert!(bytes.len() - source.len() <= 50_001);
        // From 100,000 bytes it may unpack to all 2,200,000: not capped.
        let mut all = Games::stream(Format::Pgn).unwrap();
        all.packed(100_000);
        let mut source = &bytes[..];
        while !all.more_from(&mut source, 30_000).unwrap() {}
        assert!(!all.capped() && all.work().games_listed == 100_000);
    }

    #[test]
    fn a_stream_with_no_game_end_stops_at_the_memory_budget() {
        // 20 MiB of spaces: no game ever ends, so one call would hold every byte.
        let mut source = Counted { r: io::repeat(b' ').take(20 << 20), read: 0 };
        let mut games = Games::stream(Format::Pgn).unwrap();
        games.limit(Limits { memory: 1 << 20, ..Limits::default() });
        games.packed(1 << 20);
        while !games.more_from(&mut source, 1000).unwrap() {}
        assert!(games.capped() && games.work().games_listed == 0);
        assert!(source.read <= (1 << 20) + 1, "{} bytes read", source.read);
    }

    /// A database's files beside the fixture `name` of `bragd-gamefiles`.
    fn beside(name: &str) -> Box<Files> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bragd-gamefiles/src/chess").join(name);
        Box::new(move |ext| Ok(Box::new(std::fs::File::open(p.with_extension(ext))?) as Box<dyn bragd_gamefiles::Source>))
    }

    #[test]
    fn scid_and_chessbase_listed_at_once_and_read_by_seeking() {
        for mut games in [Games::<Cursor<Vec<u8>>>::scid(beside("scid-test/test.si4"), false).unwrap(), Games::chessbase(beside("cbh-test/Games.cbh"))] {
            assert!(games.more(1).unwrap());
            let c = games.count();
            assert!(c.exact && c.n > 0, "{c:?}");
            let mut rows = vec![];
            games.rows(0, 1, &mut rows);
            assert!(!rows[0].white.is_empty());
            let last = games.number(c.n - 1).unwrap();
            let g = games.game(last).unwrap();
            assert!(!g.view().line.is_empty() && g.view().tags.iter().any(|(k, _)| k == "White"));
        }
    }
}
