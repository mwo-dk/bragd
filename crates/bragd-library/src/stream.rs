//! Big downloads read as a stream, game by game: a PGN or PDN file, packed or not (`.gz`,
//! `.zst`, `.bz2`), or the game files inside a zip, unpacked as they are read and never written
//! out whole. The pass is `bragd_gamefiles::chess::scan`'s, so one game's text is held at a time (at most
//! `scan::MAX_GAME` bytes) and one line (`lex::MAX_LINE`), whatever the size of the download:
//! a month of the Lichess database or a year of FICS goes in straight from the packed file.
//! A file that unpacks past `knowledge.max_unpack_ratio` times its size stops (`Cap`).

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use bragd_gamefiles::chess::{Format, scan};

/// `r`, the bytes of a file named `name`, unpacked as they are read when the name says it is
/// packed (`.gz`, `.zst`, `.bz2`).
pub fn unpack<'a>(name: &str, r: impl Read + Send + 'a) -> io::Result<Box<dyn Read + Send + 'a>> {
    let n = name.to_ascii_lowercase();
    Ok(if n.ends_with(".gz") {
        Box::new(flate2::read::MultiGzDecoder::new(r))
    } else if n.ends_with(".zst") {
        Box::new(MultiZstDecoder { src: BufReader::new(r), frame: ruzstd::decoding::FrameDecoder::new(), started: false })
    } else if n.ends_with(".bz2") {
        Box::new(bzip2::read::MultiBzDecoder::new(r))
    } else {
        Box::new(r)
    })
}

/// A zstd stream of any number of frames, read one after another, skippable frames passed
/// over: what `zstd -d` reads, and how a multi-threaded zstd writes Lichess's month files.
struct MultiZstDecoder<R> {
    src: BufReader<R>,
    frame: ruzstd::decoding::FrameDecoder,
    started: bool,
}

impl<R: Read> Read for MultiZstDecoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use ruzstd::decoding::BlockDecodingStrategy;
        use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
        loop {
            if self.frame.can_collect() > 0 {
                return self.frame.read(buf);
            }
            if self.started && !self.frame.is_finished() {
                self.frame.decode_blocks(&mut self.src, BlockDecodingStrategy::UptoBlocks(1)).map_err(io::Error::other)?;
                continue;
            }
            self.started = false;
            if self.src.fill_buf()?.is_empty() {
                return Ok(0);
            }
            match self.frame.reset(&mut self.src) {
                Ok(()) => self.started = true,
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame { length, .. })) => {
                    if io::copy(&mut (&mut self.src).take(length.into()), &mut io::sink())? < u64::from(length) {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                }
                Err(e) => return Err(io::Error::other(e)),
            }
        }
    }
}

/// `name` without the ending that says how it is packed.
pub fn unpacked_name(name: &str) -> &str {
    [".gz", ".zst", ".bz2"].iter().find_map(|e| name.len().checked_sub(e.len()).filter(|&i| name.is_char_boundary(i) && name[i..].eq_ignore_ascii_case(e)).map(|i| &name[..i])).unwrap_or(name)
}

/// Whether a file named `name` is read as a stream: PGN (chess or xiangqi) or PDN, packed or not.
pub fn is_text(name: &str) -> bool {
    let n = unpacked_name(name).to_ascii_lowercase();
    n.ends_with(".pgn") || n.ends_with(".pdn")
}

/// Whether a file named `name` holds games a Library imports: PGN or PDN, packed or not
/// (`is_text`), or an unpacked SGF, KIF, CSA, Senet, Ur, backgammon match (`.mat`) or tafl
/// (`.otg`) file. The one list every importer asks.
pub fn importable(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    is_text(name) || (unpacked_name(name) == name && [".sgf", ".kif", ".kifu", ".csa", ".senet", ".ur", ".mat", ".otg"].iter().any(|e| n.ends_with(e)))
}

pub fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Whether the file at `path` is read as a stream: a game file `is_text` names, or a zip.
pub fn streams(path: &Path) -> bool {
    is_zip(path) || is_text(&path.to_string_lossy())
}

/// What a pass read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub games: u64,
    /// Bytes of text, unpacked.
    pub unpacked: u64,
    /// The most bytes of one game held at once.
    pub peak: usize,
}

impl Stats {
    fn add(&mut self, o: Stats) {
        self.games += o.games;
        self.unpacked += o.unpacked;
        self.peak = self.peak.max(o.peak);
    }
}

/// Bytes a file may unpack to whatever its ratio: the first blocks of a small file of real
/// games can unpack to more than the ratio while its packer warms up.
const FLOOR: u64 = 64 << 20;

/// How far a file may unpack: to `ratio` times the packed bytes read so far, and `floor`
/// bytes at least. Counted over the whole file, every member of a zip together.
#[derive(Clone, Copy)]
struct Cap<'s> {
    ratio: u64,
    floor: u64,
    packed: &'s AtomicU64,
}

/// The file's own bytes read through it, counted where `Cap` sees them.
struct Tally<R> {
    r: R,
    n: Arc<AtomicU64>,
}

impl<R: Read> Read for Tally<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.r.read(buf)?;
        self.n.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl<R: Seek> Seek for Tally<R> {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.r.seek(to)
    }
}

/// Counts what is read through it, and ends the read when `stop` says so or the bytes pass
/// `cap`: a packed stream can unpack to terabytes with no game in it, and games are the only
/// other place a stop is heard.
struct Count<'s, R> {
    r: R,
    n: u64,
    /// Unpacked before this stream: the zip members already read.
    before: u64,
    cap: Cap<'s>,
    stop: &'s dyn Fn() -> bool,
}

impl<R: Read> Read for Count<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if (self.stop)() {
            // Not `Interrupted`, which readers above this one take as "try again".
            return Err(io::Error::other("stopped"));
        }
        let n = self.r.read(buf)?;
        self.n += n as u64;
        let all = self.before + self.n;
        let c = self.cap;
        // A ratio of 0 would call every file a bomb, even one not packed at all.
        if all > c.floor && all > c.ratio.max(1).saturating_mul(c.packed.load(Ordering::Relaxed)) {
            return Err(io::Error::other(format!(
                "unpacks to more than {} times its size, so it is taken for a bomb; if the file is real, raise Settings → Knowledge → Largest unpacking ratio",
                c.ratio
            )));
        }
        Ok(n)
    }
}

/// `r`, the text of a file whose own bytes read so far are `packed`, ended with an error past
/// `ratio` times them or when `stop` says so: the rule `games` keeps, for a file opened in place.
pub(crate) fn capped<'s>(r: impl Read + 's, ratio: u64, packed: &'s AtomicU64, stop: &'s dyn Fn() -> bool) -> impl Read + 's {
    Count { r, n: 0, before: 0, cap: Cap { ratio, floor: FLOOR, packed }, stop }
}

/// The games of `r`, the bytes of a file named `name`, each handed to `each` (whose games they
/// are, the game's text, and whether that text was cut short: `scan::Head::text`) until it says
/// false. `stop` is asked as the bytes come, and a stop
/// ends the read with an error, as do more than `max_ratio` times the bytes of `r` unpacked
/// (past the first 64 MB).
pub fn games(name: &str, r: impl Read + Send, max_ratio: u64, stop: &dyn Fn() -> bool, each: &mut dyn FnMut(Format, &[u8], bool) -> bool) -> io::Result<Stats> {
    let packed = Arc::new(AtomicU64::new(0));
    let cap = Cap { ratio: max_ratio, floor: FLOOR, packed: &packed };
    games_in(name, Tally { r, n: packed.clone() }, cap, 0, stop, each)
}

/// `games` for a zip member, already unpacked as it is read, that takes `packed` bytes in its
/// zip.
pub(crate) fn member_games(name: &str, r: impl Read + Send, packed: u64, max_ratio: u64, stop: &dyn Fn() -> bool, each: &mut dyn FnMut(Format, &[u8], bool) -> bool) -> io::Result<Stats> {
    let packed = AtomicU64::new(packed);
    games_in(name, r, Cap { ratio: max_ratio, floor: FLOOR, packed: &packed }, 0, stop, each)
}

fn games_in(name: &str, r: impl Read + Send, cap: Cap, before: u64, stop: &dyn Fn() -> bool, each: &mut dyn FnMut(Format, &[u8], bool) -> bool) -> io::Result<Stats> {
    let mut buf = BufReader::with_capacity(1 << 16, Count { r: unpack(name, r)?, n: 0, before, cap, stop });
    let format = if unpacked_name(name).to_ascii_lowercase().ends_with(".pdn") {
        Format::Pdn
    } else if bragd_gamefiles::xiangqi::is_xiangqi(buf.fill_buf()?) {
        Format::Xiangqi
    } else {
        Format::Pgn
    };
    let mut stats = Stats::default();
    scan::scan(&mut buf, &AtomicBool::new(false), format, false, true, |h| {
        stats.games += 1;
        stats.peak = stats.peak.max(h.text.len());
        each(format, &h.text, h.text.len() as u64 != h.len)
    })?;
    stats.unpacked = buf.get_ref().n;
    Ok(stats)
}

/// The games of the file at `path` (`streams`), each handed to `each` with the zip member it is
/// in (`""` for a file of its own), as `games` hands them, until it says false. Members of a zip that are not game text
/// are left out. `max_ratio` and `stop` as for `games`, the ratio over the whole file.
pub fn file_games(path: &Path, max_ratio: u64, stop: &dyn Fn() -> bool, each: &mut dyn FnMut(&str, Format, &[u8], bool) -> bool) -> io::Result<Stats> {
    file_games_from(path, max_ratio, FLOOR, stop, each)
}

fn file_games_from(path: &Path, max_ratio: u64, floor: u64, stop: &dyn Fn() -> bool, each: &mut dyn FnMut(&str, Format, &[u8], bool) -> bool) -> io::Result<Stats> {
    let packed = Arc::new(AtomicU64::new(0));
    let cap = Cap { ratio: max_ratio, floor, packed: &packed };
    let file = Tally { r: File::open(path)?, n: packed.clone() };
    if !is_zip(path) {
        return games_in(&path.to_string_lossy(), file, cap, 0, stop, &mut |f, t, cut| each("", f, t, cut));
    }
    let mut zip = zip::ZipArchive::new(file).map_err(io::Error::other)?;
    let mut stats = Stats::default();
    for i in 0..zip.len() {
        let member = zip.by_index(i).map_err(io::Error::other)?;
        let Some(name) = member.enclosed_name().map(|p| p.to_string_lossy().into_owned()) else { continue };
        if !member.is_file() || !is_text(&name) {
            continue;
        }
        let mut go = true;
        stats.add(games_in(&name, member, cap, stats.unpacked, stop, &mut |f, t, cut| {
            go = each(&name, f, t, cut);
            go
        })?);
        if !go {
            break;
        }
    }
    Ok(stats)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// `n` different short games, each with ratings, a time control and a date that change
    /// with its number.
    pub fn many(n: usize) -> String {
        let firsts = ["e4 e5", "d4 d5", "c4 e5", "Nf3 d5", "e4 c5", "d4 Nf6"];
        let mut s = String::new();
        for i in 0..n {
            let speed = ["60+0", "180+2", "600+0", "1800+20", "-"][i % 5];
            let event = if i % 7 == 0 { "Casual Blitz game" } else { "Rated game" };
            s.push_str(&format!(
                "[Event \"{event}\"]\n[White \"w{}\"]\n[Black \"b{}\"]\n[WhiteElo \"{}\"]\n[BlackElo \"{}\"]\n[TimeControl \"{speed}\"]\n[UTCDate \"20{:02}.01.01\"]\n[Result \"1-0\"]\n\n",
                i % 97,
                i % 89,
                1000 + i * 7 % 2000,
                1100 + i * 13 % 1900,
                10 + i % 15
            ));
            // The knight dance's length and the first moves make each game its own.
            s.push_str(&format!("1. {} 2. Nc3 Nc6 {} 1-0\n\n", firsts[i % 6], "3. Nb1 Nb8 4. Nc3 Nc6 ".repeat(i / 6 % 40)));
        }
        s
    }

    pub fn gz(text: &str) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        e.write_all(text.as_bytes()).unwrap();
        e.finish().unwrap()
    }

    pub fn bz2(text: &str) -> Vec<u8> {
        let mut e = bzip2::write::BzEncoder::new(vec![], bzip2::Compression::fast());
        e.write_all(text.as_bytes()).unwrap();
        e.finish().unwrap()
    }

    pub fn zst(text: &str) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(text.as_bytes(), ruzstd::encoding::CompressionLevel::Fastest)
    }

    pub fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, bytes) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    /// 20,000 games from each kind of packed download: every game is read once, the text is
    /// unpacked once from start to end, no more than one game is held at a time, and nothing
    /// is written beside the download.
    #[test]
    fn big_packed_downloads_stream_game_by_game() {
        let d = crate::library::tests::Dir::new("stream");
        let text = many(20_000);
        let biggest = text.split("\n\n[Event").map(str::len).max().unwrap();
        let mid = text.len() / 2 + text[text.len() / 2..].find("[Event").unwrap();
        let files = [
            ("month.pgn.gz", gz(&text)),
            ("month.pgn.zst", zst(&text)),
            ("month.pgn.bz2", bz2(&text)),
            ("month.pgn", text.clone().into_bytes()),
            ("issue.zip", zip_of(&[("a.pgn", &text.as_bytes()[..mid]), ("readme.txt", b"x"), ("b.pgn", &text.as_bytes()[mid..])])),
        ];
        for (name, bytes) in files {
            let p = d.0.join(name);
            std::fs::write(&p, &bytes).unwrap();
            let mut seen = 0u64;
            let mut members = std::collections::BTreeSet::new();
            let s = file_games(&p, 50, &|| false, &mut |m, f, t, _| {
                assert_eq!(f, Format::Pgn);
                assert!(t.starts_with(b"[Event"), "{name}: a game starts at its first tag");
                members.insert(m.to_string());
                seen += 1;
                true
            })
            .unwrap();
            assert_eq!((s.games, seen), (20_000, 20_000), "{name}");
            assert_eq!(s.unpacked, text.len() as u64, "{name}: unpacked once, all of it");
            assert!(s.peak <= biggest + 8 && s.peak < 2000, "{name}: {} bytes held for one game", s.peak);
            if name.ends_with(".zip") {
                assert_eq!(members.into_iter().collect::<Vec<_>>(), ["a.pgn", "b.pgn"]);
            }
            std::fs::remove_file(&p).unwrap();
            assert_eq!(std::fs::read_dir(&d.0).unwrap().count(), 0, "{name}: nothing unpacked to disk");
        }
    }

    /// A bomb of blank blocks stops at the ratio, packed or in a zip; raised, it is read whole;
    /// real games of every packing pass at the default ratio.
    #[test]
    fn a_stream_stops_past_its_unpacking_ratio() {
        let d = crate::library::tests::Dir::new("stream-ratio");
        let blank = "\n".repeat(8 << 20);
        let ratio = bragd_core::config::MAX_UNPACK_RATIO;
        for (name, bytes) in [("blank.pgn.zst", zst(&blank)), ("blank.pgn.gz", gz(&blank)), ("blank.zip", zip_of(&[("a.pgn", blank.as_bytes())]))] {
            let p = d.0.join(name);
            std::fs::write(&p, &bytes).unwrap();
            let e = file_games_from(&p, ratio, 1 << 20, &|| false, &mut |_, _, _, _| true).unwrap_err();
            assert!(e.to_string().contains(&format!("more than {ratio} times")), "{name}: {e}");
            assert_eq!(file_games_from(&p, u64::MAX, 1 << 20, &|| false, &mut |_, _, _, _| true).unwrap().unpacked, blank.len() as u64, "{name}");
        }
        // Games as varied as real ones: players, ratings, dates and moves drawn at random. (The
        // knight dances of `many` pack 50 to 1, far past any real file.)
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        let sans = ["e4", "d4", "Nf3", "c4", "e5", "Nc6", "Bb5", "a6", "Ba4", "Nf6", "O-O", "Be7", "Re1", "b5", "Bb3", "d6", "c3", "h6", "Qe2", "Rd8", "exd5", "Nxe4", "Bxf7+", "Kh1", "g6", "Qxd8", "Rxa1"];
        let mut text = String::new();
        for _ in 0..3000 {
            text.push_str(&format!("[Event \"Rated game\"]\n[White \"p{}\"]\n[Black \"p{}\"]\n[WhiteElo \"{}\"]\n[BlackElo \"{}\"]\n[UTCDate \"2024.{:02}.{:02}\"]\n[Result \"1-0\"]\n\n", next(50_000), next(50_000), 800 + next(2000), 800 + next(2000), 1 + next(12), 1 + next(28)));
            for m in 0..20 + next(60) {
                text.push_str(&format!("{}. {} {{ [%clk 0:0{}:{:02}] }} ", m + 1, sans[next(sans.len() as u64) as usize], next(10), next(60)));
            }
            text.push_str("1-0\n\n");
        }
        for (name, bytes) in [("a.pgn.gz", gz(&text)), ("a.pgn.zst", zst(&text)), ("a.pgn.bz2", bz2(&text)), ("a.zip", zip_of(&[("a.pgn", text.as_bytes())]))] {
            let p = d.0.join(name);
            std::fs::write(&p, &bytes).unwrap();
            assert_eq!(file_games_from(&p, ratio, 64 << 10, &|| false, &mut |_, _, _, _| true).unwrap().games, 3000, "{name}: {} bytes packed", bytes.len());
        }
    }

    /// A Lichess month file: a skippable frame first, then many frames, each read in turn.
    #[test]
    fn a_zst_of_a_skippable_frame_and_many_frames_imports_every_game() {
        let d = crate::library::tests::Dir::new("stream-frames");
        let text = many(200);
        let mid = text.len() / 2 + text[text.len() / 2..].find("[Event").unwrap();
        let mut bytes = [0x184D_2A50u32.to_le_bytes(), 4u32.to_le_bytes(), *b"skip"].concat();
        bytes.extend(zst(&text[..mid]));
        bytes.extend(zst(&text[mid..]));
        let mut out = String::new();
        unpack("a.pgn.zst", &bytes[..]).unwrap().read_to_string(&mut out).unwrap();
        assert!(out == text, "every frame unpacked, the skippable one left out");
        let p = d.0.join("month.pgn.zst");
        std::fs::write(&p, &bytes).unwrap();
        assert_eq!(file_games(&p, 50, &|| false, &mut |_, _, _, _| true).unwrap().games, 200);
        // Cut inside the skippable frame or inside a frame, it is an error, not a short read.
        for cut in [6, bytes.len() - 3] {
            assert!(unpack("a.pgn.zst", &bytes[..cut]).and_then(|mut r| r.read_to_end(&mut vec![])).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn a_stream_stops_when_asked_and_knows_its_names() {
        let d = crate::library::tests::Dir::new("stream-stop");
        let p = d.0.join("a.pgn.bz2");
        std::fs::write(&p, bz2(&many(50))).unwrap();
        let mut n = 0;
        let s = file_games(&p, 50, &|| false, &mut |_, _, _, _| {
            n += 1;
            n < 10
        })
        .unwrap();
        assert_eq!((n, s.games), (10, 10));
        // A stream with no game in it (a bomb of blank lines) still hears a stop.
        let blank = d.0.join("blank.pgn.bz2");
        std::fs::write(&blank, bz2(&"\n".repeat(1 << 20))).unwrap();
        let asked = std::cell::Cell::new(0);
        let e = file_games(&blank, 50, &|| {
            asked.set(asked.get() + 1);
            asked.get() > 3
        }, &mut |_, _, _, _| true)
        .unwrap_err();
        assert_eq!((e.to_string().as_str(), asked.get()), ("stopped", 4));
        assert!(is_text("x.PGN.BZ2") && is_text("a.pdn.gz") && !is_text("a.sgf") && !is_text("a.bz2"));
        assert_eq!(unpacked_name("Lichess.pgn.ZST"), "Lichess.pgn");
        assert!(streams(Path::new("/a/twic1600g.ZIP")) && !streams(Path::new("a.si4")));
    }

    #[test]
    fn one_list_of_importable_names() {
        for yes in ["twic1600.pgn", "a.pgn.zst", "A.PDN.GZ", "x.SGF", "g.kif", "g.KIFU", "g.csa", "m.pdn.bz2", "club.senet", "a.UR", "m.mat", "g.otg"] {
            assert!(importable(yes), "{yes}");
        }
        for no in ["readme.txt", "a.zip", "a.sgf.gz", "a.kifu.zst", "a.bz2", "a.si4", "pgn", "a.tour", "a.ur.gz"] {
            assert!(!importable(no), "{no}");
        }
    }
}
