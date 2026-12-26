//! A PGN file's games as a table, for files of any size: one pass reads only where each game
//! starts and its headers (on a thread of its own, the table filling as it goes), into a table
//! kept in the cache (`kept`), with only the names in memory; the next open reads that table
//! and no pass is needed. A game's moves are read when it is opened. `.pgn.gz`, `.pgn.zst` and `.pgn.bz2` are read as
//! they unpack.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bragd_gamefiles::chess::scan::{self, Counted, Head, MAX_GAME, scan, text};
use bragd_gamefiles::chess::table::{self, Indexer, Query, Rec, Row};
use bragd_gamefiles::chess::{Format, pgn};
use bragd_gamefiles::Progress;

/// How the file is packed, by its name; a DhtmlXQ game by its first bytes, read as the PGN it
/// is turned into (`xiangqi::dhtml_to_pgn`).
#[derive(Clone, Copy, PartialEq)]
enum Pack {
    None,
    Gz,
    Zst,
    Bz2,
    Dhtml,
}

fn pack(path: &Path) -> Pack {
    let n = path.to_string_lossy().to_ascii_lowercase();
    if n.ends_with(".gz") {
        Pack::Gz
    } else if n.ends_with(".zst") {
        Pack::Zst
    } else if n.ends_with(".bz2") {
        Pack::Bz2
    } else if is_dhtml(path) {
        Pack::Dhtml
    } else {
        Pack::None
    }
}

/// Endings of common files that are never a DhtmlXQ game, whatever their first bytes say.
const NOT_DHTML: &[&str] = &[
    "7z", "aac", "avi", "bin", "bmp", "bz2", "c", "cbh", "cbv", "cpp", "css", "csv", "doc", "docx", "epd", "exe", "fen", "flac", "gif",
    "go", "gz", "h", "heic", "htm", "html", "ico", "iso", "java", "jpeg", "jpg", "js", "json", "kif", "md", "mkv", "mov", "mp3", "mp4",
    "odt", "ogg", "parquet", "pdf", "pdn", "pgn", "png", "ppt", "pptx", "py", "rar", "rs", "sgf", "sh", "si4", "si5", "sqlite", "svg",
    "tar", "tif", "tiff", "toml", "ts", "wav", "webm", "webp", "xls", "xlsx", "xml", "xz", "yaml", "yml", "zip", "zst",
];

/// Whether a file of this name may be a DhtmlXQ game: no ending, `.che`, `.txt`, `.dhtmlxq`, or
/// an "ending" that is no common file type (`001-1.古谱的启示`, `game.abc`).
pub fn dhtml_name(name: &str) -> bool {
    match name.rsplit_once('.') {
        None | Some(("", _)) => true,
        Some((_, e)) => {
            ["che", "txt", "dhtmlxq"].iter().any(|x| e.eq_ignore_ascii_case(x)) || !NOT_DHTML.contains(&e.to_ascii_lowercase().as_str())
        }
    }
}

/// `path` opened for reading only when it is a regular file: never a FIFO or a device.
pub(crate) fn open_regular(path: &Path) -> io::Result<File> {
    let f = File::open(path)?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file"));
    }
    Ok(f)
}

/// Whether the file at `path` is a DhtmlXQ game, by its first bytes: only a name such files
/// may have (`dhtml_name`), and only a regular file (a FIFO is never opened).
pub(crate) fn is_dhtml(path: &Path) -> bool {
    let named = path.file_name().is_some_and(|n| dhtml_name(&n.to_string_lossy()));
    if !named || !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return false;
    }
    let mut head = [0u8; 64];
    open_regular(path).and_then(|mut f| read_full(&mut f, &mut head)).is_ok_and(|n| bragd_gamefiles::xiangqi::is_dhtml(&head[..n]))
}

/// What one file may cost: a file of endless tiny games, or a small packed file that unpacks
/// to terabytes, stops here, with the games read so far and a note saying so.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Games in the table (a row in the kept table each).
    pub games: usize,
    /// Bytes of the names kept (players, events, openings), with what keeping each costs.
    pub names: usize,
    /// Half-moves of the games listed, in all: a backgammon match's actions, which
    /// `records::read_at` keeps for all its games (`records::MATCH_ACTIONS`).
    pub plies: usize,
    /// How many times its own size a packed file may unpack to: `knowledge.max_unpack_ratio`,
    /// the rule an import keeps (`stream::games`).
    pub ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { games: u32::MAX as usize, names: 256 << 20, plies: usize::MAX, ratio: bragd_core::config::MAX_UNPACK_RATIO }
    }
}

/// The file's text, unpacked as it is read (up to `unpacked` bytes); `read` counts the file's
/// own bytes.
pub(crate) fn reader(path: &Path, read: Arc<AtomicU64>, unpacked: u64) -> io::Result<Box<dyn Read + Send>> {
    let f = BufReader::new(Counted { inner: File::open(path)?, read });
    Ok(match pack(path) {
        Pack::None => Box::new(f),
        Pack::Gz | Pack::Zst | Pack::Bz2 => Box::new(crate::stream::unpack(&path.to_string_lossy(), f)?.take(unpacked)),
        Pack::Dhtml => {
            let mut text = vec![];
            f.take(bragd_gamefiles::xiangqi::DHTML_MAX).read_to_end(&mut text)?;
            let pgn = bragd_gamefiles::xiangqi::dhtml_to_pgn(&String::from_utf8_lossy(&text));
            Box::new(io::Cursor::new(pgn.into_bytes()).take(unpacked))
        }
    })
}

fn is_pgn(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "pgn")
}

/// The PGN file a ChessBase archive (`.cbv`) of a PGN database unpacks to (`cbv::unpacked`,
/// once per archive as it is); None for any other file.
fn archived_pgn(path: &Path) -> io::Result<Option<PathBuf>> {
    if !super::bases::is_cbv(path) {
        return Ok(None);
    }
    Ok(super::bases::unpacked(path)?.into_iter().next().filter(|p| is_pgn(p)))
}

/// An index of `len` bytes holds whole entries of `entry` bytes, or its last one was cut.
fn whole_entries(len: u64, entry: u64) -> io::Result<()> {
    if len.is_multiple_of(entry) { Ok(()) } else { Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the index ends in the middle of a game")) }
}

/// The games of a ChessBase database (`cbh`), as the pass over a PGN file sees them: a game's
/// `offset` is its record in the `.cbh` file. `read` is told how far of `size` it is: an
/// archive's (`.cbv`) `size` is twice its own, the first half its unpacking (stopped by `stop`
/// too), the second its `.cbh` file read.
/// `full` as `scan` takes it, for an archive of a PGN database (`archived_pgn`).
fn scan_cbh(path: &Path, stop: &AtomicBool, read: &AtomicU64, size: u64, full: bool, mut each: impl FnMut(&Head) -> bool) -> io::Result<()> {
    let mut head = Head { offset: 0, len: 0, tags: Default::default(), plies: 0, sans: vec![], text: vec![], format: Format::Pgn };
    let share = |n: u64, of: u64, base: u64| read.store(base + (n.min(of) as u128 * (size / 2) as u128 / of.max(1) as u128) as u64, Ordering::Relaxed);
    let cbh_len = if super::bases::is_cbv(path) {
        let mut len = 0;
        let unpacked = super::bases::unpacked_with(path, &|| stop.load(Ordering::Relaxed), &|n, of| share(n, of, 0))?;
        if let Some(pgn) = unpacked.first().filter(|p| is_pgn(p)) {
            let of = std::fs::metadata(pgn)?.len();
            let counted = Arc::new(AtomicU64::new(0));
            let r = BufReader::with_capacity(1 << 16, Counted { inner: File::open(pgn)?, read: counted.clone() });
            return scan(r, stop, Format::Pgn, full, false, |h| {
                share(counted.load(Ordering::Relaxed), of, size / 2);
                each(h)
            });
        }
        for p in unpacked {
            len += std::fs::metadata(&p)?.len();
        }
        Some(len)
    } else {
        None
    };
    let progress = |n: u64| match cbh_len {
        Some(len) => share(n, len, size / 2),
        None => read.store(n, Ordering::Relaxed),
    };
    super::bases::cbh_scan(path, &|| stop.load(Ordering::Relaxed), &progress, |record, g| {
        for t in &mut head.tags {
            t.clear();
        }
        for (k, v) in &g.tags {
            if let Some(i) = scan::WANTED.iter().position(|w| w == k) {
                head.tags[i].clone_from(v);
            }
        }
        head.offset = record;
        head.plies = g.moves * 2;
        each(&head)
    })
}

/// Whose games a PGN-family file holds: draughts for `.pdn`, xiangqi when the first tags of a
/// PGN file say so (`xiangqi::is_xiangqi`), else chess.
pub fn kind(path: &Path) -> Format {
    if super::bases::is_scid(path) {
        return Format::Pgn;
    }
    if let Some(f @ (Format::Pdn | Format::Kif | Format::Csa | Format::Senet | Format::Ur | Format::Backgammon | Format::Tafl)) = super::format(path) {
        return f;
    }
    if super::is_backgammon_sgf(path) {
        return Format::Backgammon;
    }
    if super::bases::is_cbh(path) {
        return Format::Pgn;
    }
    let mut head = vec![];
    let xiangqi = reader(path, Arc::default(), bragd_gamefiles::xiangqi::SNIFF as u64)
        .and_then(|r| r.take(bragd_gamefiles::xiangqi::SNIFF as u64).read_to_end(&mut head))
        .is_ok_and(|_| bragd_gamefiles::xiangqi::is_xiangqi(&head));
    if xiangqi { Format::Xiangqi } else { Format::Pgn }
}

#[derive(Default)]
struct Shared {
    /// The kept table's rows (`kept`): `count` of them so far.
    rows: Option<File>,
    count: u32,
    strings: Vec<Box<str>>,
    done: bool,
    /// Stopped at `Limits`: the table has the games read until then.
    capped: bool,
    error: Option<String>,
}

/// Where the games come from when one is read: the file, or an unpacker kept where it stopped,
/// so that reading on through the file does not unpack it again from the start.
struct Source {
    path: PathBuf,
    open: Option<(Box<dyn Read + Send>, u64)>,
}

impl Shared {
    /// Game `i`'s row.
    fn rec(&self, i: u32) -> Option<Rec> {
        table::get(&mut self.rows.as_ref()?, i, self.count).ok().flatten()
    }
}

impl Source {
    fn read(&mut self, offset: u64, len: u32) -> io::Result<Vec<u8>> {
        let mut buf = vec![0; len.min(MAX_GAME) as usize];
        if pack(&self.path) == Pack::None {
            let mut f = File::open(&self.path)?;
            f.seek(SeekFrom::Start(offset))?;
            let n = read_full(&mut f, &mut buf)?;
            buf.truncate(n);
            return Ok(buf);
        }
        // ponytail: a packed file is unpacked from its start for a game before the last one
        // read; seek points every few MB would make going back cheap, if it is ever slow.
        if self.open.as_ref().is_none_or(|(_, at)| *at > offset) {
            self.open = Some((reader(&self.path, Arc::default(), u64::MAX)?, 0));
        }
        let (r, at) = self.open.as_mut().expect("opened above");
        io::copy(&mut r.take(offset - *at), &mut io::sink())?;
        let n = read_full(r, &mut buf)?;
        *at = offset + n as u64;
        buf.truncate(n);
        Ok(buf)
    }
}

fn read_full(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// The games of one PGN file.
pub struct Table {
    pub path: PathBuf,
    /// `Pgn`, or `Pdn` for draughts.
    pub format: Format,
    shared: Arc<Mutex<Shared>>,
    read: Arc<AtomicU64>,
    size: u64,
    stop: Arc<AtomicBool>,
    source: Mutex<Source>,
    /// A SCID database's names and files, when the file is one (`scid`).
    scid: Option<Arc<bragd_gamefiles::chess::scid::Base>>,
    /// The bytes of a SCID database's games file.
    scid_games: u64,
    /// A ChessBase archive's unpacked files, kept while this reads them (`cbv::hold`).
    _held: Option<super::bases::Held>,
    /// A ChessBase database's files, opened once for all its games.
    cbh: Option<super::bases::Cbh>,
    /// The PGN file a ChessBase archive of a PGN database unpacks to, looked up once (`archived`);
    /// boxed, so a Table stays small enough to sit beside a Go collection in an enum.
    archived: Box<std::sync::OnceLock<Option<PathBuf>>>,
    /// A backgammon match file, read and parsed once for all its games (`records::read_at`).
    /// The most actions of a backgammon match `records::read_at` keeps: `Limits::plies`.
    pub(crate) plies: usize,
    pub(crate) backgammon: std::sync::OnceLock<Result<Box<bragd_gamefiles::backgammon::Match>, (io::ErrorKind, String)>>,
}

impl Drop for Table {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Table {
    /// Starts reading the file's games, on a thread of its own.
    pub fn open(path: &Path) -> io::Result<Table> {
        Table::open_with(path, Limits::default())
    }

    /// `open`, with limits of its own.
    pub fn open_with(path: &Path, limits: Limits) -> io::Result<Table> {
        Table::start(path, limits, Arc::new(AtomicBool::new(false)))
    }

    /// `open_with`, heeding `stop` from the start: a test sets it before the thread runs.
    fn start(path: &Path, limits: Limits, stop: Arc<AtomicBool>) -> io::Result<Table> {
        let size = std::fs::metadata(path)?.len();
        let read = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(Mutex::new(Shared::default()));
        let source = Mutex::new(Source { path: path.to_path_buf(), open: None });
        // shortcut: no cache folder (a system that names none): the temporary folder's, which the system clears.
        let root = super::kept::root().unwrap_or_else(|| std::env::temp_dir().join("bragd-tables"));
        let writer = match super::kept::open(&root, path)? {
            super::kept::Opened::Whole { rows, count, names } => {
                *shared.lock().unwrap_or_else(|e| e.into_inner()) = Shared { rows: Some(rows), count, strings: names, done: true, capped: false, error: None };
                read.store(size, Ordering::Relaxed);
                None
            }
            super::kept::Opened::Fresh(w) => {
                shared.lock().unwrap_or_else(|e| e.into_inner()).rows = Some(w.reader()?);
                Some(w)
            }
        };
        if super::bases::is_scid(path) {
            let base = Arc::new(super::bases::scid(path)?);
            let scid_games = std::fs::metadata(super::bases::scid_games(path))?.len();
            let (sh, st, b, rd) = (shared.clone(), stop.clone(), base.clone(), read.clone());
            let v5 = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("si5"));
            if let Some(writer) = writer {
            std::thread::Builder::new()
                .name("chess-games".into())
                .spawn(move || index(|each| {
                    scan::scid_heads(&b, &st, &rd, each)?;
                    if b.names_cut() {
                        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the names file ends in the middle of a name"));
                    }
                    // SCID 5's index has no count, but a part of an entry says it was cut.
                    if v5 { whole_entries(size, b.entry_len()) } else { Ok(()) }
                }, &sh, Format::Pgn, limits, writer, &st))?;
            }
            return Ok(Table { path: path.to_path_buf(), format: Format::Pgn, shared, read, size, stop, source, scid: Some(base), scid_games, _held: None, cbh: None, archived: Default::default(), plies: limits.plies, backgammon: Default::default() });
        }
        if super::bases::is_cbh(path) {
            // An archive is unpacked first, then read: its bar has both (`scan_cbh`).
            let size = if super::bases::is_cbv(path) { size.saturating_mul(2) } else { size };
            if let Some(writer) = writer {
                let (sh, st, rd, p) = (shared.clone(), stop.clone(), read.clone(), path.to_path_buf());
                std::thread::Builder::new()
                    .name("chess-games".into())
                    .spawn(move || index(|each| scan_cbh(&p, &st, &rd, size, true, each), &sh, Format::Pgn, limits, writer, &st))?;
            }
            let _held = super::bases::is_cbv(path).then(|| super::bases::hold(path));
            return Ok(Table { path: path.to_path_buf(), format: Format::Pgn, shared, read, size, stop, source, scid: None, scid_games: 0, _held, cbh: Some(super::bases::Cbh::new(path)), archived: Default::default(), plies: limits.plies, backgammon: Default::default() });
        }
        let format = kind(path);
        // As many games as `records::read_at` keeps; past them, the table says it was cut.
        let limits = if format == Format::Backgammon { Limits { games: limits.games.min(bragd_gamefiles::backgammon::MAX_GAMES), plies: limits.plies.min(crate::records::MATCH_ACTIONS), ..limits } } else { limits };
        if let Some(writer) = writer {
            let r = reader(path, read.clone(), u64::MAX)?;
            let (sh, st, rd) = (shared.clone(), stop.clone(), read.clone());
            std::thread::Builder::new().name("chess-games".into()).spawn(move || {
                // A stop is heard as the bytes unpack, not only between games: a bomb has none.
                let halt = || st.load(Ordering::Relaxed);
                let r = BufReader::with_capacity(1 << 16, crate::stream::capped(r, limits.ratio, &rd, &halt));
                index(|each| scan(r, &st, format, true, false, each), &sh, format, limits, writer, &st)
            })?;
        }
        Ok(Table { path: path.to_path_buf(), format, shared, read, size, stop, source, scid: None, scid_games: 0, _held: None, cbh: None, archived: Default::default(), plies: limits.plies, backgammon: Default::default() })
    }

    pub fn progress(&self) -> Progress {
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        Progress { games: s.count as usize, done: s.done, capped: s.capped, read: self.read.load(Ordering::Relaxed).min(self.size), size: self.size, error: s.error.clone() }
    }

    /// How many Games the file says it has and does not: it was cut short. Only SCID 4's index
    /// and a ChessBase header (in records, which may be texts) say how many they have.
    pub fn missing(&self) -> u64 {
        if super::bases::is_cbh(&self.path) && self.archived().is_none() {
            return super::bases::cbh_missing(&self.path).unwrap_or(0);
        }
        self.scid.as_ref().map_or(0, |b| b.stated().saturating_sub(b.count).into())
    }

    /// Whether the file has every byte of the game at index `i`: false where a SCID or ChessBase
    /// database's games file was cut before the game's end, which `game` gives without its last
    /// moves.
    fn has_all_of(&self, i: u32) -> bool {
        let at = self.shared.lock().unwrap_or_else(|e| e.into_inner()).rec(i).map(|r| r.offset);
        if let Some(base) = &self.scid {
            return at.and_then(|n| base.entry(n as u32).ok()).is_some_and(|e| e.offset + u64::from(e.len) <= self.scid_games);
        }
        if let Some(cbh) = self.cbh.as_ref().filter(|_| self.archived().is_none()) {
            return at.is_some_and(|n| cbh.has_moves(n));
        }
        true
    }

    /// A `FileTooLarge` error where the game at index `i` is longer than `MAX_GAME`, the most
    /// `text` reads of it: it is not read cut short (#767).
    pub(crate) fn short_enough(&self, i: u32) -> io::Result<()> {
        let rec = self.shared.lock().unwrap_or_else(|e| e.into_inner()).rec(i);
        if rec.is_some_and(|r| r.len > MAX_GAME) { Err(io::ErrorKind::FileTooLarge.into()) } else { Ok(()) }
    }

    /// `archived_pgn` of this file, kept once found: the Table holds the archive (`Held`), so
    /// it cannot change. A failed lookup is not kept, so the next read tries again.
    fn archived(&self) -> Option<&Path> {
        if let Some(found) = self.archived.get() {
            return found.as_deref();
        }
        let found = archived_pgn(&self.path).ok()?;
        self.archived.get_or_init(|| found).as_deref()
    }

    /// The game at index `i`, read and played out, where the file has every byte of it
    /// (`has_all_of`); else an `UnexpectedEof` error, or `game`'s for one too long.
    pub fn whole_game(&self, i: u32) -> io::Result<pgn::Game> {
        // A ChessBase game is read once: only one the reader marks cut is looked at again.
        let text = if self.cbh.is_some() { Some(self.text(i)?).filter(|t| !t.contains(bragd_gamefiles::chess::cbh::CUT_NOTE)) } else { None };
        if text.is_none() && !self.has_all_of(i) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        match text {
            Some(t) => Ok(bragd_gamefiles::chess::parse(self.format, &t)),
            None => self.game(i),
        }
    }

    /// The games that `q` lets through, in its order: their indices (from 0). A position is
    /// not looked for: Foreign databases have no position index, so a query naming one has none.
    pub fn query(&self, q: &Query) -> Vec<u32> {
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let names = Strings(&s.strings);
        let Some(file) = &s.rows else { return vec![] };
        let mut rows = |each: &mut dyn FnMut(u32, &Rec)| -> io::Result<()> { table::each(&mut &*file, s.count, |i, r| each(i, r)) };
        table::query(q, s.count, &mut rows, &names, None).unwrap_or_default()
    }

    /// The game at index `i`, as the table shows it.
    pub fn row(&self, i: u32) -> Option<Row> {
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let r = s.rec(i)?;
        Some(table::row(i, &r, self.format, &|id| s.strings.get(id as usize).map_or(String::new(), |n| n.to_string())))
    }

    /// The text of the game at index `i`, read now.
    pub fn text(&self, i: u32) -> io::Result<String> {
        let (offset, len) = {
            let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let r = s.rec(i).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such game"))?;
            (r.offset, r.len)
        };
        if let Some(base) = &self.scid {
            return base.pgn(offset as u32);
        }
        if let Some(pgn) = self.archived() {
            return Ok(text(&Source { path: pgn.to_path_buf(), open: None }.read(offset, len)?).into_owned());
        }
        if let Some(cbh) = &self.cbh {
            return cbh.pgn(offset);
        }
        let bytes = self.source.lock().unwrap_or_else(|e| e.into_inner()).read(offset, len)?;
        // KIF and CSA files are often in Shift_JIS.
        Ok(match self.format {
            Format::Kif | Format::Csa => bragd_gamefiles::shogi::decode(&bytes),
            _ => text(&bytes).into_owned(),
        })
    }

    /// The game at index `i`, read and played out; a `FileTooLarge` error for one too long to
    /// read whole (`short_enough`).
    pub fn game(&self, i: u32) -> io::Result<pgn::Game> {
        self.short_enough(i)?;
        Ok(bragd_gamefiles::chess::parse(self.format, &self.text(i)?))
    }
}

/// The table's names, in memory, sorted and searched as the table shows them.
struct Strings<'a>(&'a [Box<str>]);

impl table::Names for Strings<'_> {
    fn matching(&self, needle: &str) -> Vec<bool> {
        self.0.iter().map(|n| n.to_lowercase().contains(needle)).collect()
    }

    fn ranks(&self) -> Arc<Vec<u32>> {
        // shortcut: case-folded order, not a language's alphabet; upgrade to a collator when the GUI sorts names.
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

/// The pass over the games: their rows (`table::Indexer`), written to the kept table in
/// batches (`kept::Writer`) so the table fills, and the table finished once the pass has read
/// the whole file. A pass stopped (the table closed), cut at a limit or failed leaves no table
/// to open again.
fn index(feed: impl FnOnce(&mut dyn FnMut(&Head) -> bool) -> io::Result<()>, shared: &Mutex<Shared>, format: Format, limits: Limits, mut writer: super::kept::Writer, stop: &AtomicBool) {
    let mut ix = Indexer::new(format);
    let (mut games, mut plies, mut capped) = (0usize, 0usize, false);
    // What the names cost so far: their bytes, twice (the list and the lookup), and the rest.
    let mut names = 0usize;
    let (mut batch, mut fresh): (Vec<Rec>, Vec<Box<str>>) = (vec![], vec![]);
    let mut failed = None;
    let mut flush = |batch: &mut Vec<Rec>, fresh: &mut Vec<Box<str>>, failed: &mut Option<io::Error>| {
        if let Err(e) = writer.push(batch, fresh) {
            failed.get_or_insert(e);
        }
        let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
        s.strings.append(fresh);
        s.count += batch.len() as u32;
        batch.clear();
    };
    let mut last = std::time::Instant::now();
    let res = feed(&mut |h| {
        if games >= limits.games || names >= limits.names || plies.saturating_add(h.plies as usize) > limits.plies {
            capped = true;
            return false;
        }
        games += 1;
        plies += h.plies as usize;
        batch.push(ix.rec(h));
        for (_, n) in ix.take_fresh() {
            names += 2 * n.len() + 64;
            fresh.push(n);
        }
        if batch.len() >= 1 << 16 || (batch.len() >= 4096 && last.elapsed().as_millis() >= 200) {
            flush(&mut batch, &mut fresh, &mut failed);
            last = std::time::Instant::now();
        }
        failed.is_none()
    });
    flush(&mut batch, &mut fresh, &mut failed);
    drop(flush);
    let mut err = match (res, failed) {
        (Err(e), _) | (Ok(()), Some(e)) => Some(e),
        (Ok(()), None) => None,
    };
    // Only a whole file's table is kept: one cut by a limit or a stop is made again next time.
    if err.is_none() && !capped && !stop.load(Ordering::Relaxed) {
        err = writer.finish().err();
    }
    if err.is_some() || capped || stop.load(Ordering::Relaxed) {
        writer.abandon();
    }
    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
    s.done = true;
    s.capped = capped;
    s.error = err.map(|e| e.to_string());
}

/// The most games of one file whose positions `positions` hands over, and the most positions.
pub const POSITION_GAMES: u32 = 100_000;
pub const POSITION_ROWS: usize = 2_000_000;

/// The positions each game of the PGN file at `path` reaches on its main line, as Polyglot keys
/// (`polyglot::key`), each once a game, the start position left out (every game has it):
/// handed to `each` game by game, with the game's index, as the file is read, so a big file
/// never has more than one game in memory. Up to `POSITION_GAMES` games and `POSITION_ROWS`
/// positions; `stop` is asked between games, and true ends it there.
pub fn positions(path: &Path, stop: &dyn Fn() -> bool, mut each: impl FnMut(u32, &[u64])) -> io::Result<()> {
    if super::bases::is_scid(path) {
        // The games as the table lists them (`scan_scid`: deleted ones left out), so a game's
        // index here is its row's, not its place in the SCID index.
        let base = super::bases::scid(path)?;
        let mut games = vec![];
        base.entries(|n, _| {
            games.push(n);
            games.len() < POSITION_GAMES as usize
        })?;
        let mut rows = 0usize;
        for (row, n) in (0u32..).zip(games) {
            if rows >= POSITION_ROWS || stop() {
                break;
            }
            let mut keys = bragd_gamefiles::chess::positions::main_line_keys(&pgn::parse(&base.pgn(n)?));
            keys.truncate(POSITION_ROWS - rows);
            rows += keys.len();
            each(row, &keys);
        }
        return Ok(());
    }
    let (mut n, mut rows) = (0u32, 0usize);
    let mut flush = |game: &str, n: &mut u32, rows: &mut usize| {
        let mut keys = bragd_gamefiles::chess::positions::main_line_keys(&pgn::parse(game));
        keys.truncate(POSITION_ROWS.saturating_sub(*rows));
        *rows += keys.len();
        each(*n, &keys);
        *n += 1;
    };
    if let Some(pgn) = archived_pgn(path).ok().flatten() {
        return positions(&pgn, stop, each);
    }
    if super::bases::is_cbh(path) {
        // The records first, then each game read as PGN: the game's index is its place in the list.
        let (mut records, base) = (vec![], super::bases::Cbh::new(path));
        super::bases::cbh_scan(path, stop, &|_| {}, |record, _| {
            records.push(record);
            records.len() < POSITION_GAMES as usize
        })?;
        for r in records {
            if rows >= POSITION_ROWS || stop() {
                break;
            }
            flush(&base.pgn(r).unwrap_or_else(|_| "*\n".into()), &mut n, &mut rows);
        }
        return Ok(());
    }
    // The games as the table cuts them (`scan`), so a game's index here is its row's.
    let r = BufReader::with_capacity(1 << 16, reader(path, Arc::default(), 1 << 30)?);
    scan(r, &AtomicBool::new(false), Format::Pgn, false, true, |h| {
        if n >= POSITION_GAMES || rows >= POSITION_ROWS || stop() {
            return false;
        }
        flush(&text(&h.text), &mut n, &mut rows);
        true
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bragd_gamefiles::chess::scan::EVENT;
    use bragd_gamefiles::chess::table::Sort;
    use std::io::Write;

    const TWO: &str = "[Event \"Paris\"]\n[White \"Morphy, Paul\"]\n[Black \"Duke Karl\"]\n[Result \"1-0\"]\n[Date \"1858.11.02\"]\n[WhiteElo \"2690\"]\n\n1.e4 e5 2.Nf3 d6 {Philidor} 3.d4 Bg4 (3...exd4) 4.dxe5 1-0\n\n[Event \"London\"]\n[White \"Anderssen, Adolf\"]\n[Black \"Kieseritzky, Lionel\"]\n[Result \"1-0\"]\n[Date \"1851.06.21\"]\n[ECO \"C33\"]\n\n1.e4 e5 2.f4 exf4 {a\n[not a tag] } 3.Bc4 1-0\n";

    #[test]
    fn positions_game_by_game() {
        let d = tempdir::Dir::new();
        let p = d.0.join("two.pgn");
        std::fs::write(&p, TWO).unwrap();
        let mut seen = vec![];
        positions(&p, &|| false, |n, keys| seen.push((n, keys.to_vec()))).unwrap();
        // Stopped: no game at all.
        let mut none = 0;
        positions(&p, &|| true, |_, _| none += 1).unwrap();
        assert_eq!(none, 0);
        assert_eq!(seen.len(), 2);
        // Both start 1.e4 e5: the position after it is in both, the start position in neither.
        let after = |fen: &str| bragd_gamefiles::chess::polyglot::key(&pgn::board(fen).unwrap());
        let e4e5 = after("rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq e6 0 2");
        assert!(seen.iter().all(|(_, k)| k.contains(&e4e5)));
        assert!(seen.iter().all(|(_, k)| !k.contains(&after(pgn::START))));
        // The first game's 4.dxe5 is in it alone; the comment with a [ line does not split a game.
        assert_eq!((seen[0].1.len(), seen[1].1.len()), (7, 5));
    }

    /// A position names a game by its row: positions are read from the games as the
    /// table cuts them, an unclosed comment and a lone Event tag too.
    #[test]
    fn positions_by_the_tables_games() {
        let text = "[Event \"a\"]\n\n1.e4 {never closed\n\n[Event \"b\"]\n\n1.d4 d5 *\n[Event \"x\"]\n[Event \"c\"]\n\n1.c4 $1 e5 *\n";
        let (l, d) = lib(text.as_bytes(), "odd.pgn");
        let mut seen = vec![];
        positions(&d.0.join("odd.pgn"), &|| false, |n, keys| seen.push((n, keys.len()))).unwrap();
        assert_eq!(l.progress().games, 4);
        assert_eq!(seen, [(0, 1), (1, 2), (2, 0), (3, 2)]);
        assert_eq!((l.row(3).unwrap().moves, l.row(3).unwrap().opening.as_str()), (1, "English Opening: King's English Variation"));
    }

    fn lib(text: &[u8], name: &str) -> (Table, tempdir::Dir) {
        let d = tempdir::Dir::new();
        let p = d.0.join(name);
        std::fs::File::create(&p).unwrap().write_all(text).unwrap();
        let l = Table::open(&p).unwrap();
        while !l.progress().done {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        (l, d)
    }

    pub(crate) mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Dir {
                static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let p = std::env::temp_dir().join(format!("bragd-chess-{}-{n}", std::process::id()));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn a_byte_order_mark_is_no_game() {
        let text = format!("\u{feff}{TWO}");
        let mut events = vec![];
        scan(text.as_bytes(), &AtomicBool::new(false), Format::Pgn, true, false, |h| {
            events.push((h.offset, h.tags[EVENT].clone()));
            true
        })
        .unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].0, 3, "the game starts after the mark");
        assert!(!events[0].1.is_empty(), "its Event kept");
    }

    #[test]
    fn a_table_of_games() {
        let (l, _d) = lib(TWO.as_bytes(), "two.pgn");
        assert_eq!(l.progress().games, 2);
        let r = l.row(0).unwrap();
        assert_eq!((r.white.as_str(), r.white_elo, r.result.as_str(), r.date.as_str(), r.moves), ("Morphy, Paul", Some(2690), "1-0", "1858.11.02", 4));
        // The opening by the moves: Philidor (C41); the second by its own ECO code.
        assert_eq!((r.eco.as_str(), r.opening.as_str()), ("C41", "Philidor Defense"));
        let r = l.row(1).unwrap();
        assert_eq!((r.eco.as_str(), r.moves), ("C33", 3));
        assert_eq!(r.opening, "King's Gambit Accepted: Bishop's Gambit");
        // A tag-like line inside a comment is no new game.
        assert!(l.text(1).unwrap().contains("[not a tag]"));
        assert_eq!(l.game(0).unwrap().main_line().len(), 7);
        // Filters and sorting.
        let q = |q: Query| l.query(&q);
        assert_eq!(q(Query { player: "kiesERitz".into(), ..Query::default() }), vec![1]);
        assert_eq!(q(Query { opening: "c4".into(), ..Query::default() }), vec![0]);
        assert_eq!(q(Query { opening: "C".into(), ..Query::default() }), vec![0, 1]);
        assert_eq!(q(Query { opening: "philidor".into(), ..Query::default() }), vec![0]);
        assert_eq!(q(Query { from: Some(1855), ..Query::default() }), vec![0]);
        assert_eq!(q(Query { to: Some(1855), ..Query::default() }), vec![1]);
        assert_eq!(q(Query { elo: Some(2000), ..Query::default() }), Vec::<u32>::new());
        assert_eq!(q(Query { sort: Sort::White, ..Query::default() }), vec![1, 0]);
        assert_eq!(q(Query { sort: Sort::Date, desc: true, ..Query::default() }), vec![0, 1]);
        assert_eq!(q(Query { result: "0-1".into(), ..Query::default() }), Vec::<u32>::new());
    }

    #[test]
    fn packed_files() {
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        gz.write_all(TWO.as_bytes()).unwrap();
        let (l, d) = lib(&gz.finish().unwrap(), "two.pgn.gz");
        assert_eq!(l.progress().games, 2);
        // Read back to front: the unpacker starts again for the earlier one.
        assert!(l.text(1).unwrap().contains("Anderssen"));
        assert!(l.text(0).unwrap().contains("Morphy"));
        drop(d);
    }

    /// A packed file of a few MB can unpack to an endless line: what is kept stays small.
    #[test]
    fn endless_lines_stay_small() {
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        gz.write_all(b"[White \"").unwrap();
        let chunk = vec![b'x'; 1 << 20];
        for _ in 0..20 {
            gz.write_all(&chunk).unwrap();
        }
        gz.write_all(b"\"]\n\n1.e4 ").unwrap();
        for _ in 0..20 {
            gz.write_all(&chunk).unwrap();
        }
        gz.write_all(b" *\n\n[White \"B\"]\n\n1.d4 *\n").unwrap();
        let (l, _d) = lib(&gz.finish().unwrap(), "huge.pgn.gz");
        assert_eq!(l.progress().games, 2);
        assert!(l.row(0).unwrap().white.len() <= pgn::MAX_TAG);
        assert!(l.text(0).unwrap().len() <= MAX_GAME as usize);
        assert_eq!(l.row(1).unwrap().white, "B");
    }

    /// A small packed file of endless tiny games stops at the limits, with what it read.
    #[test]
    fn limits_stop_endless_games() {
        let mut zst = vec![];
        let mut gz = flate2::write::GzEncoder::new(&mut zst, flate2::Compression::fast());
        for i in 0..50_000 {
            write!(gz, "[White \"p{i}\"]\n1.e4 *\n").unwrap();
        }
        gz.finish().unwrap();
        let d = tempdir::Dir::new();
        let p = d.0.join("tiny.pgn.gz");
        std::fs::write(&p, &zst).unwrap();
        let wait = |l: &Table| {
            while !l.progress().done {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            l.progress()
        };
        let full = Limits::default();
        let p1 = wait(&Table::open_with(&p, Limits { games: 1000, ..full }).unwrap());
        assert_eq!((p1.games, p1.capped), (1000, true));
        let p2 = wait(&Table::open_with(&p, Limits { names: 64 * 1024, ..full }).unwrap());
        assert!(p2.capped && p2.games < 1000, "{p2:?}");
        let p4 = wait(&Table::open(&p).unwrap());
        assert_eq!((p4.games, p4.capped), (50_000, false));
    }

    /// A file opened in place unpacks as far as an import may (`knowledge.max_unpack_ratio`),
    /// whatever its size: a bomb stops at the ratio with the games read so far, a raised ratio
    /// reads it whole, and a stop is heard while the blank bytes unpack (set before the read
    /// starts, so no thread can finish first).
    #[test]
    fn an_open_file_stops_at_the_unpacking_ratio() {
        let d = tempdir::Dir::new();
        let p = d.0.join("bomb.pgn.gz");
        let mut games = String::new();
        for i in 0..1000 {
            games.push_str(&format!("[White \"p{i}\"]\n1.e4 *\n"));
        }
        // Gzip members one after another: 70 MB of blank lines from a file of some 100 KB.
        let mut bytes = crate::stream::tests::gz(&games);
        let blank = crate::stream::tests::gz(&"\n".repeat(1 << 20));
        for _ in 0..70 {
            bytes.extend_from_slice(&blank);
        }
        std::fs::write(&p, &bytes).unwrap();
        let wait = |l: &Table| {
            while !l.progress().done {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            l.progress()
        };
        let ratio = bragd_core::config::MAX_UNPACK_RATIO;
        let p1 = wait(&Table::open(&p).unwrap());
        // The last game, whose end the blank lines hold, is not listed.
        assert_eq!(p1.games, 999);
        assert!(p1.error.as_deref().is_some_and(|e| e.contains(&format!("more than {ratio} times"))), "{p1:?}");
        let whole = Limits { ratio: u64::MAX, ..Limits::default() };
        let p3 = wait(&Table::start(&p, whole, Arc::new(AtomicBool::new(true))).unwrap());
        assert_eq!(p3.error.as_deref(), Some("stopped"));
        assert!(p3.read < bytes.len() as u64, "{p3:?}");
        let p2 = wait(&Table::open_with(&p, whole).unwrap());
        assert_eq!((p2.games, p2.error, p2.read), (1000, None, bytes.len() as u64));
    }

    /// A file read whole opens again from its kept table, without a pass: its bytes replaced
    /// by others of the same size and time, it still shows the games it had. One cut at a
    /// limit is read again.
    #[test]
    fn a_file_read_whole_opens_again_without_a_pass() {
        let d = tempdir::Dir::new();
        let p = d.0.join("two.pgn");
        std::fs::write(&p, TWO).unwrap();
        let wait = |l: &Table| {
            while !l.progress().done {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            l.progress()
        };
        let cut = wait(&Table::open_with(&p, Limits { games: 1, ..Limits::default() }).unwrap());
        assert_eq!((cut.games, cut.capped), (1, true));
        let first = Table::open(&p).unwrap();
        assert_eq!(wait(&first).games, 2, "a cut table is not kept");
        let white = first.row(1).unwrap().white;
        let time = std::fs::metadata(&p).unwrap().modified().unwrap();
        // The new bytes get their time under another name, then replace the file in one step:
        // a prune in between (any test's open runs one) must still find the table kept.
        let next = d.0.join("two.pgn.next");
        std::fs::write(&next, " ".repeat(TWO.len())).unwrap();
        std::fs::File::options().write(true).open(&next).unwrap().set_modified(time).unwrap();
        crate::chess::kept::prune(&crate::chess::kept::root().unwrap_or_else(|| std::env::temp_dir().join("bragd-tables")), "", std::time::SystemTime::now());
        std::fs::rename(&next, &p).unwrap();
        let again = Table::open(&p).unwrap();
        let got = again.progress();
        assert_eq!((got.games, got.done, again.row(1).unwrap().white), (2, true, white));
        std::fs::write(&p, "[White \"x\"]\n\n1. e4 *\n").unwrap();
        assert_eq!(wait(&Table::open(&p).unwrap()).games, 1, "a changed file is read again");
    }

    #[test]
    fn whatever_the_bytes() {
        // An unclosed comment ends where the next game's tags begin.
        let (l, _d) = lib(b"[Event \"x\"]\n\n1.e4 { never closed\n\n[Event \"y\"]\n\n1.d4 *\n", "brace.pgn");
        assert_eq!(l.progress().games, 2);
        drop(l);
        for text in [&b""[..], b"\n\n", b"[", b"[Event \"x\"]", b"1.e4", b"\xff\xfe[White \"\xe9\"]\n1.e4 *", b"{ never closed\n[Event \"y\"]\n1.d4"] {
            let (l, _d) = lib(text, "x.pgn");
            for i in 0..l.progress().games as u32 {
                let _ = l.game(i);
            }
        }
        // Latin-1 names come out as text.
        let (l, _d) = lib(b"[White \"Bj\xf6rn\"]\n\n1.e4 *\n", "latin.pgn");
        assert_eq!(l.row(0).unwrap().white, "Björn");
    }

    /// A big file, timed: `BRAGD_CHESS_BIG=/path/to/million.pgn cargo test --release -p
    /// bragd-library big_file -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn big_file() {
        let Ok(p) = std::env::var("BRAGD_CHESS_BIG") else { return };
        let t = std::time::Instant::now();
        let l = Table::open(Path::new(&p)).unwrap();
        let mut first = None;
        while !l.progress().done {
            if first.is_none() && l.progress().games > 0 {
                first = Some(t.elapsed());
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let read = t.elapsed();
        let n = l.progress().games;
        let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmRSS")).unwrap_or("").to_string();
        let time = |q: Query| {
            let t = std::time::Instant::now();
            let ids = l.query(&q);
            (ids.len(), t.elapsed())
        };
        println!("{n} games: first rows after {first:?}, all read in {read:?}; {rss}");
        println!("all: {:?}", time(Query::default()));
        println!("player 'carlsen': {:?}", time(Query { player: "carlsen".into(), ..Query::default() }));
        println!("opening 'gambit' + 1-0 + 1900-1950 + elo 2400: {:?}", time(Query { opening: "gambit".into(), result: "1-0".into(), from: Some(1900), to: Some(1950), elo: Some(2400), ..Query::default() }));
        println!("sort by white: {:?}", time(Query { sort: Sort::White, ..Query::default() }));
        println!("sort by date desc: {:?}", time(Query { sort: Sort::Date, desc: true, ..Query::default() }));
        for i in [0, n as u32 / 2, n as u32 - 1, 10].into_iter().filter(|&i| (i as usize) < n) {
            let t = std::time::Instant::now();
            let g = l.game(i).unwrap();
            println!("game {i}: {} moves, {} nodes, error {:?}, in {:?}", g.main_line().len(), g.nodes.len(), g.error, t.elapsed());
        }
    }

    /// A DhtmlXQ game as the community databases keep it, in brief: a byte order mark, tags on
    /// lines of their own, the pieces from the usual start.
    const DHTML: &str = "\u{feff}[DhtmlXQ]\n[DhtmlXQ_ver]www_vietcotuong_com[/DhtmlXQ_ver]\n[DhtmlXQ_red]布局圣手[/DhtmlXQ_red]\n[DhtmlXQ_black]兰帝[/DhtmlXQ_black]\n[DhtmlXQ_result]红胜[/DhtmlXQ_result]\n[DhtmlXQ_binit]0919293949596979891777062646668600102030405060708012720323436383[/DhtmlXQ_binit]\n[DhtmlXQ_movelist]262563641927[/DhtmlXQ_movelist]\n";

    #[test]
    fn a_dhtml_file_in_the_table() {
        let d = std::env::temp_dir().join(format!("bragd-xqd-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("0001-对兵互进右马局");
        std::fs::write(&p, DHTML).unwrap();
        assert_eq!(super::super::sniff(&p), Some(Format::Pgn));
        assert_eq!(kind(&p), Format::Xiangqi);
        let lib = Table::open(&p).unwrap();
        while !lib.progress().done {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let r = lib.row(0).unwrap();
        assert_eq!((r.white.as_str(), r.black.as_str(), r.moves), ("布局圣手", "兰帝", 2));
        assert_eq!(lib.game(0).unwrap().error, None);
        // A name with a dot that is no file type's ending is sniffed too; a real ending is not.
        for name in ["001-1.古谱的启示", "002.Opening game", "003.a-b", "game.abc", "004.xq2009"] {
            let q = d.join(name);
            std::fs::write(&q, DHTML).unwrap();
            assert_eq!(super::super::sniff(&q), Some(Format::Pgn), "{name}");
        }
        for name in ["game.rs", "game.PNG", "game.json"] {
            let q = d.join(name);
            std::fs::write(&q, DHTML).unwrap();
            assert_eq!(super::super::sniff(&q), None, "{name}");
        }
        assert!(dhtml_name(".hidden") && dhtml_name("G.CHE") && !dhtml_name("x.json"));
        // Any other file with no ending is no game, and a PGN file stays one.
        let other = d.join("README");
        std::fs::write(&other, "[DhtmX").unwrap();
        assert_eq!(super::super::sniff(&other), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A draughts file's rows keep its own results (`2-0`), which the search finds as chess's.
    #[test]
    fn a_draughts_file_in_the_table() {
        let d = std::env::temp_dir().join(format!("bragd-pdn-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("games.pdn");
        std::fs::write(&p, "[Event \"Club\"]\n[White \"Anna\"]\n[Black \"Bram\"]\n[Result \"2-0\"]\n\n1. 32-28 19-23 2. 28x19 14x23 2-0\n\n[GameType \"21\"]\n[White \"Carl\"]\n[Black \"Dora\"]\n[Result \"0-1\"]\n\n1. 11-15 23-19 0-1\n").unwrap();
        let lib = Table::open(&p).unwrap();
        while !lib.progress().done {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!((lib.format, lib.progress().games), (Format::Pdn, 2));
        let r = lib.row(0).unwrap();
        assert_eq!((r.white.as_str(), r.result.as_str(), r.moves, r.eco.as_str(), r.opening.as_str()), ("Anna", "2-0", 2, "", ""));
        assert_eq!(lib.query(&Query { result: "1-0".into(), ..Default::default() }), vec![0]);
        assert_eq!(lib.game(1).unwrap().error, None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
