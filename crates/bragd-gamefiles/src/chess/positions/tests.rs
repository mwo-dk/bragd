use super::*;
use std::io::Cursor;
use std::sync::Arc;

fn rnd(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *seed
}

fn fen_after(moves: &[&str]) -> String {
    let mut b = Position::starting();
    for m in moves {
        b = b.make_move(pgn::san_move(&b, m).unwrap());
    }
    pgn::fen(&b)
}

#[test]
fn entries_back_as_they_went_each_once() {
    let mut seed = 7u64;
    let mut all: Vec<Entry> = (0..20_000)
        .map(|i| {
            let k = if i % 3 == 0 { 42 } else { rnd(&mut seed) };
            entry(k, (rnd(&mut seed) >> 40) as u32, rnd(&mut seed) as u16)
        })
        .collect();
    all.extend_from_within(..500);
    all.sort_unstable();
    let mut w = Writer::new(vec![]);
    for &e in &all {
        w.push(e).unwrap();
    }
    let (bytes, blocks, n) = w.finish().unwrap();
    all.dedup();
    assert_eq!(n as usize, all.len());
    assert_eq!(blocks.len(), all.len().div_ceil(BLOCK));
    let (mut r, mut buf, mut block, mut back) = (&bytes[..], vec![], vec![], vec![]);
    while read_block(&mut r, &mut buf, &mut block).unwrap() {
        back.extend_from_slice(&block);
    }
    assert_eq!(back, all);
    // Smaller than the 14 bytes an entry has in full.
    assert!(bytes.len() < all.len() * 14, "{} bytes", bytes.len());
    // Out of order: refused, not written wrong.
    let mut w = Writer::new(vec![]);
    w.push(entry(2, 0, 0)).unwrap();
    assert!(w.push(entry(1, 0, 0)).is_err());
}

/// A position is the same however the moves came to it, but only with the same side to move,
/// castling rights and en passant capture.
#[test]
fn transpositions_meet_and_side_castling_en_passant_part() {
    let k = |fen: &str| Chess.key(&Chess.start(Some(fen)).unwrap());
    assert_eq!(k(&fen_after(&["Nf3", "d5", "d4"])), k(&fen_after(&["d4", "d5", "Nf3"])));
    let w = "r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1";
    assert_ne!(k(w), k(&w.replace(" w ", " b ")));
    assert_ne!(k(w), k(&w.replace("KQkq", "Kkq")));
    // e2-e4 with a black pawn on d4: the capture en passant can be made, a position of its own;
    // without a pawn beside it, the same position as with no en passant square.
    let ep = "4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1";
    assert_ne!(k(ep), k(&ep.replace(" e3 ", " - ")));
    let none = "4k3/8/8/8/p3P3/8/8/4K3 b - e3 0 1";
    assert_eq!(k(none), k(&none.replace(" e3 ", " - ")));
}

/// The stored move codes: squares a1 = 0, castling as the king going to its rook's square, the
/// promotion piece above; each shown again as SAN, UCI and the position after it.
#[test]
fn move_codes_as_stored_and_shown() {
    let fen = "r3k3/6P1/8/8/8/8/8/R3K2R w KQq - 0 1";
    let mut seen = vec![];
    walk(&Chess, &format!("[FEN \"{fen}\"]\n\n1. O-O O-O-O 2. g8=N *"), usize::MAX, |key, code| seen.push((key, code)));
    let (e1, h1, a8, e8, g7, g8) = (4u16, 7, 56, 60, 54, 62);
    let codes: Vec<u16> = seen.iter().map(|s| s.1).collect();
    assert_eq!(codes, [e1 | h1 << 6, BLACK | e8 | a8 << 6, g7 | g8 << 6 | 1 << 12, BLACK | END]);
    let b = Chess.start(Some(fen)).unwrap();
    let (san, uci, after) = Chess.shown(&b, codes[0]).unwrap();
    assert_eq!((san.as_str(), uci.as_str()), ("O-O", "e1g1"));
    assert_eq!(Chess.key(&Chess.start(Some(&after)).unwrap()), seen[1].0);
    // A code no legal move has: nothing.
    assert!(Chess.shown(&b, e1 | 20 << 6).is_none());
    // Stopped at a depth: the moves before it, then where it stopped.
    let mut two = vec![];
    walk(&Chess, "1. e4 e5 2. Nf3 *", plies(1), |_, c| two.push(c));
    assert_eq!(two.len(), 3);
    assert_eq!(two[2], END);
}

/// A xiangqi position's key is the hash of its board and side to move, as `FORM` 1 has it.
#[test]
fn xiangqi_keys_by_their_fen() {
    let start = Xiangqi.start(None).unwrap();
    let fen = "rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR w";
    assert_eq!(start.1, fen);
    let h = blake3::hash(fen.as_bytes());
    assert_eq!(Xiangqi.key(&start), u64::from_le_bytes(h.as_bytes()[..8].try_into().unwrap()));
    let mut seen = vec![];
    walk(&Xiangqi, "1. h2e2 h9g7 *", usize::MAX, |key, code| seen.push((key, code)));
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0], (Xiangqi.key(&start), 70 | 67 << 7));
    assert_eq!(seen[1].1 & BLACK, BLACK);
    let (san, _, after) = Xiangqi.shown(&start, seen[0].1).unwrap();
    assert_eq!((san.as_str(), Xiangqi.key(&Xiangqi.start(Some(&after)).unwrap())), ("h2e2", seen[1].0));
    assert_eq!(key_of(super::super::Format::Xiangqi, fen), Some(seen[0].0));
}

/// Random games of 16 half-moves each: their move texts.
fn random_lines(n: usize, mut seed: u64) -> Vec<String> {
    (0..n)
        .map(|_| {
            let mut b = Position::starting();
            let mut sans = vec![];
            for _ in 0..16 {
                let ms: Vec<Move> = b.legal_moves().into_iter().collect();
                if ms.is_empty() {
                    break;
                }
                let m = ms[(rnd(&mut seed) >> 33) as usize % ms.len()];
                sans.push(pgn::san(&b, m));
                b = b.make_move(m);
            }
            sans.join(" ")
        })
        .collect()
}

/// Runs and an output in memory.
struct Mem {
    runs: Vec<Vec<u8>>,
    out: Arc<Mutex<Vec<u8>>>,
}

struct At(Arc<Mutex<Vec<u8>>>, usize);

impl Write for At {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let mut v = self.0.lock().unwrap();
        if v.len() < self.1 + b.len() {
            v.resize(self.1 + b.len(), 0);
        }
        v[self.1..self.1 + b.len()].copy_from_slice(b);
        self.1 += b.len();
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Files for Mem {
    type R = Cursor<Vec<u8>>;
    type W = At;
    fn run(&self, run: usize, at: u64, end: u64) -> io::Result<Self::R> {
        let r = &self.runs[run];
        Ok(Cursor::new(r[(at as usize).min(r.len())..(end as usize).min(r.len())].to_vec()))
    }
    fn size(&self, size: u64) -> io::Result<()> {
        self.out.lock().unwrap().resize(size as usize, 0);
        Ok(())
    }
    fn at(&self, at: u64) -> io::Result<At> {
        Ok(At(self.out.clone(), at as usize))
    }
}

/// Sorted runs written as a build writes them, and their blocks.
fn runs_of(lists: Vec<Vec<Entry>>) -> (Mem, Vec<Vec<(u64, u64)>>) {
    let (mut runs, mut blocks) = (vec![], vec![]);
    for mut es in lists {
        es.sort_unstable();
        let mut w = Writer::new(vec![]);
        for e in es {
            w.push(e).unwrap();
        }
        let (bytes, b, _) = w.finish().unwrap();
        runs.push(bytes);
        blocks.push(b);
    }
    (Mem { runs, out: Arc::default() }, blocks)
}

/// The runs merged in `ranges` ranges on `threads`: the output and what the merges read.
fn merged_in(m: &Mem, blocks: &[Vec<(u64, u64)>], ranges: usize, threads: usize) -> (Vec<u8>, Vec<(u64, u64)>, u64) {
    m.out.lock().unwrap().clear();
    let work = Work::default();
    let (_, b, _) = merge_to(blocks, ranges, threads, m, &work, |_| Ok(()), |_, _| Ok(())).unwrap();
    (m.out.lock().unwrap().clone(), b, work.merged.load(Ordering::Relaxed))
}

/// Merged in ranges of positions on several threads, the output is byte for byte one writer's,
/// also when a block goes over many ranges and a run is given twice; each entry is read twice
/// (counted, then written) and at most a block a run more at each range's ends.
#[test]
fn a_merge_in_ranges_is_the_merge_whole() {
    let mut seed = 3u64;
    let lists: Vec<Vec<Entry>> = (0..4)
        .map(|_| {
            (0..20_000)
                .map(|_| {
                    // Some positions common, so they go over blocks and runs.
                    let k = if rnd(&mut seed).is_multiple_of(4) { rnd(&mut seed) % 16 } else { rnd(&mut seed) };
                    entry(k, (rnd(&mut seed) >> 40) as u32, rnd(&mut seed) as u16)
                })
                .collect()
        })
        .collect();
    let mut twice = lists.clone();
    twice.push(lists[0].clone());
    for lists in [lists, twice] {
        let (m, blocks) = runs_of(lists);
        let mut w = Writer::new(vec![]);
        let streams = m.runs.iter().map(|r| Stream::new(&r[..])).collect();
        merge(streams, &Work::default(), |e| w.push(e)).unwrap();
        let (one, one_blocks, entries) = w.finish().unwrap();
        let all: u64 = blocks.iter().map(|_| 20_000u64).sum();
        for (ranges, threads) in [(1, 1), (3, 2), (8, 4), (64, 3)] {
            let (bytes, b, read) = merged_in(&m, &blocks, ranges, threads);
            assert!(bytes == one, "{ranges} ranges: {} bytes, {} whole", bytes.len(), one.len());
            assert_eq!(b, one_blocks);
            assert!(read <= 2 * (all + 2 * ranges as u64 * blocks.len() as u64 * BLOCK as u64), "{read} read of {entries}");
        }
    }
}

/// A stop asked during a merge ends it, as stopped.
#[test]
fn a_merge_stops() {
    let (m, blocks) = runs_of(vec![(0..20_000).map(|i| entry(i, 0, 0)).collect()]);
    let work = Work::default();
    work.stop.store(true, Ordering::Relaxed);
    let e = merge_to(&blocks, 2, 2, &m, &work, |_| Ok(()), |_, _| Ok(())).err().unwrap();
    assert_eq!(e.kind(), io::ErrorKind::Interrupted);
}

fn game(white: &str, black: &str, welo: u16, belo: u16, year: u32, result: &str, moves: &str) -> String {
    format!("[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{result}\"]\n[Date \"{year}.01.01\"]\n[WhiteElo \"{welo}\"]\n[BlackElo \"{belo}\"]\n\n{moves} {result}\n\n")
}

/// The files of an index of `texts` at `depth`, made as a build makes them: the rows, and the
/// postings, tree and blocks, merged in `ranges` ranges.
fn built(texts: &[String], depth: u32, ranges: usize) -> (Vec<Rec>, Vec<Box<str>>, [Vec<u8>; 3]) {
    let file = texts.concat();
    let mut ix = super::super::table::Indexer::new(super::super::Format::Pgn);
    let mut recs = vec![];
    let mut games = vec![];
    super::super::scan::scan(file.as_bytes(), &AtomicBool::new(false), super::super::Format::Pgn, false, true, |h| {
        recs.push(ix.rec(h));
        games.push(super::super::scan::text(&h.text).into_owned());
        true
    })
    .unwrap();
    let names = ix.take_fresh().into_iter().map(|n| n.1).collect();
    // Runs of a few games each.
    let lists: Vec<Vec<Entry>> = games
        .chunks(7)
        .enumerate()
        .map(|(c, chunk)| {
            let mut es = vec![];
            for (i, t) in chunk.iter().enumerate() {
                let g = (c * 7 + i) as u32;
                walk(&Chess, t, plies(depth), |k, code| es.push(entry(k, g, code)));
            }
            es
        })
        .collect();
    let (m, blocks) = runs_of(lists);
    let info: Vec<Info> = recs.iter().map(Info::of).collect();
    let at = |g: u32| info.get(g as usize).copied();
    let (parts, b, _) = merge_to(&blocks, ranges, 2, &m, &Work::default(), |_| Ok(TreePart::new(vec![])), |p, e| p.push(e, &at)).unwrap();
    let tree: Vec<u8> = parts.into_iter().flat_map(|p| p.finish().unwrap()).collect();
    let blocks: Vec<u8> = b.iter().flat_map(|(k, at)| [k.to_le_bytes(), at.to_le_bytes()]).flatten().collect();
    let postings = m.out.lock().unwrap().clone();
    (recs, names, [postings, tree, blocks])
}

fn opened(files: &[Vec<u8>; 3]) -> Index {
    Index::open(&files[2], Box::new(Cursor::new(files[0].clone())), Box::new(Cursor::new(files[1].clone()))).unwrap()
}

/// The tree counts each move by the side making it, from `tree` for a common position and from
/// the rows for a rarer one, the same either way; a look costs a few reads.
#[test]
fn the_tree_counts_each_move_by_the_side_making_it() {
    let mut texts = vec![];
    for i in 0..40 {
        texts.push(game(&format!("W{i}"), "Black", 2000 + i, 1500, 1990 + i as u32, if i % 2 == 0 { "1-0" } else { "1/2-1/2" }, "1. e4 e5 2. Nf3"));
    }
    texts.push(game("Tal", "Petrosian", 2700, 2600, 1960, "0-1", "1. d4 d5"));
    texts.push(game("Tal", "Spassky", 2600, 2690, 1970, "1-0", "1. d4 Nf6"));
    let (recs, names, files) = built(&texts, 30, 3);
    let idx = opened(&files);
    let rec = |g: u32| recs.get(g as usize).copied();
    let name = |id: u32| names.get(id as usize).map_or(String::new(), |n| n.to_string());
    let t = tree(&Chess, &idx, pgn::START, 30, &rec, &name).unwrap();
    assert_eq!(t.games, 42);
    assert_eq!(t.moves.iter().map(|m| (m.san.as_str(), m.games)).collect::<Vec<_>>(), [("e4", 40), ("d4", 2)]);
    let e4 = &t.moves[0];
    assert_eq!((e4.white, e4.draws, e4.black, e4.first, e4.last), (50, 50, 0, Some(1990), Some(2029)));
    assert_eq!(e4.best, Some(("W39".to_string(), 2039)));
    assert!(!files[1].is_empty(), "the start position's tree is kept");
    // A rarer position, counted from the rows: Black's moves, by Black's Elos.
    let d4 = fen_after(&["d4"]);
    let reads = idx.reads();
    let t = tree(&Chess, &idx, &d4, 30, &rec, &name).unwrap();
    assert!(idx.reads() - reads <= 12, "{} reads", idx.reads() - reads);
    assert_eq!(t.moves.iter().map(|m| (m.san.as_str(), m.black, m.elo)).collect::<Vec<_>>(), [("Nf6", 0, Some(2690)), ("d5", 100, Some(2600))]);
    assert_eq!(t.moves[0].best, Some(("Spassky".to_string(), 2690)));
    assert_eq!(idx.reaching(Chess.key(&pgn::board(&d4).unwrap())).unwrap(), [40, 41]);
    // Without the rows (a stale index): the moves and games, not their results.
    let t = tree(&Chess, &idx, &d4, 30, &|_| None, &name).unwrap();
    assert_eq!((t.games, t.moves[0].white, t.moves[0].best.clone()), (2, 0, None));
    // Past the depth: reached, no moves.
    let (_, _, shallow) = built(&texts, 1, 1);
    let t = tree(&Chess, &opened(&shallow), &fen_after(&["e4", "e5"]), 1, &rec, &name).unwrap();
    assert_eq!((t.games, t.moves.len()), (40, 0));
}

/// An index made in ranges is the one made whole; and its form is the one `FORM` names: the
/// files of a few games are kept, so a change to them fails here until `FORM` moves on.
/// `BRAGD_WRITE_FIXTURES=1` writes them again.
#[test]
fn the_index_form_is_kept() {
    let mut texts: Vec<String> = random_lines(120, 11).iter().map(|l| game("a", "b", 2000, 2100, 1990, "1-0", l)).collect();
    for _ in 0..HOT {
        texts.push(game("c", "d", 2200, 2300, 2001, "0-1", "1. e4 c5 2. Nf3 d6"));
    }
    let whole = built(&texts, 0, 1).2;
    // Many blocks, so the ranges split them.
    let mut more: Vec<String> = random_lines(800, 12).iter().map(|l| game("e", "f", 1800, 1900, 1980, "1/2-1/2", l)).collect();
    more.extend_from_slice(&texts);
    let more_whole = built(&more, 0, 1).2;
    assert!(more_whole[2].len() >= 3 * 16, "{} blocks", more_whole[2].len() / 16);
    for ranges in [2, 5, 64] {
        assert!(built(&more, 0, ranges).2 == more_whole, "{ranges} ranges");
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/chess/positions/form-{FORM}"));
    let names = ["postings", "tree", "blocks"];
    if std::env::var_os("BRAGD_WRITE_FIXTURES").is_some() {
        std::fs::create_dir_all(&dir).unwrap();
        for (n, f) in names.iter().zip(&whole) {
            std::fs::write(dir.join(n), f).unwrap();
        }
    }
    for (n, f) in names.iter().zip(&whole) {
        let kept = std::fs::read(dir.join(n)).unwrap_or_else(|_| panic!("{} missing: write it with BRAGD_WRITE_FIXTURES=1", dir.join(n).display()));
        assert!(&kept == f, "{n} is not the form {FORM} kept: raise FORM, and write the fixture again");
    }
}

/// Damaged files are an error, never a panic.
#[test]
fn whatever_the_bytes() {
    let mut seed = 5u64;
    for n in 0..300usize {
        let bytes: Vec<u8> = (0..n * 3).map(|_| rnd(&mut seed) as u8).collect();
        let mut s = Stream::new(&bytes[..]);
        while let Ok(Some(_)) = s.next_entry() {}
        let blocks: Vec<u8> = bytes.iter().copied().take(n / 16 * 16).collect();
        if let Ok(idx) = Index::open(&blocks, Box::new(Cursor::new(bytes.clone())), Box::new(Cursor::new(bytes.clone()))) {
            let _ = idx.sums(rnd(&mut seed), &|_| None);
            let _ = idx.reaching(0);
        }
    }
}

/// A page of a common position's games from far in: by a binary search on the blocks' first
/// entries, the same games as going through from the start, for fewer reads.
#[test]
fn a_later_page_seeks_to_its_block() {
    let texts: Vec<String> = (0..20_000).map(|i| game(&format!("W{i}"), "B", 2000, 2000, 2000, "1-0", "1. e4 e5")).collect();
    let (_, _, files) = built(&texts, 2, 2);
    let idx = opened(&files);
    let key = key_of(super::super::Format::Pgn, &fen_after(&["e4"])).unwrap();
    let mut all = vec![];
    idx.entries(key, |g, _| {
        all.push(g);
        true
    })
    .unwrap();
    assert_eq!(all.len(), 20_000);
    let whole = idx.reads();
    let mut page = vec![];
    idx.entries_from(key, 19_000, |g, _| {
        page.push(g);
        page.len() < 50
    })
    .unwrap();
    assert_eq!(page, all[19_000..19_050]);
    let paged = idx.reads() - whole;
    assert!(whole >= 5 && paged <= 4, "{whole} reads through, {paged} to the page");
}
