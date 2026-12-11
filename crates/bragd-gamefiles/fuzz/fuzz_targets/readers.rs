// Every reader of the crate, on bytes in memory: the first byte picks which.
#![no_main]
use std::io::{self, Cursor};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bragd_gamefiles::chess::{self, Format, cbh, cbv, pgn, polyglot, positions, scan, scid, table};
use bragd_gamefiles::{Files, Source, backgammon, bridge, draughts, go, senet, shogi, tafl, ur, xiangqi};
use libfuzzer_sys::fuzz_target;

const FORMATS: [Format; 10] = [Format::Pgn, Format::Pdn, Format::Xiangqi, Format::Kif, Format::Csa, Format::Pbn, Format::Senet, Format::Ur, Format::Backgammon, Format::Tafl];

/// The bytes cut in three, each a file of a database by its ending.
fn files(data: &[u8], endings: [&'static str; 3]) -> Box<Files> {
    let (a, rest) = data.split_at(data.len() / 3);
    let (b, c) = rest.split_at(rest.len() / 2);
    let parts: Vec<(&'static str, Vec<u8>)> = endings.into_iter().zip([a.to_vec(), b.to_vec(), c.to_vec()]).collect();
    Box::new(move |ending| match parts.iter().find(|p| p.0 == ending) {
        Some(p) => Ok(Box::new(Cursor::new(p.1.clone())) as Box<dyn Source>),
        None => Err(io::ErrorKind::NotFound.into()),
    })
}

fuzz_target!(|data: &[u8]| {
    let Some((&pick, rest)) = data.split_first() else { return };
    let text = String::from_utf8_lossy(rest);
    let stop = AtomicBool::new(false);
    match pick % 17 {
        0 => {
            let g = pgn::parse(&text);
            let _ = g.main_line();
            let _ = positions::main_line_keys(&g);
            let _ = chess::positions(&text);
            let _ = pgn::board(&text);
            let _ = chess::squares(&text);
        }
        1 => {
            let format = FORMATS[rest.first().copied().unwrap_or(0) as usize % FORMATS.len()];
            let mut ix = table::Indexer::new(format);
            let _ = scan::scan(rest, &stop, format, true, false, |h| {
                let r = ix.rec(h);
                let _ = table::row(0, &r, format, &|_| String::new());
                let _ = chess::parse(format, &scan::text(&h.text));
                true
            });
            let _ = scan::scan(rest, &stop, format, false, true, |_| true);
        }
        2 => {
            if let Ok(mut b) = polyglot::Book::new(Cursor::new(rest.to_vec())) {
                let _ = b.sane();
                let _ = b.moves(&pgn::board(pgn::START).expect("the start position"));
            }
        }
        3 => {
            // The pick's top bit: SCID 5, else 4 (the index's own first byte is its magic's).
            let v5 = pick & 0x80 != 0;
            let endings = if v5 { ["si5", "sn5", "sg5"] } else { ["si4", "sn4", "sg4"] };
            if let Ok(base) = scid::Base::open(files(rest, endings), v5) {
                let mut n = 0;
                let _ = base.entries(|i, _| {
                    let _ = base.pgn(i);
                    n += 1;
                    n < 64
                });
            }
        }
        4 => {
            let f = files(rest, ["cbh", "cbg", "cba"]);
            let mut n = 0;
            let _ = cbh::scan(&f, &|| false, &|_| {}, |_| {
                n += 1;
                n < 64
            });
            for r in 0..4 {
                let _ = cbh::pgn(&f, r);
            }
        }
        5 => {
            let mut c = Cursor::new(rest.to_vec());
            if let Ok(plan) = cbv::plan(&mut c) {
                for (_, m) in plan.members.iter().take(8) {
                    let _ = cbv::unpack(&mut c, m, io::sink(), &|| false, &mut |_| {});
                }
            }
        }
        6 => {
            let g = go::parse(rest);
            let _ = g.keys();
            let bytes: Arc<[u8]> = rest.into();
            if let Ok(c) = go::Collection::open(Arc::new(move || Ok(Box::new(Cursor::new(bytes.clone())) as Box<dyn Source>))) {
                c.wait_up_to(8, std::time::Duration::from_secs(5));
                let _ = c.game(0);
            }
        }
        7 => {
            let t = shogi::decode(rest);
            let _ = shogi::parse(&t, Format::Kif);
            let _ = shogi::parse(&t, Format::Csa);
        }
        8 => {
            let _ = xiangqi::parse(&text);
            let _ = xiangqi::parse(&xiangqi::dhtml_to_pgn(&text));
        }
        9 => drop(draughts::parse(&text)),
        10 => {
            let g = bridge::parse(&text);
            let _ = bridge::summary(&g);
        }
        13 => {
            let g = senet::parse(&text);
            assert_eq!(senet::parse(&senet::write(&g)).turns, g.turns, "a game written is read back");
        }
        14 => {
            let g = ur::parse(&text);
            assert_eq!(ur::parse(&ur::write(&g)).turns, g.turns, "a game written is read back");
        }
        15 => {
            let m = backgammon::parse(&text);
            let _ = backgammon::is_sgf(rest);
            for g in &m.games {
                assert!(g.actions.len() <= backgammon::MAX_ACTIONS && g.offset + g.len <= text.len());
            }
        }
        16 => {
            let g = tafl::parse(&text);
            let _ = g.result();
        }
        12 => {
            // Rows as any file may hold them, shown and queried.
            let recs: Vec<table::Rec> = rest.as_chunks::<{ table::ROW }>().0.iter().map(table::Rec::get).collect();
            for (i, r) in recs.iter().enumerate() {
                let _ = table::row(i as u32, r, FORMATS[i % FORMATS.len()], &|_| String::new());
            }
            struct NoNames;
            impl table::Names for NoNames {
                fn matching(&self, _: &str) -> Vec<bool> {
                    vec![true; 4]
                }
                fn ranks(&self) -> Arc<Vec<u32>> {
                    Arc::new(vec![3, 1, 0, 2])
                }
            }
            let mut rows = |each: &mut dyn FnMut(u32, &table::Rec)| -> io::Result<()> {
                for (i, r) in recs.iter().enumerate() {
                    each(i as u32, r);
                }
                Ok(())
            };
            for sort in table::Sort::ALL {
                let q = table::Query { opening: "b1".into(), player: "x".into(), sort, ..table::Query::default() };
                let _ = table::query(&q, recs.len() as u32, &mut rows, &NoNames, None);
            }
        }
        _ => {
            let (blocks, rest) = rest.split_at(rest.len() / 3 / 16 * 16);
            let (postings, tree) = rest.split_at(rest.len() / 2);
            let mut s = positions::Stream::new(postings);
            let mut n = 0;
            while let Ok(Some(_)) = s.next_entry() {
                n += 1;
                if n > 100_000 {
                    break;
                }
            }
            if let Ok(idx) = positions::Index::open(blocks, Box::new(Cursor::new(postings.to_vec())), Box::new(Cursor::new(tree.to_vec()))) {
                let k = positions::key_of(Format::Pgn, pgn::START).unwrap_or(0);
                let _ = positions::tree(&positions::Chess, &idx, pgn::START, 0, &|_| None, &|_| String::new());
                let _ = idx.reaching(k);
            }
        }
    }
});

