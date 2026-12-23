//! F1 → Features: every feature, with a line on what it does, two or three questions answered,
//! and its docs page ("Show me"). The texts are `feature.<id>.title`, `.what`, `.q1`/`.a1` …
//! and `.tip` (its Tip, `tips`) in the locales.

use serde::Serialize;

/// A feature: its id (its texts' key), its docs page under `docs/`, where its Tip's *Show me*
/// goes, and the Game families it concerns.
pub struct Feature {
    pub id: &'static str,
    pub docs: &'static str,
    /// `settings:<area>`, `item:<sidebar item>` (of the first Family shown that has it),
    /// `page:<page>` for a page of its own in the sidebar (`page:clubs`), or
    /// `online:<server>:<family>` for Play online on a server.
    pub open: &'static str,
    /// The Families it concerns; none: every user. Its tour card and Tip show only to someone
    /// with one of them on.
    pub families: &'static [&'static str],
    /// It needs a Bragd server address: until one is set, F1, its tour card and its Tip leave
    /// it out, as the page it is on is hidden.
    pub server: bool,
}

const fn f(id: &'static str, docs: &'static str, open: &'static str) -> Feature {
    Feature { id, docs, open, families: &[], server: false }
}

const fn only(id: &'static str, docs: &'static str, open: &'static str, families: &'static [&'static str]) -> Feature {
    Feature { id, docs, open, families, server: false }
}

/// A part of *Play with Friends*: for the Families the Bragd server plays, once it has an address.
const fn friends(id: &'static str) -> Feature {
    Feature { id, docs: "online/play-with-friends.md", open: "settings:online", families: &["chess", "xiangqi", "shogi", "go", "draughts", "tafl", "backgammon", "ur", "senet"], server: true }
}

/// A feature of the Bragd server with a docs page of its own, opened on Play with Friends.
const fn on_server(id: &'static str, docs: &'static str) -> Feature {
    Feature { id, docs, open: "page:friends", ..friends(id) }
}

/// Where "Show me" opens a feature's page.
pub const DOCS: &str = "https://github.com/mwo-dk/bragd/blob/master/docs/";

/// Every feature, in the order of `docs/README.md`, with its texts in every language.
pub const FEATURES: &[Feature] = &[
    f("wizard", "getting-started/first-start.md", "settings:overview"),
    f("families", "getting-started/game-families.md", "settings:families"),
    f("back", "getting-started/navigation.md", "page:help"),
    f("keys", "getting-started/keyboard.md", "item:play"),
    f("tips", "getting-started/tips.md", "settings:tips"),
    f("play", "play/against-yourself.md", "item:play"),
    only("ur", "play/ur.md", "item:play", &["ur"]),
    only("ur_solved", "play/ur.md", "item:engines", &["ur"]),
    only("forced", "play/against-yourself.md", "settings:look", &["backgammon", "ur", "senet"]),
    f("learn", "play/learn.md", "item:rules"),
    f("walkthroughs", "getting-started/learn-the-app.md", "page:help"),
    only("online", "online/playing-online.md", "online:lichess:chess", &["chess"]),
    only("lishogi", "online/lishogi.md", "online:lishogi:shogi", &["shogi"]),
    only("ogs", "online/ogs.md", "online:ogs:go", &["go"]),
    friends("friends"),
    friends("chat"),
    friends("calls"),
    f("databases", "knowledge/foreign-databases.md", "item:databases"),
    only("senet_files", "knowledge/game-records.md", "item:databases", &["senet"]),
    only("ur_files", "knowledge/game-records.md", "item:databases", &["ur"]),
    only("backgammon_files", "knowledge/game-records.md", "item:databases", &["backgammon"]),
    only("tafl_files", "knowledge/game-records.md", "item:databases", &["tafl"]),
    f("players", "knowledge/players.md", "item:databases"),
    f("parquet", "knowledge/parquet-export.md", "item:databases"),
    f("disk", "knowledge/disk-watch.md", "settings:knowledge"),
    f("positions", "knowledge/position-store.md", "settings:knowledge"),
    f("model", "knowledge/language-model.md", "settings:model"),
    f("peers", "peers/peers.md", "settings:peers"),
    f("sharing", "peers/sharing.md", "settings:peers"),
    f("helper", "knowledge/helper.md", "settings:knowledge"),
    f("engines", "engines/engines.md", "item:engines"),
    f("analyse", "engines/analyse.md", "item:analyse"),
    only("annotations", "engines/review.md", "item:analyse", &["chess", "xiangqi", "shogi", "go", "draughts", "ur"]),
    only("commentary", "engines/commentary.md", "item:analyse", &["chess", "xiangqi", "shogi", "go", "draughts", "backgammon"]),
    only("matches", "engines/matches.md", "item:matches", &["chess", "xiangqi", "shogi", "go", "draughts", "backgammon"]),
    only("tablebases", "engines/tablebases.md", "item:tablebases", &["chess"]),
    only("background", "engines/background-analysis.md", "item:databases", &["chess", "xiangqi", "shogi", "go", "draughts", "backgammon"]),
    f("clubs", "clubs/clubs.md", "page:clubs"),
    f("tournaments", "clubs/tournaments.md", "page:clubs"),
    f("leagues", "clubs/leagues.md", "page:clubs"),
    on_server("online_tournaments", "clubs/online-tournaments.md"),
    on_server("side_boards", "clubs/online-tournaments.md"),
    on_server("arenas", "clubs/arenas.md"),
    on_server("berserk", "clubs/arenas.md#berserk"),
    on_server("open_arenas", "clubs/open-arenas.md"),
    f("themes", "look/themes.md", "settings:look"),
    f("update", "reference/privacy.md", "settings:privacy"),
];

/// The feature `id`.
pub fn find(id: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.id == id)
}

/// Whether the feature `f` shows to the user of `cfg` in F1, its tour card and its Tip: it
/// concerns one of their Families, and what it needs to be reached is there.
pub fn shown(cfg: &crate::config::Config, f: &Feature) -> bool {
    concerns(cfg, f.families) && (!f.server || !cfg.bragd_server().is_empty())
}

/// Whether what concerns `families` shows to the user of `cfg`: it names none, or one of them
/// is on. For tour cards, Tips and changelog rows alike.
pub fn concerns(cfg: &crate::config::Config, families: &[&str]) -> bool {
    families.is_empty() || families.iter().any(|f| cfg.family_shown(f))
}

/// The Families a changelog row names in its `<!-- families: chess, go -->` marker; none when
/// it has no marker (it concerns everyone).
pub fn row_families(row: &str) -> Vec<&str> {
    row.split("<!--")
        .filter_map(|m| m.split("-->").next()?.trim().strip_prefix("families:"))
        .flat_map(|list| list.split(',').map(str::trim).filter(|f| !f.is_empty()))
        .collect()
}

/// A feature as F1 shows it, in the current language.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Entry {
    pub id: &'static str,
    pub title: String,
    pub what: String,
    /// The questions with their answers.
    pub qa: Vec<(String, String)>,
    pub url: String,
}

/// The text `key`, or none when there is no such text.
fn text(key: &str) -> Option<String> {
    let s = crate::i18n::tr(key, &[]);
    (s != key).then_some(s)
}

pub fn entry(f: &Feature) -> Entry {
    let t = |k: &str| text(&format!("feature.{}.{k}", f.id)).unwrap_or_default();
    Entry {
        id: f.id,
        title: t("title"),
        what: t("what"),
        qa: (1..=5)
            .map_while(|i| {
                Some((
                    text(&format!("feature.{}.q{i}", f.id))?,
                    t(&format!("a{i}")),
                ))
            })
            .collect(),
        url: format!("{DOCS}{}", f.docs),
    }
}

/// `s` in lower case without accents, so "grunfeld" finds "Grünfeld" and "senet" "sénet".
/// shortcut: folds Latin letters only (Latin-1 and Latin Extended-A, plus ß); take Unicode
/// decomposition when a language with other marks needs it.
pub fn fold(s: &str) -> String {
    const FROM: &str =
        "àáâãäåāăąçćĉċčďđèéêëēĕėęěĝğġģĥħìíîïĩīĭįıĵķĺļľŀłñńņňòóôõöøōŏőŕŗřśŝşšţťŧùúûüũūŭůűųŵýÿŷźżž";
    const TO: &str =
        "aaaaaaaaacccccddeeeeeeeeegggghhiiiiiiiiijklllllnnnnooooooooorrrsssstttuuuuuuuuuuwyyyzzz";
    s.to_lowercase()
        .chars()
        .flat_map(|c| match c {
            'ß' => vec!['s', 's'],
            'æ' => vec!['a', 'e'],
            'œ' => vec!['o', 'e'],
            c => vec![
                FROM.chars()
                    .position(|f| f == c)
                    .and_then(|i| TO.chars().nth(i))
                    .unwrap_or(c),
            ],
        })
        .collect()
}

/// The features as F1 lists them to the user of `cfg` (none of a Family that is off), filtered
/// by `query`: each whose title, line, questions or answers hold every word of it, case and
/// accents aside.
pub fn list(cfg: &crate::config::Config, query: &str) -> Vec<Entry> {
    let words: Vec<String> = fold(query).split_whitespace().map(String::from).collect();
    FEATURES
        .iter()
        .filter(|f| shown(cfg, f))
        .map(entry)
        .filter(|e| {
            let hay = format!(
                "{} {} {}",
                e.title,
                e.what,
                e.qa.iter()
                    .map(|(q, a)| format!("{q} {a}"))
                    .collect::<String>()
            );
            let hay = fold(&hay);
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_each_has_a_title_a_line_and_questions() {
        let en = crate::i18n::catalogue(crate::i18n::REFERENCE);
        for f in FEATURES {
            for k in ["title", "what", "q1", "a1", "q2", "a2"] {
                assert!(
                    en.contains_key(&format!("feature.{}.{k}", f.id)),
                    "{}: no {k}",
                    f.id
                );
            }
        }
        let cfg = crate::config::Config::parse("[online]\nserver = \"https://bragd.example\"\n").unwrap();
        let all = list(&cfg, "");
        assert_eq!(all.len(), FEATURES.len());
        assert!(all.iter().all(|e| e.qa.len() >= 2 && !e.title.is_empty()));
        assert!(find("update").is_some());
        assert!(list(&cfg, "zzzz-nothing").is_empty());
        assert_eq!(list(&cfg, "DUPLICATE").len(), list(&cfg, "duplicate").len());
        assert!(
            !list(&cfg, "dúplicaté").is_empty(),
            "accents in the query are ignored"
        );
    }

    /// F1 leaves out what concerns only Families that are off: with only go on, no Ur, Lichess
    /// or Tablebases, but go's OGS and what concerns everyone.
    #[test]
    fn f1_lists_only_features_of_families_that_are_on() {
        let only_go = crate::config::Config::parse(
            "[online]\nserver = \"https://bragd.example\"\n[families.family]\nchess = false\nxiangqi = false\nshogi = false\ndraughts = false\ntafl = false\nbackgammon = false\nur = false\nsenet = false\n",
        )
        .unwrap();
        let ids: Vec<&str> = list(&only_go, "").iter().map(|e| e.id).collect();
        for gone in ["ur", "ur_solved", "online", "lishogi", "tablebases", "forced"] {
            assert!(!ids.contains(&gone), "{gone} shows with only go on");
        }
        for kept in ["ogs", "friends", "annotations", "play", "update"] {
            assert!(ids.contains(&kept), "{kept} is missing with go on");
        }
    }

    /// Without a Bragd server address, Play with Friends, Chat and Calls are not offered in F1,
    /// on a tour card, in What's new or as a Tip: their page is hidden. With one, they are.
    #[test]
    fn friends_show_only_once_a_bragd_server_is_set() {
        let none = crate::config::Config::default();
        let set = crate::config::Config::parse("[online]\nserver = \"https://bragd.example\"\n").unwrap();
        let ids = |cfg| list(cfg, "").iter().map(|e| e.id).collect::<Vec<_>>();
        let cards = |cfg| crate::tour::by_version(cfg).into_iter().flat_map(|(_, v)| v).map(|c| c.id).collect::<Vec<_>>();
        for id in ["friends", "chat", "calls"] {
            assert!(!ids(&none).contains(&id) && !cards(&none).contains(&id), "{id} offered with no server");
            assert!(ids(&set).contains(&id) && cards(&set).contains(&id), "{id} hidden with a server");
            assert!(!shown(&none, find(id).unwrap()) && shown(&set, find(id).unwrap()), "{id}: its Tip");
        }
        assert!(ids(&none).contains(&"ogs"), "other online play stays");
    }

    /// Every Family a Feature, a tour card (through its Feature) or a changelog row names is
    /// one Bragd knows; a misspelt one would hide it from everybody.
    #[test]
    fn features_name_only_known_families() {
        let known = |f: &str| bragd_games::Family::from_key(f).is_some();
        for f in FEATURES {
            assert!(f.families.iter().all(|x| known(x)), "{}: {:?}", f.id, f.families);
            assert!(["settings:", "item:", "page:clubs", "page:help", "page:friends", "online:"].iter().any(|p| f.open.starts_with(p)), "{}", f.id);
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../changelog.d");
        // After a release changelog.d/ may be gone: no rows, nothing to check.
        for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let row = std::fs::read_to_string(e.path()).unwrap();
            for f in row_families(&row) {
                assert!(known(f), "{}: unknown Family {f}", e.path().display());
            }
        }
        assert_eq!(row_families("| x | <!-- feature --> <!-- families: chess, go -->"), ["chess", "go"]);
        assert!(row_families("| x | <!-- feature --> <!-- tour: play -->").is_empty());
        assert!(!known("chesss"));

        let mut cfg = crate::config::Config::default();
        assert!(concerns(&cfg, &[]) && concerns(&cfg, &["chess"]));
        cfg.families.family.insert("chess".into(), false);
        assert!(concerns(&cfg, &[]) && !concerns(&cfg, &["chess"]) && concerns(&cfg, &["chess", "go"]));
    }

    /// What every user reads (the tour card, F1's line and the Tip of a Feature that names no
    /// Family) names no Family, nor an Engine or Source of one: an *Only go* user is not told of
    /// Stockfish or TWIC.
    #[test]
    fn features_for_everyone_name_no_family() {
        let named = ["stockfish", "katago", "pikafish", "twic"];
        let families: Vec<&str> = bragd_games::Family::ALL.iter().map(|f| f.key()).collect();
        let mut bad = vec![];
        for f in FEATURES.iter().filter(|f| f.families.is_empty()) {
            for key in [format!("tour.{}.text", f.id), format!("feature.{}.what", f.id), format!("feature.{}.tip", f.id)] {
                let text = crate::i18n::tr_in(crate::i18n::REFERENCE, &key);
                // "in one go" is not the game: Go is named with its capital.
                let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| *w != "go").map(str::to_lowercase).collect();
                if let Some(w) = words.iter().find(|w| families.contains(&w.as_str()) || named.contains(&w.as_str())) {
                    bad.push(format!("{key}: {w}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn features_search_ignores_case_and_accents() {
        assert_eq!(fold("Grünfeld"), "grunfeld");
        assert_eq!(fold("ÉCHECS Straße Æsir"), "echecs strasse aesir");
        assert_eq!(fold("Łódź"), "lodz");
        assert_eq!(fold("象棋"), "象棋", "other scripts stay as they are");
    }
}
