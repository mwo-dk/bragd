//! A Tournament written out: FIDE's report file (TRF-2026), PGN, standings and crosstable as
//! one static HTML page, the pairings of a Round for a second screen or the printer, and a
//! `.bragd-tournament` bundle holding all of them, which reads back into a Club.
//!
//! The Danish Chess Union publishes no file format for rating reports: organisers type the
//! results into its web system (turnering.skak.dk), which takes PGN per Round. So there is no
//! DSU export beyond the PGN.

use std::io::{Read, Write};
use std::path::Path;

use bragd_core::t;
use pairing::Colour;
use pairing::trf::{self, Trf, TrfGame, TrfNational, TrfPlayer};

use crate::club::{Error, Result};
use crate::lists::National;
use crate::tournament::{Outcome, Slot, Tournament, half_text};

/// A bundle's extension.
pub const EXT: &str = "bragd-tournament";
/// The most a bundle's `tournament.json` may unpack to: a Tournament of thousands of players
/// is a few megabytes.
const MAX_JSON: u64 = 64 << 20;

/// Start numbers, from 1: the numbers the pairing gave the players.
fn numbers(t: &Tournament) -> Vec<u32> {
    let mut n = vec![0; t.players.len()];
    for (k, p) in t.start_order().into_iter().enumerate() {
        n[p] = k as u32 + 1;
    }
    n
}

/// The Tournament as a FIDE Tournament Report File, with TRF-2026's national rating records
/// when `national` (from [`crate::lists::national`], one entry per player) finds any.
pub fn trf(t: &Tournament, national: Option<&National>) -> String {
    let n = numbers(t);
    let standings = t.standings();
    let rank = |p: usize| standings.iter().find(|s| s.player == p).map_or(0, |s| s.rank);
    let (slots, points) = (t.slots(), t.points());
    let mut players: Vec<TrfPlayer> = (0..t.players.len())
        .map(|p| {
            let pl = &t.players[p];
            let rounds = slots[p]
                .iter()
                .map(|&s| {
                    let colour = |white: bool| Some(if white { Colour::White } else { Colour::Black });
                    match s {
                        Slot::Played { opponent, white, points } => TrfGame { opponent: Some(n[opponent]), colour: colour(white), result: ['0', '=', '1'][points as usize] },
                        Slot::Forfeit { opponent, white, points } => TrfGame { opponent: Some(n[opponent]), colour: colour(white), result: if points == 2 { '+' } else { '-' } },
                        Slot::Pending { opponent, white } => TrfGame { opponent: Some(n[opponent]), colour: colour(white), result: ' ' },
                        Slot::PairingBye => TrfGame { opponent: None, colour: None, result: 'U' },
                        Slot::HalfBye => TrfGame { opponent: None, colour: None, result: 'H' },
                        Slot::Absent => TrfGame { opponent: None, colour: None, result: 'Z' },
                    }
                })
                .collect();
            TrfPlayer {
                start_rank: n[p],
                sex: ' ',
                title: pl.title.clone(),
                name: pl.name.clone(),
                rating: pl.rating,
                federation: pl.federation.clone(),
                fide_id: pl.fide_id.clone(),
                born: String::new(),
                points: points[p],
                rank: rank(p),
                rounds,
            }
        })
        .collect();
    players.sort_by_key(|p| p.start_rank);
    // A number longer than TRF's 11 columns cannot be written whole, so it is left out.
    let mut nrs = vec![];
    if let Some(nat) = national {
        for (p, found) in nat.players.iter().enumerate() {
            if let (Some((number, rating)), Some(&start_rank)) = (found.as_ref().filter(|(number, _)| number.len() <= 11), n.get(p)) {
                nrs.push(TrfNational { federation: nat.federation.into(), start_rank, rating: *rating, number: number.clone() });
            }
        }
    }
    nrs.sort_by_key(|r| r.start_rank);
    let report = Trf {
        name: t.name.clone(),
        city: t.place.clone(),
        federation: String::new(),
        start: t.date.replace('-', "/"),
        end: String::new(),
        arbiter: t.arbiter.clone(),
        // Bragd seeds by the rating each player was registered with, which is neither
        // necessarily FIDE's nor the national one.
        rank_method: if nrs.is_empty() { String::new() } else { format!("{} OTHER", nrs[0].federation) },
        kind: t.system.trf().into(),
        tiebreaks: t.tiebreaks.iter().map(|tb| tb.code().replace('-', "/")).collect::<Vec<_>>().join(","),
        rounds: Some(t.rounds),
        initial_colour: Some(if t.white_first { Colour::White } else { Colour::Black }),
        players,
        national: nrs,
    };
    trf::write(&report)
}

fn pgn_text(s: &str) -> String {
    // A line break would end the tag and start a line of the reader's choosing.
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"")
}

/// The games played over the board, one PGN game each, with no moves: the Round and board,
/// the players, their ratings and the result. Forfeits are not games and are left out.
pub fn pgn(t: &Tournament) -> String {
    let mut out = String::new();
    for (r, round) in t.played.iter().enumerate() {
        for (b, g) in round.games.iter().enumerate() {
            let result = match g.result {
                Some(o) if !o.played() => continue,
                Some(Outcome::White) => "1-0",
                Some(Outcome::Black) => "0-1",
                Some(_) => "1/2-1/2",
                None => "*",
            };
            let (w, k) = (&t.players[g.white], &t.players[g.black]);
            let mut tags = vec![
                ("Event", t.name.clone()),
                ("Site", if t.place.is_empty() { "?".into() } else { t.place.clone() }),
                ("Date", if t.date.is_empty() { "????.??.??".into() } else { t.date.replace('-', ".") }),
                ("Round", format!("{}.{}", r + 1, b + 1)),
                ("White", w.name.clone()),
                ("Black", k.name.clone()),
                ("Result", result.into()),
            ];
            for (tag, p) in [("WhiteElo", w), ("BlackElo", k)] {
                if p.rating > 0 {
                    tags.push((tag, p.rating.to_string()));
                }
            }
            for (tag, p) in [("WhiteFideId", w), ("BlackFideId", k)] {
                if !p.fide_id.is_empty() {
                    tags.push((tag, p.fide_id.clone()));
                }
            }
            // Any Family's Tournament: what was played, and go's handicap.
            if t.variant != "chess" {
                tags.push(("Variant", t.variant.clone()));
            }
            if g.handicap > 0 {
                tags.push(("Handicap", g.handicap.to_string()));
            }
            for (tag, v) in tags {
                out.push_str(&format!("[{tag} \"{}\"]\n", pgn_text(&v)));
            }
            out.push_str(&format!("\n{result}\n\n"));
        }
    }
    out
}

/// Text made safe to put in HTML.
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

const STYLE: &str = "body{font-family:system-ui,sans-serif;margin:1.5rem;color:#111;background:#fff}\
table{border-collapse:collapse;margin:0 0 2rem}th,td{border:1px solid #bbb;padding:.25rem .5rem;text-align:start}\
td.n{text-align:end;font-variant-numeric:tabular-nums}caption{text-align:start;font-weight:bold;padding:.5rem 0}\
h1{margin:0 0 .25rem}p.meta{margin:0 0 1.5rem;color:#444}\
.big table{font-size:2rem;width:100%}.big h1{font-size:2.5rem}button.print{font-size:1rem;padding:.4rem 1rem;margin-bottom:1rem}\
@media print{body{margin:0}button.print{display:none}}";

fn page(t: &Tournament, class: &str, title: &str, body: &str) -> String {
    let lang = bragd_core::i18n::language();
    let dir = if bragd_core::i18n::is_rtl(lang) { "rtl" } else { "ltr" };
    let mut meta: Vec<String> = [&t.date, &t.place, &t.arbiter].iter().filter(|s| !s.is_empty()).map(|s| esc(s)).collect();
    meta.push(esc(&t!(t.system.key())));
    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\" dir=\"{dir}\"><head><meta charset=\"utf-8\"><title>{}</title><style>{STYLE}</style></head>\n<body class=\"{class}\"><h1>{}</h1><p class=\"meta\">{}</p>\n{body}</body></html>\n",
        esc(title),
        esc(title),
        meta.join(" · ")
    )
}

/// The standings, with every tiebreak, and the crosstable.
pub fn standings_html(t: &Tournament) -> String {
    let rows = t.standings();
    let n = numbers(t);
    let mut h = format!(
        "<table><caption>{}</caption><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th>",
        esc(&t!("tournaments.standings")),
        esc(&t!("tournaments.rank")),
        esc(&t!("tournaments.number")),
        esc(&t!("tournaments.player")),
        esc(&t!("clubs.rating")),
        esc(&t!("tournaments.points"))
    );
    for tb in &t.tiebreaks {
        h.push_str(&format!("<th title=\"{}\">{}</th>", esc(&t!(&tb.key())), tb.code()));
    }
    h.push_str("</tr></thead><tbody>");
    for s in &rows {
        let p = &t.players[s.player];
        h.push_str(&format!(
            "<tr><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td>",
            s.rank,
            n[s.player],
            if p.title.is_empty() { String::new() } else { format!("{} ", esc(&p.title)) },
            esc(&p.name),
            if p.rating > 0 { p.rating.to_string() } else { String::new() },
            s.points_text(t.system)
        ));
        for v in &s.tiebreaks {
            h.push_str(&format!("<td class=\"n\">{}</td>", trim(*v)));
        }
        h.push_str("</tr>");
    }
    h.push_str("</tbody></table>\n");
    // The crosstable: one row per player in standings order, one cell per Round, each giving
    // the opponent's number (places can be shared), the colour and the result.
    h.push_str(&format!(
        "<table><caption>{}</caption><thead><tr><th>{}</th><th>{}</th><th>{}</th>",
        esc(&t!("tournaments.crosstable")),
        esc(&t!("tournaments.rank")),
        esc(&t!("tournaments.number")),
        esc(&t!("tournaments.player"))
    ));
    for r in 1..=t.played.len() {
        h.push_str(&format!("<th>{r}</th>"));
    }
    h.push_str(&format!("<th>{}</th></tr></thead><tbody>", esc(&t!("tournaments.points"))));
    let slots = t.slots();
    for s in &rows {
        h.push_str(&format!("<tr><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}</td>", s.rank, n[s.player], esc(&t.players[s.player].name)));
        for &slot in &slots[s.player] {
            let c = |w: bool| if w { "w" } else { "b" };
            let cell = match slot {
                Slot::Played { opponent, white, points } => format!("{}{}{}", n[opponent], c(white), ["0", "½", "1"][points as usize]),
                Slot::Forfeit { opponent, white, points } => format!("{}{}{}", n[opponent], c(white), if points == 2 { "+" } else { "−" }),
                Slot::Pending { opponent, white } => format!("{}{}", n[opponent], c(white)),
                Slot::PairingBye => format!("{} 1", esc(&t!("tournaments.bye"))),
                Slot::HalfBye => format!("{} ½", esc(&t!("tournaments.bye"))),
                Slot::Absent => "–".into(),
            };
            h.push_str(&format!("<td>{cell}</td>"));
        }
        h.push_str(&format!("<td class=\"n\">{}</td></tr>", s.points_text(t.system)));
    }
    h.push_str("</tbody></table>\n");
    h.push_str(&rounds_html(t, 0..t.played.len()));
    page(t, "", &t.name, &h)
}

/// A tiebreak value without trailing zeros: `12.5`, `9.25`, `2120`.
fn trim(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn rounds_html(t: &Tournament, rounds: std::ops::Range<usize>) -> String {
    let mut h = String::new();
    let slots = t.slots();
    for r in rounds {
        let round = &t.played[r];
        h.push_str(&format!(
            "<table><caption>{}</caption><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
            esc(&t!("tournaments.round_n", "n" => r + 1)),
            esc(&t!("tournaments.board")),
            esc(&t!("tournaments.white")),
            esc(&t!("tournaments.points")),
            esc(&t!("tournaments.result")),
            esc(&t!("tournaments.black")),
            esc(&t!("tournaments.points"))
        ));
        for (b, g) in round.games.iter().enumerate() {
            let (w, k) = (&t.players[g.white], &t.players[g.black]);
            let before = |p: usize| half_text(slots.get(p).map_or(0, |s| s[..r].iter().map(|x| x.points()).sum()));
            h.push_str(&format!(
                "<tr><td class=\"n\">{}</td><td>{}</td><td class=\"n\">{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td></tr>",
                b + 1,
                esc(&w.name),
                before(g.white),
                g.result.map_or("", Outcome::text),
                esc(&k.name),
                before(g.black)
            ));
        }
        for (p, what) in round.bye.iter().map(|&p| (p, "1")).chain(round.half.iter().map(|&p| (p, "½"))) {
            h.push_str(&format!("<tr><td></td><td>{}</td><td></td><td>{} {what}</td><td></td><td></td></tr>", esc(&t.players[p].name), esc(&t!("tournaments.bye"))));
        }
        for p in t.through(r) {
            h.push_str(&format!("<tr><td></td><td>{}</td><td></td><td>{}</td><td></td><td></td></tr>", esc(&t.players[p].name), esc(&t!("tournaments.through"))));
        }
        h.push_str("</tbody></table>\n");
    }
    h
}

/// The pairings of Round `round` (from 0) in large type, for a second screen or the printer.
pub fn pairings_html(t: &Tournament, round: usize) -> String {
    let round = round.min(t.played.len().saturating_sub(1));
    let mut body = format!("<button class=\"print\" onclick=\"print()\">{}</button>\n", esc(&t!("tournaments.print")));
    if !t.played.is_empty() {
        body.push_str(&rounds_html(t, round..round + 1));
    }
    page(t, "big", &t.name, &body)
}

/// The format of a bundle's `tournament.json`, a Tournament as JSON. A Club keeps its
/// Tournaments in the same form, under the Club file's own version.
pub const FORMAT: bragd_core::format::Json = bragd_core::format::Json { file: "tournament.json", migrations: &[] };

/// Writes the bundle: `tournament.json` (what reads back), `tournament.trf`, `games.pgn` and
/// `standings.html`. `national` is as for [`trf`].
pub fn bundle(t: &Tournament, national: Option<&National>, path: &Path) -> Result<()> {
    let mut v = serde_json::to_value(t).map_err(|e| Error::Io(e.to_string()))?;
    FORMAT.stamp(&mut v);
    let json = serde_json::to_vec_pretty(&v).map_err(|e| Error::Io(e.to_string()))?;
    bragd_core::fs::replace_with(path, false, |f| {
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in [("tournament.json", json.as_slice()), ("tournament.trf", trf(t, national).as_bytes()), ("games.pgn", pgn(t).as_bytes()), ("standings.html", standings_html(t).as_bytes())] {
            z.start_file(name, opts).map_err(std::io::Error::other)?;
            z.write_all(bytes)?;
        }
        z.finish().map_err(std::io::Error::other)?;
        Ok(())
    })?;
    Ok(())
}

/// The Tournament in a bundle.
pub fn read_bundle(path: &Path) -> Result<Tournament> {
    let f = std::fs::File::open(path)?;
    let bad = || Error::Invalid("tournaments.error.bundle");
    let mut z = zip::ZipArchive::new(f).map_err(|_| bad())?;
    let entry = z.by_name("tournament.json").map_err(|_| bad())?;
    let mut json = Vec::new();
    entry.take(MAX_JSON + 1).read_to_end(&mut json)?;
    if json.len() as u64 > MAX_JSON {
        return Err(bad());
    }
    let mut v: serde_json::Value = serde_json::from_slice(&json).map_err(|_| bad())?;
    FORMAT.upgrade(&mut v).map_err(|e| Error::Io(e.to_string()))?;
    let t: Tournament = serde_json::from_value(v).map_err(|_| bad())?;
    t.sound().then_some(t).ok_or_else(bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tournament::{Player, Status, System};

    fn played() -> Tournament {
        let mut t = Tournament::new("Club <Championship>", System::Dutch { baku: false }, 3, "2026-11-05").unwrap();
        t.place = "Aarhus".into();
        for (n, r, id) in [("Anna \"A\"", 2100, "1401234"), ("Bo", 1900, ""), ("Carl", 2000, "")] {
            let p = t.register(Player { name: n.into(), rating: r, fide_id: id.into(), ..Player::default() }).unwrap();
            t.set_status("Mette", p, Status::Here).unwrap();
        }
        t.pair_next().unwrap();
        t.set_result("Mette", 0, 0, Some(Outcome::Draw), "").unwrap();
        t.pair_next().unwrap();
        t.set_result("Mette", 1, 0, Some(Outcome::WhiteForfeit), "").unwrap();
        t
    }

    #[test]
    fn start_numbers_follow_the_seeding_under_baku_acceleration() {
        let mut t = Tournament::new("T", System::Dutch { baku: true }, 7, "").unwrap();
        // Registered weakest first, so registration order is the reverse of the seeding.
        for (k, r) in [1700, 1800, 1900, 2000, 2100, 2200, 2300, 2400].into_iter().enumerate() {
            let p = t.register(Player { name: format!("P{k}"), rating: r, ..Player::default() }).unwrap();
            t.set_status("Mette", p, Status::Here).unwrap();
        }
        t.pair_next().unwrap();
        assert_eq!(t.seeds.len(), 4, "GA holds only the top half");
        assert_eq!(numbers(&t), [8, 7, 6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn the_trf_reads_back_with_scores_ranks_and_byes() {
        let t = played();
        let back = trf::parse(&trf(&t, None)).unwrap();
        assert_eq!((back.name.as_str(), back.start.as_str(), back.city.as_str(), back.rounds), ("Club <Championship>", "2026/11/05", "Aarhus", Some(3)));
        assert_eq!(back.tiebreaks, "BH/C2,BH/C1,BH");
        let anna = &back.players[0];
        assert_eq!((anna.start_rank, anna.rating, anna.fide_id.as_str()), (1, 2100, "1401234"));
        assert_eq!(anna.rounds[0].result, '=');
        // Bo, number 3, had the bye in Round 1.
        assert_eq!((back.players[2].name.as_str(), back.players[2].rounds[0].result), ("Bo", 'U'));
        let total: u32 = back.players.iter().map(|p| p.points).sum();
        assert_eq!(total, t.points().iter().sum::<u32>());
    }

    #[test]
    fn the_trf_holds_the_national_ratings_found_by_start_number() {
        let t = played();
        // Players in registration order: Anna (2100, start 1), Bo (1900, start 3), Carl (2000, start 2).
        let nat = National { federation: "DEN", players: vec![Some(("41027".into(), 2215)), None, Some(("107733".into(), 0))] };
        let text = trf(&t, Some(&nat));
        let back = trf::parse(&text).unwrap();
        assert_eq!(back.rank_method, "DEN OTHER");
        let got: Vec<_> = back.national.iter().map(|r| (r.start_rank, r.rating, r.number.as_str())).collect();
        assert_eq!(got, [(1, 2215, "41027"), (2, 0, "107733")]);
        // No national ratings found: neither record 172 nor any national line.
        let none = trf(&t, Some(&National { federation: "DEN", players: vec![None, None, None] }));
        assert!(!none.contains("172 ") && !none.contains("\nDEN "), "{none}");
        assert_eq!(none, trf(&t, None));
    }

    #[test]
    fn pgn_holds_the_games_played_and_leaves_out_forfeits() {
        let p = pgn(&played());
        assert_eq!(p.matches("[Event ").count(), 1, "{p}");
        assert!(p.contains("[White \"Anna \\\"A\\\"\"]"), "{p}");
        assert!(p.contains("[Result \"1/2-1/2\"]\n") && p.contains("\n\n1/2-1/2\n"));
        assert!(p.contains("[Date \"2026.11.05\"]") && p.contains("[WhiteFideId \"1401234\"]"));
        assert!(!p.contains("[Variant ") && !p.contains("[Handicap "), "chess, even: {p}");
    }

    #[test]
    fn a_line_break_in_a_name_forges_no_line_in_the_trf_or_pgn() {
        let mut t = played();
        // Past every check on the way in, as a file edited by hand would be.
        t.name = "Cup\n092 Forged".into();
        t.place = "Aarhus\r\n[Annotator \"x\"]".into();
        t.players[0].name = "Anna\n001    9 m    Forged, Line".into();
        let trf = trf(&t, None);
        assert_eq!(trf.lines().filter(|l| l.starts_with("001")).count(), 3, "{trf}");
        assert!(!trf.lines().any(|l| l.starts_with("092")), "{trf}");
        let p = pgn(&t);
        assert_eq!(p.matches("[Event ").count(), 1, "{p}");
        assert!(!p.lines().any(|l| l.starts_with("[Annotator") || l.starts_with("001")), "{p}");
    }

    #[test]
    fn a_go_tournament_names_its_variant_and_each_handicap() {
        let mut t = Tournament::new("Go evening", System::Dutch { baku: false }, 3, "2026-11-05").unwrap();
        t.set_game("go-19", Some(crate::tournament::Handicap::default()), None).unwrap();
        for (n, r) in [("Anna", 2100), ("Bo", 1800)] {
            let p = t.register(Player { name: n.into(), rating: r, ..Player::default() }).unwrap();
            t.set_status("Mette", p, Status::Here).unwrap();
        }
        t.pair_next().unwrap();
        t.set_result("Mette", 0, 0, Some(Outcome::White), "").unwrap();
        let p = pgn(&t);
        assert!(p.contains("[Variant \"go-19\"]") && p.contains("[Handicap \"3\"]") && p.contains("[Black \"Bo\"]"), "{p}");
    }

    #[test]
    fn html_escapes_every_name() {
        let h = standings_html(&played());
        assert!(h.contains("Club &lt;Championship&gt;"));
        assert!(h.contains("Anna &quot;A&quot;"));
        assert!(!h.contains("<Championship>") && !h.contains("\"A\""));
        let p = pairings_html(&played(), 1);
        assert!(p.contains("class=\"big\"") && p.contains("+--"));
    }

    #[test]
    fn the_second_screen_lists_a_knockout_player_through_by_bye() {
        let mut t = Tournament::new("Cup", System::Knockout, 0, "").unwrap();
        for (n, r) in [("Anna", 2100), ("Bo", 1900), ("Carl", 1800)] {
            let p = t.register(Player { name: n.into(), rating: r, ..Player::default() }).unwrap();
            t.set_status("Mette", p, Status::Here).unwrap();
        }
        t.pair_next().unwrap();
        let p = pairings_html(&t, 0);
        assert!(p.contains("<td>Anna</td><td></td><td>"), "Anna, seed 1, has the bye: {p}");
    }

    #[test]
    fn a_bundle_reads_back_and_a_broken_one_is_refused() {
        let dir = std::env::temp_dir().join(format!("bragd-bundle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.bragd-tournament");
        let t = played();
        bundle(&t, None, &path).unwrap();
        assert_eq!(read_bundle(&path).unwrap(), t);
        // A game naming a player who is not there.
        let mut bad = t.clone();
        bad.played[0].games[0].black = 99;
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        z.start_file("tournament.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&serde_json::to_vec(&bad).unwrap()).unwrap();
        z.finish().unwrap();
        assert_eq!(read_bundle(&path), Err(Error::Invalid("tournaments.error.bundle")));
        // A name with a line break, to forge a line in the TRF the arbiter submits.
        let mut bad = t.clone();
        bad.players[1].name = "Bo\n001    9".into();
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        z.start_file("tournament.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&serde_json::to_vec(&bad).unwrap()).unwrap();
        z.finish().unwrap();
        assert_eq!(read_bundle(&path), Err(Error::Invalid("tournaments.error.bundle")));
        std::fs::write(&path, b"not a zip").unwrap();
        assert_eq!(read_bundle(&path), Err(Error::Invalid("tournaments.error.bundle")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
