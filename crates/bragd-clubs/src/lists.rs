//! Rating lists: published lists of players with their federation IDs and ratings. The Helper
//! downloads them (as Sources) and imports each into one SQLite file per machine,
//! `rating-lists.sqlite` in the data folder, replacing what that list had before. Check-in and
//! the Club page find players there by name or ID.

use std::io::{self, BufRead, BufReader, Read, Seek};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

/// A player as a rating list has them.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Player {
    /// The list's own ID for the player: the FIDE ID on FIDE's list, the member number on a
    /// federation's.
    pub id: String,
    /// As the list writes it, often `Surname, Given`.
    pub name: String,
    /// The three-letter federation (FIDE's lists), or the club (a federation's).
    pub federation: String,
    pub club: String,
    pub title: String,
    /// Standard, rapid and blitz ratings, where the list has them.
    pub rating: Option<u32>,
    pub rapid: Option<u32>,
    pub blitz: Option<u32>,
    pub born: Option<u16>,
    /// The FIDE ID a federation's list gives beside its own.
    pub fide_id: String,
}

/// A player found, with the list they are on.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub list: String,
    #[serde(flatten)]
    pub player: Player,
}

/// A list and what was imported of it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Imported {
    pub list: String,
    pub players: u64,
    /// Unix time.
    pub at: u64,
}

/// How a list's file is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// FIDE's combined list: a zip holding one fixed-width text file, its columns named by its
    /// header line.
    FideTxt,
    /// The Danish Chess Union's member list: `;`-separated, every field quoted, Latin-1.
    DsuCsv,
    /// The English Chess Federation's rating list: comma-separated, with a header.
    EcfCsv,
    /// The Chess Federation of Canada's: comma-separated, a header, then a row holding its date.
    CfcCsv,
    /// The Finnish Chess Federation's: `;`-separated, Latin-1, each line ending in a `;`.
    FinCsv,
    /// The New Zealand Chess Federation's: a JSON array of objects whose values are all strings.
    NzJson,
    /// The Swedish Chess Federation's API: a JSON array of players, each with an `elo` object.
    SsfJson,
    /// Swiss Manager's old binary Excel file (BIFF) with a header row, as the Czech and Greek
    /// federations write it: the same columns, their names in different case.
    LokXls,
    /// The Colombian Chess Federation's: comma-separated, a header, Latin-1 where a name has
    /// accents.
    FcaCsv,
    /// The Royal Dutch Chess Federation's: `;`-separated, Windows-1252, each line ending in a `;`,
    /// no FIDE ID.
    KnsbCsv,
    /// The Japan Chess Association's: an xlsx whose second sheet holds the list, under a row
    /// holding its date.
    JcaXlsx,
}

/// A rating list Bragd can fetch: its id (the Source's), its short name, where it is, the file it
/// is kept as, about how big one download is, how it is written, and whom it rates: players of
/// `region` (ISO 3166, lower case), or of every country when empty, and whose language
/// `language`, when given, also points to it.
#[derive(Debug, PartialEq)]
pub struct List {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub format: Format,
    pub region: &'static str,
    pub language: &'static str,
    /// The FIDE code of the federation whose national rating this is, for a TRF's national
    /// rating records; empty for FIDE's own list.
    pub federation: &'static str,
    /// When not empty, `url` is a page and the list is the first file it links to whose address
    /// holds `link` and ends in `file`'s extension: for a list whose name changes each month.
    pub link: &'static str,
    /// The addresses of the same federation's rapid and then blitz list, written as this one
    /// is: their ratings join this list's players by ID. Empty for a list that holds all three.
    pub also: &'static [&'static str],
}

impl List {
    /// Its full name with the short one in brackets: "Danish Chess Union (DSU)".
    pub fn title(&self) -> String {
        bragd_core::t!(&format!("rating_list.{}", self.id))
    }

    /// Whether to offer it first to a user whose language and system locales are `tags`
    /// (BCP 47 or POSIX: `da`, `en-NZ`, `sv_FI.UTF-8`): FIDE's always, a federation's when a tag
    /// names its country or its language. The others wait under More lists.
    pub fn suggested(&self, tags: &[String]) -> bool {
        self.region.is_empty()
            || tags.iter().any(|tag| {
                let lower = tag.replace('_', "-").to_ascii_lowercase();
                let mut parts = lower.split(['-', '.', '@']);
                let (lang, region) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                region == self.region || (!self.language.is_empty() && lang == self.language)
            })
    }
}

/// Every rating list Bragd can fetch, in the order the Sources page lists them. Where each comes
/// from, its terms and why others are missing: `docs/reference/rating-lists.md`.
pub const LISTS: &[List] = &[
    List { id: "fide-ratings", name: "FIDE", url: "https://ratings.fide.com/download/players_list.zip", file: "players_list.zip", size: 45_000_000, format: Format::FideTxt, region: "", language: "", federation: "", link: "", also: &[] },
    List { id: "dsu-ratings", name: "DSU", url: "https://turnering.skak.dk/ClubAndMembers/AllMemberReport?memType=ActiveMembersAjax&format=csv", file: "dsu-members.csv", size: 550_000, format: Format::DsuCsv, region: "dk", language: "da", federation: "DEN", link: "", also: &[] },
    List { id: "ecf-ratings", name: "ECF", url: "https://rating.englishchess.org.uk/api/rating-list/csv", file: "ecf-ratings.csv", size: 4_500_000, format: Format::EcfCsv, region: "gb", language: "", federation: "ENG", link: "", also: &[] },
    List { id: "cfc-ratings", name: "CFC", url: "https://files.chess.ca/data/cfc-ratings.csv", file: "cfc-ratings.csv", size: 5_400_000, format: Format::CfcCsv, region: "ca", language: "", federation: "CAN", link: "", also: &[] },
    List { id: "sshl-ratings", name: "SShL", url: "https://www.shakki.net/selo/selolista.csv", file: "sshl-ratings.csv", size: 750_000, format: Format::FinCsv, region: "fi", language: "fi", federation: "FIN", link: "", also: &[] },
    List { id: "nzcf-ratings", name: "NZCF", url: "https://compete.newzealandchess.co.nz/wp-content/uploads/2024/10/nz_ratings.json", file: "nzcf-ratings.json", size: 900_000, format: Format::NzJson, region: "nz", language: "", federation: "NZL", link: "", also: &[] },
    // The list in force on a date: `{date}` is today's, YYYY-MM-DD. By region only: Swedish is
    // also Finland's.
    List { id: "ssf-ratings", name: "SSF", url: "https://member.schack.se/public/api/v1/ratinglist/federation/date/{date}/ratingtype/1/category/0", file: "ssf-ratings.json", size: 1_000_000, format: Format::SsfJson, region: "se", language: "", federation: "SWE", link: "", also: &[] },
    List { id: "lok-ratings", name: "ŠSČR", url: "https://elo.miramal.com/download/lok_sm_cz.xls", file: "lok-ratings.xls", size: 4_800_000, format: Format::LokXls, region: "cz", language: "cs", federation: "CZE", link: "", also: &[] },
    // A new file name each month (`EloNov.csv`), linked from the federation's Elo page.
    List { id: "fca-ratings", name: "FCA", url: "https://federacioncolombianadeajedrez.com/elo-2/", file: "fca-ratings.csv", size: 2_100_000, format: Format::FcaCsv, region: "co", language: "", federation: "COL", link: "/ELO/", also: &[] },
    // The same address each month: the KNSB asks software to fetch it there. By region only:
    // Dutch is also Belgium's.
    List { id: "knsb-ratings", name: "KNSB", url: "https://www.schaakbond.nl/files/KLASSIEK.zip", file: "knsb-ratings.zip", size: 840_000, format: Format::KnsbCsv, region: "nl", language: "", federation: "NED", link: "", also: &["https://www.schaakbond.nl/files/RAPID.zip", "https://www.schaakbond.nl/files/SNEL.zip"] },
    // A new file each month (`2026-12-01.xlsx`), linked from the newest post of the rating
    // category's feed.
    List { id: "jca-ratings", name: "JCA", url: "https://japanchess.org/category/rating/feed/", file: "jca-ratings.xlsx", size: 100_000, format: Format::JcaXlsx, region: "jp", language: "ja", federation: "JPN", link: "/wp-content/uploads/", also: &[] },
    // A new file each half year (`ratings2026b.zip`), linked from the newest post of the Elo
    // category's feed.
    List { id: "eso-ratings", name: "ΕΣΟ", url: "https://www.chessfed.gr/archives/category/elo/feed", file: "eso-ratings.zip", size: 3_900_000, format: Format::LokXls, region: "gr", language: "el", federation: "GRE", link: "/files/elo/", also: &[] },
];

/// The address of the first file `html` links to whose address holds `link` and ends in
/// `ext` (`.csv`), ignoring case. shortcut: only absolute `http(s)` links; upgrade when a list's
/// page links relatively.
pub fn file_link(html: &str, link: &str, ext: &str) -> Option<String> {
    html.split("href=").skip(1).find_map(|rest| {
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let url = rest[1..].split(quote).next()?;
        let lower = url.to_ascii_lowercase();
        (lower.starts_with("http") && url.contains(link) && lower.ends_with(&ext.to_ascii_lowercase())).then(|| url.replace("&amp;", "&"))
    })
}

// Columns looked up by name, for tests that count work.
#[cfg(test)]
thread_local! { static LOOKUPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }

/// What a parser hands each player to.
pub type Each<'a> = &'a mut dyn FnMut(Player) -> io::Result<()>;

/// The lines of `r`, each read as UTF-8, or as Latin-1 when it is not.
fn lines(r: &mut dyn BufRead, mut each: impl FnMut(&str) -> io::Result<()>) -> io::Result<()> {
    let mut buf = vec![];
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf)? == 0 {
            return Ok(());
        }
        while buf.last().is_some_and(|b| matches!(b, b'\n' | b'\r')) {
            buf.pop();
        }
        match std::str::from_utf8(&buf) {
            Ok(s) => each(s)?,
            Err(_) => each(&buf.iter().map(|&b| b as char).collect::<String>())?,
        }
    }
}

/// The fields of one CSV line: `sep`-separated, a field in quotes may hold `sep` and `""`.
fn fields(line: &str, sep: char) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (vec![], String::new(), false);
    let mut cs = line.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '"' if quoted && cs.peek() == Some(&'"') => {
                cur.push('"');
                cs.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// A rating, a birth year: a positive number, none when blank or 0.
fn number<T: std::str::FromStr + PartialEq + Default>(s: &str) -> Option<T> {
    s.trim().parse().ok().filter(|n| *n != T::default())
}

/// An ID as a list writes it, none when blank or 0.
fn id(s: &str) -> String {
    if s.trim() == "0" { String::new() } else { s.trim().into() }
}

/// The players in `r`, written as `format`.
pub fn parse(format: Format, r: &mut dyn BufRead, each: Each) -> io::Result<()> {
    match format {
        Format::FideTxt => {
            // Each column runs from its name in the header to the next name. Find every
            // column's span once, in the header, and then index each line by position.
            struct Cols {
                id: Option<(usize, Option<usize>)>,
                name: Option<(usize, Option<usize>)>,
                federation: Option<(usize, Option<usize>)>,
                title: Option<(usize, Option<usize>)>,
                rating: Option<(usize, Option<usize>)>,
                rapid: Option<(usize, Option<usize>)>,
                blitz: Option<(usize, Option<usize>)>,
                born: Option<(usize, Option<usize>)>,
            }
            let mut cols: Vec<(String, usize)> = vec![];
            let mut named: Option<Cols> = None;
            lines(r, |line| {
                if cols.is_empty() {
                    let mut at = 0;
                    for w in line.split(' ') {
                        if !w.is_empty() && w != "Number" {
                            cols.push((w.to_string(), at));
                        }
                        at += w.len() + 1;
                    }
                    let find = |name: &str| -> Option<(usize, Option<usize>)> {
                        #[cfg(test)]
                        LOOKUPS.set(LOOKUPS.get() + 1);
                        let i = cols.iter().position(|(n, _)| n == name)?;
                        Some((cols[i].1, cols.get(i + 1).map(|c| c.1)))
                    };
                    named = Some(Cols {
                        id: find("ID"),
                        name: find("Name"),
                        federation: find("Fed"),
                        title: find("Tit"),
                        rating: find("SRtng"),
                        rapid: find("RRtng"),
                        blitz: find("BRtng"),
                        born: find("B-day"),
                    });
                    return Ok(());
                }
                let cols = named.as_ref().expect("the header is resolved before the first player");
                // Columns count characters: a Latin-1 byte read in is one character of two bytes.
                let at: Vec<usize> = line.char_indices().map(|(b, _)| b).chain([line.len()]).collect();
                let byte = |c: usize| at[c.min(at.len() - 1)];
                let get = |span: Option<(usize, Option<usize>)>| -> &str {
                    let Some((from, to)) = span else { return "" };
                    let from = byte(from);
                    let to = to.map_or(line.len(), byte).max(from);
                    line.get(from..to).unwrap_or("").trim()
                };
                each(Player {
                    id: get(cols.id).into(),
                    name: get(cols.name).into(),
                    federation: get(cols.federation).into(),
                    title: get(cols.title).into(),
                    rating: number(get(cols.rating)),
                    rapid: number(get(cols.rapid)),
                    blitz: number(get(cols.blitz)),
                    born: number(get(cols.born)),
                    fide_id: get(cols.id).into(),
                    ..Player::default()
                })
            })
        }
        Format::NzJson => {
            let rows: Vec<std::collections::HashMap<String, String>> = serde_json::from_reader(r).map_err(io::Error::other)?;
            for f in rows {
                let at = |k: &str| f.get(k).map_or("", |s| s.trim());
                each(Player {
                    id: at("nzcf").into(),
                    name: format!("{}, {}", at("surname"), at("name")),
                    federation: at("fed").into(),
                    club: at("club").into(),
                    title: at("title").into(),
                    rating: number(at("nzcf_standard")),
                    rapid: number(at("nzcf_rapid")),
                    blitz: None,
                    born: number(at("year")),
                    fide_id: id(at("fide")),
                })?;
            }
            Ok(())
        }
        Format::SsfJson => {
            let rows: Vec<serde_json::Value> = serde_json::from_reader(r).map_err(io::Error::other)?;
            for f in rows {
                let text = |v: &serde_json::Value| match v {
                    serde_json::Value::String(s) => s.trim().to_string(),
                    serde_json::Value::Number(n) => n.to_string(),
                    _ => String::new(),
                };
                let elo = |k: &str| number(&text(&f["elo"][k]));
                each(Player {
                    id: text(&f["id"]),
                    name: format!("{}, {}", text(&f["lastName"]), text(&f["firstName"])),
                    federation: "SWE".into(),
                    club: text(&f["club"]),
                    title: text(&f["elo"]["title"]),
                    rating: elo("rating"),
                    rapid: elo("rapidRating"),
                    blitz: elo("blitzRating"),
                    born: number(&text(&f["birthdate"])),
                    fide_id: id(&text(&f["fideid"])),
                })?;
            }
            Ok(())
        }
        Format::LokXls => {
            use calamine::Reader;
            let mut bytes = vec![];
            r.read_to_end(&mut bytes)?;
            let mut book = calamine::Xls::new(io::Cursor::new(bytes)).map_err(io::Error::other)?;
            let sheet = book.worksheet_range_at(0).ok_or_else(|| io::Error::other("the Excel file has no sheet"))?.map_err(io::Error::other)?;
            let mut rows = sheet.rows();
            let head: Vec<String> = rows.next().map(|h| h.iter().map(|c| c.to_string()).collect()).unwrap_or_default();
            let find = |name: &str| {
                #[cfg(test)]
                LOOKUPS.set(LOOKUPS.get() + 1);
                head.iter().position(|h| h.eq_ignore_ascii_case(name))
            };
            let cols = [find("ID_no"), find("Name"), find("Fed"), find("ClubName"), find("Title"), find("Rtg_nat"), find("BirthDay"), find("FIDE_no")];
            for row in rows {
                let [id_no, name, fed, club, title, rating, born, fide] = cols;
                let at = |i: Option<usize>| i.and_then(|i| row.get(i)).map_or(String::new(), |c| c.to_string().trim().to_string());
                each(Player {
                    id: at(id_no),
                    name: at(name),
                    federation: at(fed),
                    club: at(club),
                    title: at(title),
                    // `Rtg_nat` is the national rating, `Rtg_int` FIDE's.
                    rating: number(&at(rating)),
                    // The birth day is written `00.00.YYYY` (Czech) or `YYYY/MM/DD` (Greek).
                    born: number(at(born).split(['.', '/']).find(|y| y.len() == 4).unwrap_or("")),
                    fide_id: id(&at(fide)),
                    ..Player::default()
                })?;
            }
            Ok(())
        }
        Format::JcaXlsx => {
            use calamine::Reader;
            let mut bytes = vec![];
            r.read_to_end(&mut bytes)?;
            let mut book = calamine::Xlsx::new(io::Cursor::new(bytes)).map_err(io::Error::other)?;
            // The first sheet explains the columns; the second is the list.
            let sheet = book.worksheet_range_at(1).ok_or_else(|| io::Error::other("the Excel file has no list sheet"))?.map_err(io::Error::other)?;
            let mut rows = sheet.rows().skip_while(|r| r.first().is_none_or(|c| c.to_string().trim() != "ID"));
            let head: Vec<String> = rows.next().map(|h| h.iter().map(|c| c.to_string().trim().to_string()).collect()).unwrap_or_default();
            let find = |name: &str| {
                #[cfg(test)]
                LOOKUPS.set(LOOKUPS.get() + 1);
                head.iter().position(|h| h == name)
            };
            // `ST` is the standard rating and `RP` the rapid one, 0 for none.
            let [id_no, name, rating, rapid] = [find("ID"), find("Name"), find("ST"), find("RP")];
            for row in rows {
                let at = |i: Option<usize>| i.and_then(|i| row.get(i)).map_or(String::new(), |c| c.to_string().trim().to_string());
                if at(id_no).is_empty() {
                    continue;
                }
                each(Player {
                    id: at(id_no),
                    name: at(name),
                    federation: "JPN".into(),
                    rating: number(&at(rating)),
                    rapid: number(&at(rapid)),
                    ..Player::default()
                })?;
            }
            Ok(())
        }
        Format::DsuCsv | Format::EcfCsv | Format::CfcCsv | Format::FinCsv | Format::FcaCsv | Format::KnsbCsv => {
            struct CsvCols {
                cfc: [Option<usize>; 6],
                fin: [Option<usize>; 10],
                fca: [Option<usize>; 9],
                knsb: [Option<usize>; 6],
                dsu: [Option<usize>; 9],
                ecf: [Option<usize>; 9],
            }
            let sep = if matches!(format, Format::DsuCsv | Format::FinCsv | Format::KnsbCsv) { ';' } else { ',' };
            let mut head: Vec<String> = vec![];
            let mut cols: Option<CsvCols> = None;
            lines(r, |line| {
                let f = fields(line, sep);
                if head.len() < 2 {
                    // DSU's first line is a lone `""`.
                    head = f;
                    if head.len() >= 2 {
                        let find = |name: &str, last: bool| {
                            #[cfg(test)]
                            LOOKUPS.set(LOOKUPS.get() + 1);
                            if last { head.iter().rposition(|h| h == name) } else { head.iter().position(|h| h == name) }
                        };
                        let mut c = CsvCols {
                            cfc: [None; 6],
                            fin: [None; 10],
                            fca: [None; 9],
                            knsb: [None; 6],
                            dsu: [None; 9],
                            ecf: [None; 9],
                        };
                        match format {
                            Format::CfcCsv => {
                                c.cfc = [
                                    find("cfc_id", false),
                                    find("name_last", false),
                                    find("name_first", false),
                                    find("cfc_rating", false),
                                    find("cfc_rating_rapid", false),
                                    find("fide_id", false),
                                ]
                            }
                            Format::FinCsv => {
                                c.fin = [
                                    find("id", false),
                                    find("sukunimi", false),
                                    find("etunimi", false),
                                    find("kansallisuus", false),
                                    find("seura", false),
                                    find("titteli", false),
                                    find("selo", false),
                                    find("pelo", false),
                                    find("syntvuosi", false),
                                    find("fide_id", false),
                                ]
                            }
                            Format::FcaCsv => {
                                c.fca = [
                                    find("ID", false),
                                    find("NOMBRE", false),
                                    find("LIGA", false),
                                    find("TITULO", false),
                                    find("NACIONAL", false),
                                    find("RAP", false),
                                    find("BLTZ", false),
                                    find("Birthday", false),
                                    find("FIDE", false),
                                ]
                            }
                            Format::KnsbCsv => {
                                c.knsb = [find("Relatienummer", false), find("Naam", false), find("Titel", false), find("FED", false), find("Rating", false), find("Geboren", false)]
                            }
                            Format::DsuCsv => {
                                c.dsu = [
                                    find("Nr", false),
                                    find("Navn", false),
                                    find("Klub", false),
                                    find("Titel", false),
                                    find("Rat.", false),
                                    find("Hur.", false),
                                    find("Lyn", false),
                                    find("Født", false),
                                    find("Nr", true),
                                ]
                            }
                            Format::EcfCsv => {
                                c.ecf = [
                                    find("ECF_code", false),
                                    find("full_name", false),
                                    find("nation", false),
                                    find("club_name", false),
                                    find("title", false),
                                    find("revised_standard", false),
                                    find("revised_rapid", false),
                                    find("revised_blitz", false),
                                    find("FIDE_no", false),
                                ]
                            }
                            _ => {}
                        }
                        cols = Some(c);
                    }
                    return Ok(());
                }
                let cols = cols.as_ref().expect("the header is resolved before the first player");
                let at = |i: Option<usize>| i.and_then(|i| f.get(i)).map_or("", |s| s.trim());
                each(match format {
                    // CFC's second row holds the list's date under the ID -100.
                    Format::CfcCsv => {
                        let [id_no, last, first, rating, rapid, fide] = cols.cfc;
                        if at(id_no).starts_with('-') {
                            return Ok(());
                        }
                        Player {
                            id: at(id_no).into(),
                            name: format!("{}, {}", at(last), at(first)),
                            federation: "CAN".into(),
                            rating: number(at(rating)),
                            rapid: number(at(rapid)),
                            fide_id: id(at(fide)),
                            ..Player::default()
                        }
                    }
                    // `selo` is the national rating and `pelo` the rapid one; `elo` is FIDE's.
                    Format::FinCsv => {
                        let [id_no, last, first, fed, club, title, rating, rapid, born, fide] = cols.fin;
                        Player {
                            id: at(id_no).into(),
                            name: format!("{}, {}", at(last), at(first)),
                            federation: at(fed).into(),
                            club: at(club).into(),
                            title: at(title).into(),
                            rating: number(at(rating)),
                            rapid: number(at(rapid)),
                            blitz: None,
                            born: number(at(born)),
                            fide_id: id(at(fide)),
                        }
                    }
                    // `NACIONAL` is the national rating, `STD` FIDE's; `RAP` and `BLTZ` are FIDE's
                    // too. The birthday is written `dd/mm/yyyy`.
                    Format::FcaCsv => {
                        let [id_no, name, club, title, rating, rapid, blitz, born, fide] = cols.fca;
                        Player {
                            id: at(id_no).into(),
                            name: at(name).into(),
                            federation: "COL".into(),
                            club: at(club).into(),
                            title: at(title).into(),
                            rating: number(at(rating)),
                            rapid: number(at(rapid)),
                            blitz: number(at(blitz)),
                            born: number(at(born).rsplit('/').next().unwrap_or("")),
                            fide_id: id(at(fide)),
                        }
                    }
                    // `Rating` is the KNSB rating, empty for none; the list has no FIDE ID.
                    Format::KnsbCsv => {
                        let [id_no, name, title, fed, rating, born] = cols.knsb;
                        Player {
                            id: at(id_no).into(),
                            name: at(name).into(),
                            federation: at(fed).into(),
                            title: at(title).into(),
                            rating: number(at(rating)),
                            born: number(at(born)),
                            ..Player::default()
                        }
                    }
                    // `Nr` twice: the DSU member number first, the FIDE ID last.
                    Format::DsuCsv => {
                        let [id_no, name, club, title, rating, rapid, blitz, born, fide] = cols.dsu;
                        Player {
                            id: at(id_no).into(),
                            name: at(name).into(),
                            federation: "DEN".into(),
                            club: at(club).into(),
                            title: at(title).into(),
                            rating: number(at(rating)),
                            rapid: number(at(rapid)),
                            blitz: number(at(blitz)),
                            born: number(at(born)),
                            fide_id: at(fide).into(),
                        }
                    }
                    Format::EcfCsv | Format::FideTxt | Format::NzJson | Format::SsfJson | Format::LokXls | Format::JcaXlsx => {
                        let [id_no, name, fed, club, title, rating, rapid, blitz, fide] = cols.ecf;
                        Player {
                            id: at(id_no).into(),
                            name: at(name).into(),
                            federation: at(fed).into(),
                            club: at(club).into(),
                            title: at(title).into(),
                            rating: number(at(rating)),
                            rapid: number(at(rapid)),
                            blitz: number(at(blitz)),
                            born: None,
                            fide_id: at(fide).into(),
                        }
                    }
                })
            })
        }
    }
}

impl List {
    /// The most bytes one download of it may take: a few times its usual size, so a list that
    /// grows still comes, and a host that serves something else cannot fill the disk.
    pub fn max_download(&self) -> u64 {
        self.size * 4
    }

    /// The most bytes a packed list may unpack to: FIDE's 45 MB zip holds some 311 MB of text.
    pub fn max_unpacked(&self) -> u64 {
        self.size * 20
    }
}

/// A reader that fails once more than `left` bytes have come through it.
struct Limited<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.left = self.left.checked_sub(n as u64).ok_or_else(|| io::Error::other("the list unpacks to more than it should"))?;
        Ok(n)
    }
}

/// The players in the downloaded file `file` of `list`: the first text file in it when it is a
/// zip, which may unpack to `List::max_unpacked` at most.
pub fn read(list: &List, file: &Path, each: Each) -> io::Result<()> {
    let mut f = std::fs::File::open(file)?;
    let mut magic = [0; 4];
    // An xlsx is a zip of its own, read whole.
    let zipped = f.read(&mut magic)? == 4 && magic == *b"PK\x03\x04" && list.format != Format::JcaXlsx;
    f.seek(io::SeekFrom::Start(0))?;
    if !zipped {
        return parse(list.format, &mut BufReader::new(f), each);
    }
    let mut z = zip::ZipArchive::new(f).map_err(io::Error::other)?;
    let txt = z.file_names().flatten().map(|n| n.into_owned()).find(|n| n.to_ascii_lowercase().ends_with(".txt"));
    let entry = match txt {
        Some(n) => z.by_name(&n),
        None => z.by_index(0),
    }
    .map_err(io::Error::other)?;
    let max = list.max_unpacked();
    if entry.size() > max {
        return Err(io::Error::other(format!("the list unpacks to {} bytes, more than the {max} it should", entry.size())));
    }
    // The size an entry gives may be false: what comes out is counted too.
    parse(list.format, &mut BufReader::new(Limited { inner: entry, left: max }), each)
}

/// The players in the downloaded files of `list`: its own first, then one for each of
/// `List::also`, whose ratings become each player's rapid and blitz ones. A player on only a
/// later file comes too, with no standard rating.
pub fn read_all(list: &List, files: &[PathBuf], each: Each) -> io::Result<()> {
    let [first, rest @ ..] = files else { return Ok(()) };
    if rest.is_empty() {
        return read(list, first, each);
    }
    let mut players: Vec<Player> = vec![];
    let mut at = std::collections::HashMap::new();
    read(list, first, &mut |p| {
        at.insert(p.id.clone(), players.len());
        players.push(p);
        Ok(())
    })?;
    for (i, file) in rest.iter().enumerate() {
        read(list, file, &mut |p| {
            let rating = p.rating;
            let n = *at.entry(p.id.clone()).or_insert_with(|| {
                players.push(Player { rating: None, ..p });
                players.len() - 1
            });
            *if i == 0 { &mut players[n].rapid } else { &mut players[n].blitz } = rating;
            Ok(())
        })?;
    }
    players.into_iter().try_for_each(each)
}

/// The rating lists file: in the data folder.
pub fn path() -> Option<PathBuf> {
    Some(bragd_core::dirs::app_data()?.join("rating-lists.sqlite"))
}

/// The rating lists file's format (`PRAGMA user_version`).
pub const FORMAT: bragd_core::format::Sqlite = bragd_core::format::Sqlite { file: "rating-lists.sqlite", first: 1, schema: SCHEMA, migrations: &[] };

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS players (
    list TEXT NOT NULL,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    key TEXT NOT NULL,
    federation TEXT NOT NULL,
    club TEXT NOT NULL,
    title TEXT NOT NULL,
    rating INTEGER,
    rapid INTEGER,
    blitz INTEGER,
    born INTEGER,
    fide_id TEXT NOT NULL,
    PRIMARY KEY (list, id)
);
CREATE INDEX IF NOT EXISTS players_id ON players (id);
CREATE INDEX IF NOT EXISTS players_fide ON players (fide_id);
CREATE TABLE IF NOT EXISTS lists (list TEXT PRIMARY KEY, players INTEGER NOT NULL, at INTEGER NOT NULL);
-- The words of each name's `key`, so a search reads the players it finds, not all of them.
CREATE VIRTUAL TABLE IF NOT EXISTS names USING fts5 (key, content = 'players', content_rowid = 'rowid', tokenize = 'unicode61', prefix = '2 3');
";

fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(30))?;
    FORMAT.open(&mut db)?;
    Ok(db)
}

/// A name as search compares it: lower case, the accents most European names carry taken off,
/// and anything that is not a letter or digit a space.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let f = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ą' | 'ă' => "a",
            'æ' => "ae",
            'ç' | 'ć' | 'č' => "c",
            'ď' | 'đ' | 'ð' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
            'ģ' | 'ğ' => "g",
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
            'ķ' => "k",
            'ļ' | 'ł' => "l",
            'ñ' | 'ń' | 'ņ' | 'ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ő' => "o",
            'œ' => "oe",
            'ř' => "r",
            'ś' | 'š' | 'ş' | 'ș' => "s",
            'ß' => "ss",
            'ť' | 'ţ' | 'ț' => "t",
            'þ' => "th",
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => " ",
        };
        out.push_str(f);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Replaces what the list `list` held with the players `fill` hands on, in one transaction: a
/// list that fails half-way leaves the one before it whole. How many were stored.
pub fn import_with(path: &Path, list: &str, fill: impl FnOnce(Each) -> io::Result<()>) -> io::Result<u64> {
    import_on(&mut open(path).map_err(io::Error::other)?, list, fill)
}

fn import_on(db: &mut Connection, list: &str, fill: impl FnOnce(Each) -> io::Result<()>) -> io::Result<u64> {
    let sql = |e: rusqlite::Error| io::Error::other(e);
    // The download is read into a table of this connection's own first, so the lists file is not
    // held for writing while a large list is parsed. A player twice: the last one counts.
    db.execute_batch(
        "DROP TABLE IF EXISTS temp.incoming;
         CREATE TEMP TABLE incoming (id TEXT PRIMARY KEY, name TEXT NOT NULL, key TEXT NOT NULL, federation TEXT NOT NULL, club TEXT NOT NULL, title TEXT NOT NULL, rating INTEGER, rapid INTEGER, blitz INTEGER, born INTEGER, fide_id TEXT NOT NULL);",
    )
    .map_err(sql)?;
    let read = db.transaction().map_err(sql)?;
    {
        let mut q = read.prepare("INSERT OR REPLACE INTO temp.incoming (id, name, key, federation, club, title, rating, rapid, blitz, born, fide_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)").map_err(sql)?;
        fill(&mut |mut p: Player| {
            // A list is somebody else's file: no field may carry a line break into an export.
            for s in [&mut p.id, &mut p.name, &mut p.federation, &mut p.club, &mut p.title, &mut p.fide_id] {
                if s.chars().any(char::is_control) {
                    *s = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
                }
            }
            if p.id.trim().is_empty() || p.name.trim().is_empty() {
                return Ok(());
            }
            q.execute(params![p.id, p.name.trim(), fold(&p.name), p.federation, p.club, p.title, p.rating, p.rapid, p.blitz, p.born, p.fide_id]).map_err(sql)?;
            Ok(())
        })?;
    }
    read.commit().map_err(sql)?;
    // One write replaces the list, and the name index only for its players: a list that fails
    // half-way leaves the one before it whole.
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(sql)?;
    tx.execute("INSERT INTO names (names, rowid, key) SELECT 'delete', rowid, key FROM players WHERE list = ?1", [list]).map_err(sql)?;
    tx.execute("DELETE FROM players WHERE list = ?1", [list]).map_err(sql)?;
    let n = tx
        .execute("INSERT INTO players (list, id, name, key, federation, club, title, rating, rapid, blitz, born, fide_id) SELECT ?1, id, name, key, federation, club, title, rating, rapid, blitz, born, fide_id FROM temp.incoming", [list])
        .map_err(sql)?;
    tx.execute("INSERT INTO names (rowid, key) SELECT rowid, key FROM players WHERE list = ?1", [list]).map_err(sql)?;
    tx.execute("INSERT OR REPLACE INTO lists (list, players, at) VALUES (?1, ?2, ?3)", params![list, n as i64, bragd_core::fs::now() as i64]).map_err(sql)?;
    tx.commit().map_err(sql)?;
    db.execute_batch("DROP TABLE temp.incoming").map_err(sql)?;
    Ok(n as u64)
}

/// `import_with` for players at hand.
pub fn import(path: &Path, list: &str, players: impl IntoIterator<Item = Player>) -> io::Result<u64> {
    import_with(path, list, |each| players.into_iter().try_for_each(each))
}

/// The lists imported so far.
pub fn lists(path: &Path) -> rusqlite::Result<Vec<Imported>> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let db = open(path)?;
    let mut q = db.prepare("SELECT list, players, at FROM lists ORDER BY list")?;
    let rows = q.query_map([], |r| Ok(Imported { list: r.get(0)?, players: r.get::<_, i64>(1)? as u64, at: r.get::<_, i64>(2)? as u64 }))?;
    rows.collect()
}

/// The most players one search gives.
pub const LIMIT: usize = 50;

/// Players whose ID (or FIDE ID) is `query`, or whose name has a word starting with each word
/// of it, in any order and without regard to accents: the highest rated first.
pub fn search(path: &Path, query: &str) -> rusqlite::Result<Vec<Found>> {
    let q = query.trim();
    if q.is_empty() || !path.exists() {
        return Ok(vec![]);
    }
    search_on(&open(path)?, q)
}

fn search_on(db: &Connection, q: &str) -> rusqlite::Result<Vec<Found>> {
    const COLS: &str = "SELECT list, id, name, federation, club, title, rating, rapid, blitz, born, fide_id FROM players";
    let row = |r: &rusqlite::Row| {
        Ok(Found {
            list: r.get(0)?,
            player: Player { id: r.get(1)?, name: r.get(2)?, federation: r.get(3)?, club: r.get(4)?, title: r.get(5)?, rating: r.get(6)?, rapid: r.get(7)?, blitz: r.get(8)?, born: r.get(9)?, fide_id: r.get(10)? },
        })
    };
    if q.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && q.chars().any(|c| c.is_ascii_digit()) {
        let mut s = db.prepare(&format!("{COLS} WHERE id = ?1 OR fide_id = ?1 ORDER BY list LIMIT {LIMIT}"))?;
        return s.query_map([q], row)?.collect();
    }
    // Every word, as the start of a word of the name: `fold` leaves letters and digits only.
    let words: Vec<String> = fold(q).split(' ').filter(|w| !w.is_empty()).map(|w| format!("\"{w}\"*")).collect();
    if words.is_empty() {
        return Ok(vec![]);
    }
    let mut s = db.prepare(&format!("{COLS} WHERE rowid IN (SELECT rowid FROM names WHERE names MATCH ?1) ORDER BY rating IS NULL, rating DESC, name LIMIT {LIMIT}"))?;
    s.query_map([words.join(" ")], row)?.collect()
}

/// The national ratings for a Tournament's players: the federation list most of them are on,
/// with each player's number and rating there.
#[derive(Clone, Debug, PartialEq)]
pub struct National {
    /// FIDE's code for the list's federation: `DEN`.
    pub federation: &'static str,
    /// One entry per player asked about, in the same order: their number on the list and their
    /// rating there (0 when unrated), or none when they are not on it.
    pub players: Vec<Option<(String, u32)>>,
}

/// Looks each player up, by `(national ID, FIDE ID)`, on every federation list in [`LISTS`]
/// imported into `path`: by the national ID as the list's own ID first, else by the FIDE ID the
/// list gives. The list that finds the most players wins, ties going to the one first in
/// [`LISTS`]. None when no federation list finds anyone, or no file exists.
pub fn national(path: &Path, players: &[(&str, &str)]) -> rusqlite::Result<Option<National>> {
    if !path.exists() {
        return Ok(None);
    }
    let db = open(path)?;
    let mut by_id = db.prepare("SELECT id, rating FROM players WHERE list = ?1 AND id = ?2")?;
    let mut by_fide = db.prepare("SELECT id, rating FROM players WHERE list = ?1 AND fide_id = ?2 LIMIT 1")?;
    let mut best: Option<National> = None;
    let mut best_count = 0;
    for list in LISTS.iter().filter(|l| !l.federation.is_empty()) {
        let row = |r: &rusqlite::Row| Ok((r.get::<_, String>(0)?, r.get::<_, Option<u32>>(1)?.unwrap_or(0)));
        let mut found = Vec::with_capacity(players.len());
        for &(national_id, fide_id) in players {
            let mut hit = None;
            if !national_id.is_empty() {
                hit = by_id.query_row(params![list.id, national_id], row).optional()?;
            }
            if hit.is_none() && !fide_id.is_empty() {
                hit = by_fide.query_row(params![list.id, fide_id], row).optional()?;
            }
            found.push(hit);
        }
        let count = found.iter().flatten().count();
        if count > best_count {
            best_count = count;
            best = Some(National { federation: list.federation, players: found });
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, name: &str, rating: Option<u32>) -> Player {
        Player { id: id.into(), name: name.into(), rating, ..Player::default() }
    }

    #[test]
    fn names_fold_without_accents_or_punctuation() {
        assert_eq!(fold("Møller, Søren-Åge"), "moller soren age");
        assert_eq!(fold("Straße  Łukasz"), "strasse lukasz");
        assert_eq!(fold("Æble"), "aeble");
    }

    #[test]
    fn players_are_found_by_name_words_in_any_order_or_by_id() {
        let d = std::env::temp_dir().join(format!("bragd-lists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let db = d.join("rating-lists.sqlite");
        assert!(search(&db, "carlsen").unwrap().is_empty(), "no file yet: nothing found");
        import(&db, "fide", [p("1503014", "Carlsen, Magnus", Some(2830)), p("1401234", "Møller, Søren", Some(1900)), p("1409999", "Moller, Bo", None), p("", "No id", None)]).unwrap();
        import(&db, "dsu", [Player { fide_id: "1401234".into(), ..p("12345", "Søren Møller", Some(1950)) }]).unwrap();
        let names = |q: &str| search(&db, q).unwrap().into_iter().map(|f| format!("{}:{}", f.list, f.player.name)).collect::<Vec<_>>();
        assert_eq!(names("magnus carlsen"), ["fide:Carlsen, Magnus"]);
        // Accents or none, rated before unrated.
        assert_eq!(names("moller"), ["dsu:Søren Møller", "fide:Møller, Søren", "fide:Moller, Bo"]);
        assert_eq!(names("Møller bo"), ["fide:Moller, Bo"]);
        // An ID finds the player on their own list and on the list that gives it as a FIDE ID.
        assert_eq!(names("1401234"), ["dsu:Søren Møller", "fide:Møller, Søren"]);
        assert_eq!(names("12345"), ["dsu:Søren Møller"]);
        assert!(names("%").is_empty());
        // A list imported again replaces what it had.
        assert_eq!(import(&db, "fide", [p("1503014", "Carlsen, Magnus", Some(2840))]).unwrap(), 1);
        assert_eq!(names("moller"), ["dsu:Søren Møller"]);
        let l = lists(&db).unwrap();
        assert_eq!(l.iter().map(|i| (i.list.as_str(), i.players)).collect::<Vec<_>>(), [("dsu", 1), ("fide", 1)]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_list_cannot_forge_a_line_with_a_control_character() {
        let d = std::env::temp_dir().join(format!("bragd-lists-control-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let db = d.join("rating-lists.sqlite");
        import(&db, "nzcf-ratings", [Player { federation: "NZ\nL".into(), ..p("1\r", "Bo\n001    9 Forged", Some(1500)) }]).unwrap();
        let got = search(&db, "bo").unwrap();
        assert_eq!((got[0].player.name.as_str(), got[0].player.id.as_str(), got[0].player.federation.as_str()), ("Bo 001    9 Forged", "1 ", "NZ L"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_packed_list_that_unpacks_to_too_much_is_refused() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("bragd-lists-bomb-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let list = List { size: 1_000, ..LISTS[0] };
        let zip_of = |text: &[u8]| {
            let path = d.join("players_list.zip");
            let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            z.start_file("players_list_foa.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text).unwrap();
            z.finish().unwrap();
            path
        };
        let head = b"ID Number      Name                                                         Fed Sex Tit  WTit OTit           FOA SRtng SGm SK RRtng RGm Rk BRtng BGm BK B-day Flag\n";
        let row = b"1503014        Carlsen, Magnus                                              NOR M   GM                             2830  0   10 2800 0   20 2880 0   20 1990  \n";
        let mut n = 0;
        let small = zip_of(&[&head[..], &row[..]].concat());
        read(&list, &small, &mut |_| { n += 1; Ok(()) }).unwrap();
        assert_eq!(n, 1);
        // Twenty-one thousand bytes of rows from a list of a thousand: refused before reading.
        let big = zip_of(&[&head[..], &row.repeat(21_000 / row.len() + 1)].concat());
        assert!(read(&list, &big, &mut |_| Ok(())).is_err());
        // The same with the zip claiming it unpacks to 100 bytes: what comes out is counted.
        let mut bytes = std::fs::read(&big).unwrap();
        for (sig, at) in [(b"PK\x03\x04", 22), (b"PK\x01\x02", 24)] {
            let i = bytes.windows(4).position(|w| w == sig).unwrap() + at;
            bytes[i..i + 4].copy_from_slice(&100u32.to_le_bytes());
        }
        std::fs::write(&big, bytes).unwrap();
        let mut n = 0;
        assert!(read(&list, &big, &mut |_| { n += 1; Ok(()) }).is_err());
        assert!(n < 150, "{n} rows read");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tournament_takes_the_national_list_most_of_its_players_are_on() {
        let d = std::env::temp_dir().join(format!("bragd-lists-national-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let db = d.join("rating-lists.sqlite");
        assert_eq!(national(&db, &[("12345", "")]).unwrap(), None, "no file: no national ratings");
        import(&db, "fide-ratings", [p("1401234", "Møller, Søren", Some(1900)), p("12345", "Someone, Else", Some(2000))]).unwrap();
        import(&db, "dsu-ratings", [Player { fide_id: "1401234".into(), ..p("12345", "Søren Møller", Some(1950)) }, p("777", "Bo Hansen", None), p("888", "Ib Holm", Some(1600))]).unwrap();
        import(&db, "ecf-ratings", [p("777", "Bo English", Some(1700))]).unwrap();
        // Søren by his FIDE ID, Bo and Ib by theirs; the guest is on no list.
        let players = [("", "1401234"), ("777", ""), ("888", ""), ("", "")];
        let n = national(&db, &players).unwrap().unwrap();
        assert_eq!(n.federation, "DEN", "three on DSU's list beat one on ECF's; FIDE's own list never counts");
        assert_eq!(n.players, [Some(("12345".into(), 1950)), Some(("777".into(), 0)), Some(("888".into(), 1600)), None]);
        // A tie goes to the list first in LISTS.
        assert_eq!(national(&db, &[("777", "")]).unwrap().unwrap().federation, "DEN");
        assert_eq!(national(&db, &[("", ""), ("999", "")]).unwrap(), None, "nobody found: no national ratings");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A name search asks the name index, not every player: on FIDE's whole list (1.95 M
    /// players, 311 MB) a scan took some 7.8 M SQLite steps for each search.
    #[test]
    fn a_name_search_does_not_read_every_player() {
        let d = std::env::temp_dir().join(format!("bragd-lists-work-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let db = d.join("rating-lists.sqlite");
        let many = (0..20_000).map(|i| p(&i.to_string(), &format!("Player{i}, Name{}", i % 97), Some(1000 + i % 1500)));
        import(&db, "fide", many.chain([p("1503014", "Carlsen, Magnus", Some(2830))])).unwrap();
        let mut c = Connection::open(&db).unwrap();
        let steps = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counted = steps.clone();
        c.progress_handler(1, Some(move || {
            counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            false
        }))
        .unwrap();
        let found = search_on(&c, "magnus carl").unwrap();
        assert_eq!(found.iter().map(|f| f.player.name.as_str()).collect::<Vec<_>>(), ["Carlsen, Magnus"]);
        // A scan is four steps or more for each of the 20,001 players.
        let steps = steps.load(std::sync::atomic::Ordering::Relaxed);
        assert!(steps < 2_000, "{steps} steps");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn parsed(format: Format, bytes: &[u8]) -> Vec<Player> {
        let mut out = vec![];
        parse(format, &mut &bytes[..], &mut |p| {
            out.push(p);
            Ok(())
        })
        .unwrap();
        out
    }

    /// FIDE's header and two lines as FIDE writes them, columns where its header puts them.
    const FIDE: &str = "ID Number      Name                                                         Fed Sex Tit  WTit OTit           FOA SRtng SGm SK RRtng RGm Rk BRtng BGm BK B-day Flag\r\n\
1503014        Carlsen, Magnus                                              NOR M   GM                           2830  0   10 2780  0   20 2880  0   20 1990      \r\n\
10688862       Abdel Maabod, Hoda                                           EGY F                                0     0   0  0     0   0  0     0   0  2009  w   \r\n";

    #[test]
    fn fide_and_the_users_own_federation_are_suggested_first() {
        let first = |tags: &[&str]| -> Vec<&str> {
            let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
            LISTS.iter().filter(|l| l.suggested(&tags)).map(|l| l.name).collect()
        };
        assert_eq!(first(&[]), ["FIDE"]);
        assert_eq!(first(&["da"]), ["FIDE", "DSU"], "Danish points to Denmark");
        assert_eq!(first(&["en-GB", "en_GB.UTF-8"]), ["FIDE", "ECF"]);
        assert_eq!(first(&["fr-CA"]), ["FIDE", "CFC"]);
        assert_eq!(first(&["sv_FI.UTF-8"]), ["FIDE", "SShL"], "a Finland-Swede by the region");
        assert_eq!(first(&["fi"]), ["FIDE", "SShL"]);
        assert_eq!(first(&["en-NZ"]), ["FIDE", "NZCF"]);
        assert_eq!(first(&["sv_SE.UTF-8"]), ["FIDE", "SSF"]);
        assert_eq!(first(&["cs"]), ["FIDE", "ŠSČR"]);
        assert_eq!(first(&["de-DE", "en-US"]), ["FIDE"], "no federation of Germany's or the USA's yet");
        assert!(LISTS.iter().all(|l| l.title().contains(l.name)), "every full name carries its short one");
    }

    #[test]
    fn the_fide_list_is_read_by_its_header_columns() {
        let ps = parsed(Format::FideTxt, FIDE.as_bytes());
        assert_eq!(ps.len(), 2);
        let c = &ps[0];
        assert_eq!((c.id.as_str(), c.name.as_str(), c.federation.as_str(), c.title.as_str()), ("1503014", "Carlsen, Magnus", "NOR", "GM"));
        assert_eq!((c.rating, c.rapid, c.blitz, c.born, c.fide_id.as_str()), (Some(2830), Some(2780), Some(2880), Some(1990), "1503014"));
        // Unrated: no rating rather than 0.
        assert_eq!((ps[1].rating, ps[1].title.as_str(), ps[1].born), (None, "", Some(2009)));
        // One Latin-1 byte in a name shifts no column after it.
        let latin: Vec<u8> = FIDE.replacen("Carlsen, Magnus", "Carls#n, Magnus", 1).bytes().map(|b| if b == b'#' { 0xe9 } else { b }).collect();
        let c = &parsed(Format::FideTxt, &latin)[0];
        assert_eq!((c.name.as_str(), c.federation.as_str(), c.title.as_str(), c.rating, c.born), ("Carlsén, Magnus", "NOR", "GM", Some(2830), Some(1990)));
    }

    #[test]
    fn the_dsu_list_is_read_in_latin_1_with_both_numbers() {
        let mut bytes = b"\"\"\r\n\"Nr\";\"F\xf8dt\";\"Alder\";\"Navn\";\"Klub\";\"Titel\";\"Rat.\";\"Hur.\";\"Lyn\";\"Fide\";\"Nr\";\"K\"\r\n".to_vec();
        bytes.extend_from_slice(b"\"100602738\";\"2004\";\"22\";\"S\xf8ren M\xf8ller\";\"Skakklubben; \xc5rhus\";\"FM\";\"2262\";\"2180\";\"\";\"2262\";\"12923044\";\"10\"\r\n");
        let ps = parsed(Format::DsuCsv, &bytes);
        assert_eq!(ps.len(), 1);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.club.as_str(), p.title.as_str(), p.federation.as_str()), ("100602738", "Søren Møller", "Skakklubben; Århus", "FM", "DEN"));
        assert_eq!((p.rating, p.rapid, p.blitz, p.born, p.fide_id.as_str()), (Some(2262), Some(2180), None, Some(2004), "12923044"));
    }

    #[test]
    fn the_ecf_list_is_read_with_quoted_names() {
        let csv = "ECF_code,full_name,member_no,FIDE_no,gender,nation,original_standard,standard_original_category,revised_standard,standard_revised_category,original_rapid,rapid_original_category,revised_rapid,rapid_revised_category,original_blitz,blitz_original_category,revised_blitz,blitz_revised_category,club_code,club_name,title\n\
100057D,\"Kennaugh, Charles W\",24424,400815,M,ENG,2110,,2118,K,,,,,,,,,7ATT,Atticus,FM\n";
        let ps = parsed(Format::EcfCsv, csv.as_bytes());
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.federation.as_str(), p.club.as_str(), p.title.as_str(), p.fide_id.as_str()), ("100057D", "Kennaugh, Charles W", "ENG", "Atticus", "FM", "400815"));
        assert_eq!((p.rating, p.rapid), (Some(2118), None));
    }

    #[test]
    fn the_cfc_list_skips_its_date_row_and_reads_0_as_none() {
        let csv = "cfc_id,name_first,name_last,cfc_expiry,cfc_rating,cfc_rating_rapid,fide_id,city,province,sex\r\n\
-100,2026-10-29,,,,,,,,\r\n\
100027,Philip G.,Haley,2019-01-01,1758,1700,2604442,North York,ON,M\r\n\
100120,Wilson,Neil,2099-12-01,0,0,0,\"Dallas, TX\",US,M\r\n";
        let ps = parsed(Format::CfcCsv, csv.as_bytes());
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.federation.as_str(), p.fide_id.as_str()), ("100027", "Haley, Philip G.", "CAN", "2604442"));
        assert_eq!((p.rating, p.rapid), (Some(1758), Some(1700)));
        assert_eq!((ps[1].rating, ps[1].fide_id.as_str()), (None, ""));
    }

    #[test]
    fn the_finnish_list_is_read_in_latin_1_with_its_trailing_separator() {
        let csv = b"id;fide_id;titteli;sukunimi;etunimi;seura;selo;selopelej\xe4;selovuosi;pelo;pelopelej\xe4;pelovuosi;elo;sukupuoli;kansallisuus;syntvuosi;lisenssi;\r\n\
1;504599;ME;Aakio;Seppo;LauttSSK;2004;954;2026;2099;2629;2026;2017;M;FIN;1954;L;\r\n\
2;;;\xc4kr\xf6;Erica;KOULU/;1446;7;;;;;;F;FIN;;;\r\n";
        let ps = parsed(Format::FinCsv, csv);
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.club.as_str(), p.title.as_str(), p.federation.as_str(), p.fide_id.as_str()), ("1", "Aakio, Seppo", "LauttSSK", "ME", "FIN", "504599"));
        assert_eq!((p.rating, p.rapid, p.born), (Some(2004), Some(2099), Some(1954)));
        assert_eq!((ps[1].name.as_str(), ps[1].rapid, ps[1].born), ("Äkrö, Erica", None, None));
    }

    #[test]
    fn the_colombian_list_reads_its_national_rating_and_latin_1_names() {
        let ps = parsed(Format::FcaCsv, include_bytes!("../tests/fixtures/fca-elo.csv"));
        assert_eq!(ps.len(), 3);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.club.as_str(), p.title.as_str(), p.federation.as_str(), p.fide_id.as_str()), ("4430000", "Pérez Gómez, Juan Carlos", "VAL", "GM", "COL", "4430000"));
        assert_eq!((p.rating, p.rapid, p.blitz, p.born), (Some(2504), Some(2423), Some(2474), Some(2004)));
        // No FIDE ID, and one written after a no-break space.
        assert_eq!((ps[1].fide_id.as_str(), ps[1].rating, ps[1].rapid, ps[1].born), ("", Some(1453), None, Some(2004)));
        assert_eq!((ps[2].fide_id.as_str(), ps[2].born), ("144455000", None));
    }

    #[test]
    fn the_dutch_list_is_read_in_latin_1_with_no_fide_id() {
        let ps = parsed(Format::KnsbCsv, include_bytes!("../tests/fixtures/knsb-klassiek.csv"));
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.title.as_str(), p.federation.as_str(), p.fide_id.as_str()), ("8123456", "Daniëls, Johan", "FM", "NED", ""));
        assert_eq!((p.rating, p.born), (Some(2287), Some(1979)));
        assert_eq!((ps[1].name.as_str(), ps[1].rating, ps[1].born), ("'t Hart, Anna", None, Some(2012)));
    }

    #[test]
    fn the_dutch_rapid_and_blitz_lists_join_the_classical_one_by_knsb_number() {
        let d = std::env::temp_dir().join(format!("bragd-lists-knsb-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let files: Vec<PathBuf> = [&include_bytes!("../tests/fixtures/knsb-klassiek.csv")[..], include_bytes!("../tests/fixtures/knsb-rapid.csv"), include_bytes!("../tests/fixtures/knsb-snel.csv")]
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let f = d.join(format!("{i}.csv"));
                std::fs::write(&f, b).unwrap();
                f
            })
            .collect();
        let knsb = LISTS.iter().find(|l| l.id == "knsb-ratings").unwrap();
        assert_eq!(knsb.also.len() + 1, files.len());
        let mut ps = vec![];
        read_all(knsb, &files, &mut |p| {
            ps.push(p);
            Ok(())
        })
        .unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        let got: Vec<_> = ps.iter().map(|p| (p.id.as_str(), p.rating, p.rapid, p.blitz)).collect();
        assert_eq!(got, [("8123456", Some(2287), Some(2201), Some(2150)), ("8000001", None, None, Some(1210)), ("8000002", None, Some(1650), None)]);
        assert_eq!(ps[2].name, "Jansen, Piet", "a player on the rapid list only comes too");
    }

    #[test]
    fn the_japanese_list_is_read_from_the_second_sheet_of_its_xlsx() {
        let d = std::env::temp_dir().join(format!("bragd-lists-jca-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("jca-ratings.xlsx");
        std::fs::write(&file, include_bytes!("../tests/fixtures/jca-ratings.xlsx")).unwrap();
        // An xlsx is a zip too: it must not be unpacked as a zipped list.
        let jca = LISTS.iter().find(|l| l.id == "jca-ratings").unwrap();
        let mut ps = vec![];
        read(jca, &file, &mut |p| {
            ps.push(p);
            Ok(())
        })
        .unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.federation.as_str()), ("N07920247", "Yamada Taro", "JPN"));
        assert_eq!((p.rating, p.rapid), (Some(1834), Some(1702)));
        assert_eq!((ps[1].rating, ps[1].rapid), (None, Some(1450)));
    }

    #[test]
    fn the_greek_list_is_read_from_its_excel_file_with_its_own_header_case() {
        let ps = parsed(Format::LokXls, include_bytes!("../tests/fixtures/eso-ratings.xls"));
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.federation.as_str(), p.club.as_str(), p.fide_id.as_str()), ("12345", "ΠΑΠΑΔΟΠΟΥΛΟΣ, ΓΙΩΡΓΟΣ", "GRE", "Σ.Ο. Αθηνών", "4201234"));
        // The birthday is written `YYYY/MM/DD`.
        assert_eq!((p.rating, p.born), (Some(2104), Some(1990)));
        assert_eq!((ps[1].rating, ps[1].fide_id.as_str(), ps[1].born), (None, "", Some(2011)));
    }

    #[test]
    fn a_list_is_found_by_its_link_in_a_feed() {
        let rss = r#"<item><content:encoded><![CDATA[<p><a href="https://japanchess.org/wp-content/uploads/2026/11/2026-12-01.xlsx">2026-12-01</a></p>]]></content:encoded></item><item><content:encoded><![CDATA[<a href="https://japanchess.org/wp-content/uploads/2026/10/2026-11-01.xlsx">x</a>]]></content:encoded></item>"#;
        assert_eq!(file_link(rss, "/wp-content/uploads/", ".xlsx").as_deref(), Some("https://japanchess.org/wp-content/uploads/2026/11/2026-12-01.xlsx"));
    }

    #[test]
    fn a_monthly_file_is_found_by_its_link_on_the_page() {
        let html = r#"<a href="https://x.co/ELO/Elo_Nac_COL_noviembre_2026.xlsx">xlsx</a> <a href='/ELO/rel.csv'>rel</a> <a href="https://x.co/wp-content/uploads/documentos-fca/ELO/EloNov.CSV">csv</a> <a href="https://x.co/ELO/EloOct.csv">old</a>"#;
        assert_eq!(file_link(html, "/ELO/", ".csv").as_deref(), Some("https://x.co/wp-content/uploads/documentos-fca/ELO/EloNov.CSV"));
        assert_eq!(file_link(html, "/NONE/", ".csv"), None);
        assert_eq!(file_link("<p>no links</p>", "/ELO/", ".csv"), None);
    }

    #[test]
    fn the_new_zealand_list_is_read_from_its_json() {
        let json = r#"[{"surname": "Abbott", "name": "Isaac", "fed": "NZL", "year": "2007", "title": "", "fide": "4326350", "nzcf": "20069", "club": "", "nzcf_standard": "1544", "nzcf_rapid": "1410", "fide_standard": "1730", "fide_rapid": "1598"}, {"surname": "Chow", "name": "Marcus", "fed": "NZL", "year": "2014", "title": "", "fide": "0", "nzcf": "20712", "club": "NS", "nzcf_standard": "", "nzcf_rapid": "1144", "fide_standard": "0", "fide_rapid": "1578"}]"#;
        let ps = parsed(Format::NzJson, json.as_bytes());
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.federation.as_str(), p.fide_id.as_str()), ("20069", "Abbott, Isaac", "NZL", "4326350"));
        assert_eq!((p.rating, p.rapid, p.born), (Some(1544), Some(1410), Some(2007)));
        assert_eq!((ps[1].rating, ps[1].club.as_str(), ps[1].fide_id.as_str()), (None, "NS", ""));
    }

    #[test]
    fn the_swedish_list_is_read_from_its_json() {
        let json = r#"[{"id": 565903, "firstName": "Mattias", "lastName": "Aalbers", "birthdate": "1991", "sex": 0, "fideid": 1767607, "country": "Sverige", "club": "Överhärde SK", "clubId": 38369, "elo": {"rating": 1566, "title": "", "date": "2026-11-01", "k": 40, "rapidRating": 0, "rapidk": 0, "blitzRating": 1490, "blitzK": 0}, "lask": null}, {"id": 7, "firstName": "Anna", "lastName": "Berg", "birthdate": null, "sex": 1, "fideid": null, "country": "Sverige", "club": null, "clubId": null, "elo": null, "lask": null}]"#;
        let ps = parsed(Format::SsfJson, json.as_bytes());
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.federation.as_str(), p.club.as_str(), p.fide_id.as_str()), ("565903", "Aalbers, Mattias", "SWE", "Överhärde SK", "1767607"));
        assert_eq!((p.rating, p.rapid, p.blitz, p.born), (Some(1566), None, Some(1490), Some(1991)));
        assert_eq!((ps[1].name.as_str(), ps[1].rating, ps[1].fide_id.as_str(), ps[1].born), ("Berg, Anna", None, "", None));
    }

    #[test]
    fn the_czech_list_is_read_from_its_excel_file() {
        let ps = parsed(Format::LokXls, include_bytes!("../tests/fixtures/lok_sm_cz.xls"));
        assert_eq!(ps.len(), 2);
        let p = &ps[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.federation.as_str(), p.club.as_str(), p.fide_id.as_str()), ("56977", "Abbasov Parvin", "CZE", "Šachový klub Praha 4", "23760486"));
        assert_eq!((p.rating, p.born), (Some(1567), Some(1988)));
        assert_eq!((ps[1].rating, ps[1].title.as_str(), ps[1].fide_id.as_str()), (None, "FM", ""));
    }

    #[test]
    fn a_crafted_excel_file_is_refused_without_a_crash() {
        // RUSTSEC-2026-0628: a sheet offset past the end of the stream made calamine panic.
        let mut bytes = include_bytes!("../tests/fixtures/lok_sm_cz.xls").to_vec();
        let at = bytes.windows(4).position(|w| w == [0x85, 0x00, 17, 0x00]).expect("the fixture has a BoundSheet8 record") + 4;
        bytes[at..at + 4].copy_from_slice(&0x7fff_ffffu32.to_le_bytes());
        assert!(parse(Format::LokXls, &mut &bytes[..], &mut |_| Ok(())).is_err());
    }

    #[test]
    fn a_zipped_list_is_read_from_its_text_file_into_the_lists() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("bragd-lists-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let zip = d.join("players_list.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        w.start_file("players_list_foa.txt", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(FIDE.as_bytes()).unwrap();
        w.finish().unwrap();
        let db = d.join("rating-lists.sqlite");
        assert_eq!(import_with(&db, "fide-ratings", |each| read(&LISTS[0], &zip, each)).unwrap(), 2);
        assert_eq!(search(&db, "carlsen").unwrap()[0].player.rating, Some(2830));
        let _ = std::fs::remove_dir_all(&d);
    }
    /// Importing a small list beside a big one touches the small list's players, not the big
    /// one's: the name index is not built again over every list.
    #[test]
    fn importing_a_small_list_does_not_read_a_big_one() {
        let d = std::env::temp_dir().join(format!("bragd-lists-import-work-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let db = d.join("rating-lists.sqlite");
        let steps_for = |big: u32| {
            let _ = std::fs::remove_file(&db);
            import(&db, "fide-ratings", (0..big).map(|i| p(&i.to_string(), &format!("Player{i}, Name{}", i % 97), Some(1000 + i % 1500)))).unwrap();
            import(&db, "dsu-ratings", [p("1", "Møller, Søren", Some(1900))]).unwrap();
            let mut c = open(&db).unwrap();
            let steps = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let counted = steps.clone();
            c.progress_handler(1, Some(move || {
                counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                false
            }))
            .unwrap();
            import_on(&mut c, "dsu-ratings", |each| {
                // While the download is read, the file is free for another writer.
                let other = Connection::open(&db).unwrap();
                other.busy_timeout(std::time::Duration::ZERO).unwrap();
                other.execute_batch("BEGIN IMMEDIATE; ROLLBACK;").unwrap();
                (0..10).try_for_each(|i| each(p(&format!("d{i}"), &format!("Dansk{i}, Spiller"), Some(1500))))
            })
            .unwrap();
            c.progress_handler(1, None::<fn() -> bool>).unwrap();
            // The index still finds both lists' players, and no longer the one the DSU list dropped.
            assert_eq!(search_on(&c, "spiller dansk3").unwrap().len(), 1);
            assert_eq!(search_on(&c, "player0 name0").unwrap()[0].player.id, "0");
            assert!(search_on(&c, "moller").unwrap().is_empty());
            c.execute("INSERT INTO names (names) VALUES ('integrity-check')", []).unwrap();
            steps.load(std::sync::atomic::Ordering::Relaxed)
        };
        let (small, big) = (steps_for(100), steps_for(20_000));
        // A rebuild reads every one of the 20,000 players: many steps for each.
        assert!(big < small * 2, "{small} steps beside 100 players, {big} beside 20,000");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Each column is found by its name once per file, not once per player.
    #[test]
    fn columns_are_found_by_name_once_per_file() {
        let row = FIDE.lines().nth(1).unwrap();
        let fide = std::iter::once(FIDE.lines().next().unwrap()).chain(std::iter::repeat_n(row, 1000)).collect::<Vec<_>>().join("\n");
        let dsu = format!("\"\"\n\"Nr\";\"Navn\";\"Klub\";\"Titel\";\"Rat.\";\"Hur.\";\"Lyn\";\"Født\";\"Nr\"\n{}", "\"1\";\"Bo\";\"K\";\"\";\"1500\";\"\";\"\";\"2000\";\"2\"\n".repeat(1000));
        for (format, text) in [(Format::FideTxt, fide), (Format::DsuCsv, dsu)] {
            LOOKUPS.set(0);
            assert_eq!(parsed(format, text.as_bytes()).len(), 1000);
            assert!(LOOKUPS.get() <= 20, "{:?}: {} lookups", format, LOOKUPS.get());
        }
    }

}

