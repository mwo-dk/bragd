//! A file's games: listed by one pass the host drives, shown by range, filtered and sorted, each
//! opened by number; the opening tree and position search from a position index.

use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bragd_gamefiles::Files;
use bragd_gamefiles::chess::positions::{self, Index, TreeMove};
use bragd_gamefiles::chess::scan::{self, MAX_GAME};
use bragd_gamefiles::chess::table::{self, Indexer, Query, Rec, Row};
use bragd_gamefiles::chess::{Format, cbh, scid};

use crate::{Count, Game, Work};

/// The games of one file, or of one SCID or ChessBase database.
pub struct Games<S> {
    from: From<S>,
    format: Format,
    recs: Vec<Rec>,
    names: Vec<Box<str>>,
    indexer: Indexer,
    /// Where the pass goes on in the source.
    next: u64,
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
}

impl<S: Read + Seek> Games<S> {
    /// The games in `range` of `source` (a whole file is `0..len`), a file of `format`: PGN,
    /// PDN, xiangqi PGN, KIF or CSA. Nothing is read until [`Games::more`].
    pub fn open(source: S, range: Range<u64>, format: Format) -> io::Result<Games<S>> {
        if !matches!(format, Format::Pgn | Format::Pdn | Format::Xiangqi | Format::Kif | Format::Csa) {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "no board games of this format"));
        }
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
        Games { from, format, recs: vec![], names: vec![], indexer: Indexer::new(format), next, done: false, order: None, index: None, work: Work::default() }
    }

    /// Lists up to `games` more games; true once every game is listed. A host calls it on its
    /// own thread or between ticks, and shows the count as "at least" until then. A SCID or
    /// ChessBase database is listed whole in one call.
    pub fn more(&mut self, games: u32) -> io::Result<bool> {
        if self.done || games == 0 {
            return Ok(self.done);
        }
        let stop = AtomicBool::new(false);
        let (recs, names, ix, work) = (&mut self.recs, &mut self.names, &mut self.indexer, &mut self.work);
        // `base`: where the scan began in the source, which its offsets count from.
        let mut add = |h: &scan::Head, base: u64| {
            let mut r = ix.rec(h);
            r.offset += base;
            recs.push(r);
            names.extend(ix.take_fresh().into_iter().map(|(_, n)| n));
            work.games_listed += 1;
        };
        match &mut self.from {
            From::Text(source, range) => {
                source.seek(SeekFrom::Start(self.next))?;
                let base = self.next;
                let r = BufReader::with_capacity(64 << 10, source.take(range.end.saturating_sub(base)));
                let (mut listed, mut end) = (0u32, None);
                scan::scan(r, &stop, self.format, true, false, |h| {
                    add(h, base);
                    listed += 1;
                    end = Some(base + h.offset + h.len);
                    listed < games
                })?;
                // Fewer than asked: the pass reached the end of the range.
                match end {
                    Some(e) if listed >= games && e < range.end && e > base => self.next = e,
                    _ => self.done = true,
                }
            }
            From::Scid(base) => {
                scan::scid_heads(base, &stop, &Default::default(), |h| {
                    add(h, 0);
                    true
                })?;
                self.done = true;
            }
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
                    add(&head, 0);
                    true
                })?;
                self.done = true;
            }
        }
        Ok(self.done)
    }

    /// How many games the table shows: those the query lets through, or all; at least so many
    /// until every game is listed.
    pub fn count(&self) -> Count {
        let n = self.order.as_ref().map_or(self.recs.len(), Vec::len) as u64;
        Count { n, exact: self.done }
    }

    /// The table's rows `from` to `from + n` (at most 1,000), in its order, into `out`, which
    /// is emptied first.
    pub fn rows(&self, from: u64, n: u64, out: &mut Vec<Row>) {
        out.clear();
        let name = |id: u32| self.names.get(id as usize).map_or(String::new(), |n| n.to_string());
        let end = from.saturating_add(n.min(1000)).min(self.count().n);
        for i in from..end {
            let g = self.number(i).unwrap_or(u32::MAX);
            if let Some(r) = self.recs.get(g as usize) {
                out.push(table::row(g, r, self.format, &name));
            }
        }
    }

    /// The game shown at row `i` of the table: its number in the file, from 0.
    pub fn number(&self, i: u64) -> Option<u32> {
        match &self.order {
            Some(o) => o.get(i as usize).copied(),
            None => (i < self.recs.len() as u64).then_some(i as u32),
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
        let recs = &self.recs;
        let mut rows = |each: &mut dyn FnMut(u32, &Rec)| -> io::Result<()> {
            for (i, r) in recs.iter().enumerate() {
                each(i as u32, r);
            }
            Ok(())
        };
        let all = *q == Query::default();
        let order = table::query(q, recs.len() as u32, &mut rows, &Names(&self.names), within.as_deref())?;
        self.order = (!all).then_some(order);
        Ok(())
    }

    /// Game `n` of the file (from 0), read now and played out.
    pub fn game(&mut self, n: u32) -> io::Result<Game> {
        let r = *self.recs.get(n as usize).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such game"))?;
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
        };
        let g = Game::open(self.format, &text);
        self.work.games_parsed += 1;
        self.work.moves_played += g.work().moves_played;
        Ok(g)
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
        let (recs, names) = (&self.recs, &self.names);
        let rec = |g: u32| recs.get(g as usize).copied();
        let name = |id: u32| names.get(id as usize).map_or(String::new(), |n| n.to_string());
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
