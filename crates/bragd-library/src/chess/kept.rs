//! A games table kept in the cache (`<cache>/bragd/chess/tables`), so a database of any size
//! opens with only its names in memory, and opens again at once. One folder a database, named
//! by a hash of its path, size and time, holding:
//!
//! - `rows`: each game's `table::ROW` bytes (`Rec::put`), in the file's order;
//! - `names`: `MAGIC`, the version byte, then each name as a little-endian `u32` length and its
//!   UTF-8 bytes, then `u32::MAX` and the number of rows (`u32`). Written last, so a folder
//!   whose `names` has no end holds no whole table. Only a pass that read the whole file writes
//!   one: a file cut at a limit is read again each time;
//! - `source`: the database's path, so `prune` can tell a table whose database changed or went.
//!
//! A pass writes `rows.part-…` and `names.part-…` of its own and renames them when it is done,
//! so a crash or a second window reading the same database never leaves a table that looks
//! whole. A table of an older version is made again; one of a newer Bragd is left as it is,
//! and the database is read without keeping its table. `prune` removes tables whose database
//! changed or went, those not opened for 30 days, the parts of a pass that ended a day ago or
//! more, and the oldest past 4 GB in all.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use bragd_gamefiles::chess::table::{ROW, Rec};

const MAGIC: &[u8; 7] = b"BRGAMES";
/// The format's version: one more when `rows` or `names` change.
pub const VERSION: u8 = 2;
/// The most the tables may take together; the oldest go first past it.
pub const MAX_BYTES: u64 = 4 << 30;
/// A table not opened for this long goes.
pub const MAX_AGE: Duration = Duration::from_secs(30 * 86_400);
/// The parts of a pass that ended without its rename go after this.
const PART_AGE: Duration = Duration::from_secs(86_400);

/// The folder of the kept tables.
pub fn root() -> Option<PathBuf> {
    Some(bragd_core::dirs::app_cache()?.join("chess/tables"))
}

/// A table opened from the cache, or one to write.
pub(crate) enum Opened {
    Whole { rows: File, count: u32, names: Vec<Box<str>> },
    Fresh(Writer),
}

/// The pass's own files, written as it goes.
pub(crate) struct Writer {
    dir: PathBuf,
    tag: String,
    rows: File,
    names: File,
    count: u32,
    /// The folder holds a table of a newer Bragd: the pass's files go at the end, not over it.
    newer: bool,
}

/// The name of the table of the database at `path`: its path, size and time, hashed (FNV-1a).
fn key(path: &Path) -> io::Result<String> {
    let m = std::fs::metadata(path)?;
    let time = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let path = std::path::absolute(path)?;
    for b in path.as_os_str().as_encoded_bytes().iter().chain(&m.len().to_le_bytes()).chain(&time.to_le_bytes()) {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    Ok(format!("{h:016x}"))
}

/// The table of the database at `path` in `root`: whole from an earlier pass, or a writer for
/// this one. Prunes the others first.
pub(crate) fn open(root: &Path, path: &Path) -> io::Result<Opened> {
    let key = key(path)?;
    let dir = root.join(&key);
    prune(root, &key, SystemTime::now());
    if let (Ok(rows), Ok(names)) = (File::open(dir.join("rows")), File::open(dir.join("names")))
        && let Some((count, list)) = whole(&rows, &names)?
    {
        // Opened now: `prune` counts its age from here.
        let _ = File::options().write(true).open(dir.join("names")).and_then(|f| f.set_modified(SystemTime::now()));
        return Ok(Opened::Whole { rows, count, names: list });
    }
    let newer = File::open(dir.join("names")).is_ok_and(|mut f| {
        let mut head = [0; 8];
        f.read_exact(&mut head).is_ok() && head.starts_with(MAGIC) && head[7] > VERSION
    });
    std::fs::create_dir_all(&dir)?;
    if !newer {
        std::fs::write(dir.join("source"), std::path::absolute(path)?.as_os_str().as_encoded_bytes())?;
    }
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tag = format!("part-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let rows = File::options().read(true).write(true).create_new(true).open(dir.join(format!("rows.{tag}")))?;
    let mut names = File::options().write(true).create_new(true).open(dir.join(format!("names.{tag}")))?;
    names.write_all(MAGIC)?;
    names.write_all(&[VERSION])?;
    Ok(Opened::Fresh(Writer { dir, tag, rows, names, count: 0, newer }))
}

impl Writer {
    /// A second handle on the rows written, to read them while the pass writes on.
    pub(crate) fn reader(&self) -> io::Result<File> {
        File::open(self.dir.join(format!("rows.{}", self.tag)))
    }

    /// Writes `recs` after the rows so far, and `names` after the names so far.
    pub(crate) fn push(&mut self, recs: &[Rec], names: &[Box<str>]) -> io::Result<()> {
        let mut b = Vec::with_capacity(recs.len() * ROW);
        for r in recs {
            let mut row = [0; ROW];
            r.put(&mut row);
            b.extend_from_slice(&row);
        }
        self.rows.seek(SeekFrom::Start(u64::from(self.count) * ROW as u64))?;
        self.rows.write_all(&b)?;
        self.count += recs.len() as u32;
        b.clear();
        for n in names {
            b.extend_from_slice(&(n.len() as u32).to_le_bytes());
            b.extend_from_slice(n.as_bytes());
        }
        self.names.write_all(&b)
    }

    /// The pass is done: the end of the names, then both files under their own names, `names`
    /// last. Over a newer Bragd's table they go instead, as in `abandon`.
    pub(crate) fn finish(&mut self) -> io::Result<()> {
        if self.newer {
            self.remove();
            return Ok(());
        }
        let mut end = u32::MAX.to_le_bytes().to_vec();
        end.extend_from_slice(&self.count.to_le_bytes());
        self.names.write_all(&end)?;
        self.rows.sync_all()?;
        self.names.sync_all()?;
        std::fs::rename(self.dir.join(format!("rows.{}", self.tag)), self.dir.join("rows"))?;
        std::fs::rename(self.dir.join(format!("names.{}", self.tag)), self.dir.join("names"))
    }

    /// The pass stopped or failed: its files go. A table on screen keeps reading the rows it
    /// has open.
    pub(crate) fn abandon(self) {
        self.remove();
    }

    fn remove(&self) {
        for f in ["rows", "names"] {
            let _ = std::fs::remove_file(self.dir.join(format!("{f}.{}", self.tag)));
        }
    }
}

/// The number of rows and the names, when `names` and `rows` hold a whole table of this version.
fn whole(rows: &File, mut names: &File) -> io::Result<Option<(u32, Vec<Box<str>>)>> {
    let mut b = vec![];
    names.read_to_end(&mut b)?;
    let Some(mut rest) = b.strip_prefix(MAGIC.as_slice()).and_then(|r| r.strip_prefix(&[VERSION])) else { return Ok(None) };
    let mut out = vec![];
    while let Some((len, r)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len);
        if len == u32::MAX {
            let Ok(count) = <[u8; 4]>::try_from(r) else { return Ok(None) };
            let count = u32::from_le_bytes(count);
            let fits = rows.metadata()?.len() == u64::from(count) * ROW as u64;
            return Ok(fits.then_some((count, out)));
        }
        let Some((s, r)) = r.split_at_checked(len as usize) else { return Ok(None) };
        let Ok(s) = std::str::from_utf8(s) else { return Ok(None) };
        out.push(s.into());
        rest = r;
    }
    Ok(None)
}

/// Bytes in `dir`'s files.
fn size(dir: &Path) -> u64 {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

/// When a file was last changed; the start of time when it cannot be read.
fn changed(p: &Path) -> SystemTime {
    std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Removes, of the tables in `root` other than `keep`: those whose database changed or went
/// (their `source` hashes to another name, or is gone), those not opened since `MAX_AGE`
/// before `now`, a pass's parts older than `PART_AGE`, then the oldest until the rest take
/// `MAX_BYTES` or less. A table still on screen goes on reading the files it has open.
pub fn prune(root: &Path, keep: &str, now: SystemTime) {
    let Ok(dirs) = std::fs::read_dir(root) else { return };
    let mut left = vec![];
    for d in dirs.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for part in std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()) {
            if part.extension().is_some_and(|e| e.to_string_lossy().starts_with("part-")) && now.duration_since(changed(&part)).unwrap_or_default() > PART_AGE {
                let _ = std::fs::remove_file(&part);
            }
        }
        if name == keep {
            continue;
        }
        // shortcut: the path is read back as the system's bytes; a Windows path with an unpaired surrogate reads as another and its table goes.
        let source = std::fs::read(d.join("source")).ok().map(|b| PathBuf::from(String::from_utf8_lossy(&b).into_owned()));
        let moved = source.is_none_or(|s| key(&s).ok().as_deref() != Some(name.as_str()));
        // A table cut short keeps no names: its folder's own time, or another open takes it while it is made again.
        let used = if d.join("names").exists() { changed(&d.join("names")) } else { changed(&d) };
        let idle = !d.join("names").exists() && d.read_dir().is_ok_and(|mut r| r.next().is_none());
        if moved || idle || now.duration_since(used).unwrap_or_default() > MAX_AGE {
            // A pass under way keeps its parts: only a whole table, or nothing, goes.
            if !d.read_dir().into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x.to_string_lossy().starts_with("part-"))) {
                let _ = std::fs::remove_dir_all(&d);
                continue;
            }
        }
        left.push((used, size(&d), d));
    }
    left.sort();
    let mut total: u64 = left.iter().map(|(_, n, _)| n).sum::<u64>() + size(&root.join(keep));
    for (_, n, d) in left {
        if total <= MAX_BYTES {
            break;
        }
        if std::fs::remove_dir_all(&d).is_ok() {
            total -= n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(i: u64) -> Rec {
        Rec { offset: i * 100, len: 99, white: 0, black: 1, ..Default::default() }
    }

    /// A pass's table is whole only once it is finished; then it opens without a pass, with its
    /// names and rows; a table of an older version is made again, one of a newer left as it is.
    #[test]
    fn a_table_is_whole_once_finished_and_opens_again() {
        let d = crate::chess::games::tests::tempdir::Dir::new();
        let (root, db) = (d.0.join("tables"), d.0.join("a.pgn"));
        std::fs::write(&db, "[White \"a\"]\n\n1. e4 *\n").unwrap();
        let Opened::Fresh(mut w) = open(&root, &db).unwrap() else { panic!("a first open has no table") };
        w.push(&[rec(0), rec(1)], &["a".into(), "b".into()]).unwrap();
        w.push(&[rec(2)], &[]).unwrap();
        let Opened::Fresh(other) = open(&root, &db).unwrap() else { panic!("an unfinished pass is no table") };
        other.abandon();
        w.finish().unwrap();
        let Opened::Whole { rows, count, names } = open(&root, &db).unwrap() else { panic!("finished") };
        assert_eq!((count, names), (3, vec!["a".into(), "b".into()]));
        assert_eq!(bragd_gamefiles::chess::table::get(&mut &rows, 2, count).unwrap(), Some(rec(2)));
        let dir = root.join(key(&db).unwrap());
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("part-")), "no parts left");

        // A newer Bragd's table: the database is read again, but its table is left as it was.
        let mut b = std::fs::read(dir.join("names")).unwrap();
        let rows_before = std::fs::read(dir.join("rows")).unwrap();
        b[7] = VERSION + 1;
        std::fs::write(dir.join("names"), &b).unwrap();
        let Opened::Fresh(mut w) = open(&root, &db).unwrap() else { panic!("a newer version") };
        w.push(&[rec(5)], &["c".into()]).unwrap();
        w.finish().unwrap();
        assert_eq!((std::fs::read(dir.join("names")).unwrap(), std::fs::read(dir.join("rows")).unwrap()), (b.clone(), rows_before), "a newer table is left as it is");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("part-")), "no parts left");

        // An older version, or names cut short: made again.
        b[7] = VERSION - 1;
        std::fs::write(dir.join("names"), &b).unwrap();
        let Opened::Fresh(mut w) = open(&root, &db).unwrap() else { panic!("an older version") };
        w.push(&[rec(0)], &["a".into()]).unwrap();
        w.finish().unwrap();
        assert!(matches!(open(&root, &db).unwrap(), Opened::Whole { count: 1, .. }), "an older version is made again");
        let mut b = std::fs::read(dir.join("names")).unwrap();
        b.pop();
        std::fs::write(dir.join("names"), &b).unwrap();
        assert!(matches!(open(&root, &db).unwrap(), Opened::Fresh(_)), "cut short");
    }

    /// The files of a kept table, byte by byte: a change to them needs a new `VERSION`.
    #[test]
    fn the_kept_table_keeps_its_format() {
        let d = crate::chess::games::tests::tempdir::Dir::new();
        let (root, db) = (d.0.join("tables"), d.0.join("a.pgn"));
        std::fs::write(&db, "x").unwrap();
        let Opened::Fresh(mut w) = open(&root, &db).unwrap() else { panic!() };
        let r = Rec { offset: 1, len: 2, white: 3, black: 4, event: 5, opening: u32::MAX, date: 18_581_102, result_name: u32::MAX, white_elo: 2690, black_elo: 0, eco: 333, plies: 7, result: 1, site: 6 };
        w.push(&[r], &["Morphy, Paul".into(), "Duke Karl".into()]).unwrap();
        w.finish().unwrap();
        let dir = root.join(key(&db).unwrap());
        let hex = |f: &str| std::fs::read(dir.join(f)).unwrap().iter().map(|b| format!("{b:02x}")).collect::<String>();
        let shape = format!("rows {}\nnames {}\n", hex("rows"), hex("names"));
        bragd_core::format::snapshot("games-table", i64::from(VERSION), "shape.txt", &shape);
    }

    /// A table a limit cut short leaves its folder without names; another open's prune keeps
    /// it, so the next open of the same database can make it again.
    #[test]
    fn prune_keeps_a_table_cut_short() {
        let d = crate::chess::games::tests::tempdir::Dir::new();
        let (root, db) = (d.0.join("tables"), d.0.join("a.pgn"));
        std::fs::write(&db, "x").unwrap();
        let Opened::Fresh(w) = open(&root, &db).unwrap() else { panic!() };
        w.abandon();
        prune(&root, "other", SystemTime::now());
        assert!(root.join(key(&db).unwrap()).exists());
    }

    /// Prune removes a table whose database changed or went and one not opened for a month,
    /// keeps the table being opened and a pass under way, and keeps the rest under the cap.
    #[test]
    fn prune_removes_changed_gone_and_old_tables() {
        let d = crate::chess::games::tests::tempdir::Dir::new();
        let root = d.0.join("tables");
        let made = |name: &str| {
            let db = d.0.join(name);
            std::fs::write(&db, name).unwrap();
            let Opened::Fresh(mut w) = open(&root, &db).unwrap() else { panic!() };
            w.finish().unwrap();
            (db.clone(), root.join(key(&db).unwrap()))
        };
        let (changed_db, changed_dir) = made("changed.pgn");
        let (gone_db, gone_dir) = made("gone.pgn");
        let (_, old_dir) = made("old.pgn");
        let (_, kept_dir) = made("kept.pgn");
        std::fs::write(&changed_db, "longer than before").unwrap();
        std::fs::remove_file(&gone_db).unwrap();
        let later = SystemTime::now() + MAX_AGE / 2;
        File::options().write(true).open(old_dir.join("names")).unwrap().set_modified(SystemTime::now() - MAX_AGE).unwrap();
        prune(&root, "none", later);
        assert!(!changed_dir.exists() && !gone_dir.exists() && !old_dir.exists());
        assert!(kept_dir.exists());
        // A month on, the one being opened stays.
        let kept = kept_dir.file_name().unwrap().to_string_lossy().into_owned();
        prune(&root, &kept, SystemTime::now() + MAX_AGE * 2);
        assert!(kept_dir.exists());
    }
}
