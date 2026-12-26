//! config.toml: what the user chose, by area. Every key has a default, so a missing file, area
//! or key means the default. A key or area this version does not know (a newer Bragd's) is
//! ignored and left in the file; a mistake in one area costs only that area (`Config::lenient`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::t;
use crate::themes::Theme;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// "auto" (the system's language, or the nearest one Bragd has) or a code such as "da",
    /// "en-AU" or "es-AR"; see `i18n::LANGUAGES`.
    pub language: String,
    pub look: LookConfig,
    pub families: FamiliesConfig,
    pub engines: EnginesConfig,
    pub tablebases: TablebasesConfig,
    pub knowledge: KnowledgeConfig,
    pub helper: HelperConfig,
    pub updates: UpdatesConfig,
    pub disk: DiskConfig,
    pub tips: TipsConfig,
    pub model: ModelConfig,
    pub analysis: AnalysisConfig,
    pub play: PlayConfig,
    pub peers: PeersConfig,
    pub online: OnlineConfig,
    /// The user's own Themes, `[themes.<name>]`: each colour not given is Racing green dark's. One
    /// named like a built-in Theme replaces it.
    pub themes: BTreeMap<String, Theme>,
    /// The areas config.toml gives that could not be used, each left at its default
    /// (`Config::lenient`): a notice names each one.
    #[serde(skip)]
    pub refused: Vec<Refused>,
}

/// An area of config.toml that could not be used: its name (empty for the whole file) and what
/// is wrong with it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Refused {
    pub area: String,
    pub problem: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookConfig {
    /// A Theme's name (`themes::BUILTIN`, or a `[themes.<name>]` table).
    pub theme: String,
    /// The chrome laid over the Theme (`themes::LOOKS`); empty: the Theme's own.
    pub look: String,
    /// `racing`, `slate`, `walnut`, or `match` for colours taken from the Theme.
    pub board_theme: String,
    /// The file dialog: `auto` (Coxswain's picker when it is on PATH, else the system's),
    /// `coxswain` or `system`.
    pub file_picker: String,
}

impl Default for LookConfig {
    fn default() -> Self {
        LookConfig {
            theme: "racing-green-dark".into(),
            look: String::new(),
            board_theme: "racing".into(),
            file_picker: "auto".into(),
        }
    }
}

/// Which Game families and Variants show. A missing key is on: only what was turned off is
/// written down.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FamiliesConfig {
    /// Family id -> on (`bragd_games::Family`).
    pub family: BTreeMap<String, bool>,
    /// Variant id -> on.
    pub variant: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnginesConfig {
    /// Pull a sealed container image for an Engine that is not installed.
    pub containers: bool,
    /// `auto` (podman, else docker), `podman` or `docker`.
    pub runtime: String,
    /// Engine name -> the program to run instead of the one found.
    pub paths: BTreeMap<String, String>,
    /// Variant key -> the engine it is played and analysed with; none: the first that runs.
    pub default: BTreeMap<String, String>,
    /// Engines added by their path: name -> the Game family they play (their program is in
    /// `paths`).
    pub added: BTreeMap<String, String>,
    /// Polyglot opening books (`.bin`) for chess, by path, shown in Play and Analyse.
    pub books: Vec<String>,
}

impl Default for EnginesConfig {
    fn default() -> Self {
        EnginesConfig {
            containers: true,
            runtime: "auto".into(),
            paths: BTreeMap::new(),
            default: BTreeMap::new(),
            added: BTreeMap::new(),
            books: vec![],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TablebasesConfig {
    /// The Syzygy folder; empty: the one in Bragd's data folder.
    pub path: String,
    /// Ask the Lichess tablebase API for a position the local tables do not cover. Off until the
    /// user turns it on: nothing leaves the machine unasked (`notices::tablebase_hint` offers it).
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeConfig {
    /// Where Libraries are kept; empty: the one in Bragd's data folder.
    pub library: String,
    /// Sources, the first winning a header conflict between Duplicates.
    pub source_priority: Vec<String>,
    /// How many times its own size a packed game file (`.pgn.zst`, `.pgn.bz2`, …) may unpack
    /// to: past that, an import or a Foreign database opened in place stops, taking it for a bomb. A Lichess month unpacks to about
    /// 7 times its size.
    pub max_unpack_ratio: u64,
}

impl Default for KnowledgeConfig {
    fn default() -> Self {
        KnowledgeConfig {
            library: String::new(),
            source_priority: vec!["twic".into(), "lichess-db".into()],
            max_unpack_ratio: MAX_UNPACK_RATIO,
        }
    }
}

/// `knowledge.max_unpack_ratio` unless set: a real game file unpacks to about 7 times its
/// size, a bomb of blank blocks to thousands.
pub const MAX_UNPACK_RATIO: u64 = 50;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperConfig {
    /// Start the Helper with the user's session, not only with a window.
    pub start_with_session: bool,
}

/// Disk watch's limits, in bytes; 0 is no limit. The Helper checks them on a schedule and
/// after each job, and warns when one is crossed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskConfig {
    /// The most everything Bragd keeps may take together.
    pub total: u64,
    /// Warn when the free space on a disk Bragd keeps things on falls below this.
    pub free_below: u64,
    /// The most one item may take, by its id in the Helper's disk report: `library:main.bragd`,
    /// `downloads:twic`, `helper`, `tablebases`, `image:<name>`, `cache`.
    pub items: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesConfig {
    /// Ask this copy's channel for a newer release at start and once a day.
    pub check: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        UpdatesConfig { check: true }
    }
}

/// Background analysis: the Helper's queue of positions for the Position store, and what this
/// machine allows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalysisConfig {
    /// Queue the positions of each Game opened from a Library or a Foreign database.
    pub open_games: bool,
    /// How deep each position of an opened Game is analysed.
    pub depth: u64,
    /// Engines run at once, each on one thread.
    pub threads: u64,
    /// It runs from this hour of the day, local time, 0 to 23 …
    pub from_hour: u64,
    /// … until this one, 1 to 24; the same hour as `from_hour` is any hour.
    pub until_hour: u64,
    /// It runs while the machine is on its battery too.
    pub on_battery: bool,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        AnalysisConfig { open_games: true, depth: 18, threads: 1, from_hour: 0, until_hour: 24, on_battery: false }
    }
}

impl AnalysisConfig {
    /// Whether it may run at `hour` (0 to 23): between `from_hour` and `until_hour`, across
    /// midnight when `until_hour` is the smaller.
    pub fn hour_allowed(&self, hour: u64) -> bool {
        let (from, until) = (self.from_hour % 24, self.until_hour % 24);
        match from.cmp(&until) {
            std::cmp::Ordering::Equal => true,
            std::cmp::Ordering::Less => (from..until).contains(&hour),
            std::cmp::Ordering::Greater => hour >= from || hour < until,
        }
    }

    /// Engines run at once: at least one, at most the machine's threads.
    pub fn engines(&self) -> usize {
        let most = std::thread::available_parallelism().map_or(1, |n| n.get());
        (self.threads as usize).clamp(1, most)
    }
}

/// Play (`play`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayConfig {
    /// In backgammon, Ur and senet, a throw that leaves one legal move plays it by itself.
    pub forced: bool,
}

impl Default for PlayConfig {
    fn default() -> Self {
        PlayConfig { forced: true }
    }
}

/// How often a Tip may show (`tips`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TipsConfig {
    /// "often" (once a day at most), "sometimes" (once a week at most) or "off".
    pub frequency: String,
}

impl Default for TipsConfig {
    fn default() -> Self {
        TipsConfig { frequency: "sometimes".into() }
    }
}

/// The language model (`bragd-model`): an OpenAI-compatible address. Off while `url` is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelConfig {
    /// Its base address, such as `http://localhost:11434/v1`.
    pub url: String,
    /// The model asked, by the id the server lists.
    pub name: String,
    /// The address the user agreed may receive positions and comments. An address off this
    /// machine is used only while it equals `url`.
    pub consent: String,
}

/// Peers (`bragd-peers`): the user's own machines, paired with a code. Off by default: the
/// Helper listens for them only while `on`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeersConfig {
    pub on: bool,
    /// The interface listened on, by its name; empty: the home network's addresses.
    pub interface: String,
}

/// The variable that sets the Bragd server's address ahead of Settings, for tests and staging.
pub const BRAGD_SERVER_VAR: &str = "BRAGD_FRIENDS_URL";

/// The Bragd server's address in a fresh config: its game service on the Hetzner host.
pub const DEFAULT_BRAGD_SERVER: &str = "https://bragd.mwo.dk";

/// Playing online (`bragd-online`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnlineConfig {
    /// A Lichess Game's chat is read and written in Bragd. Off by default.
    pub chat: bool,
    /// The Bragd server's address (its game service), [`DEFAULT_BRAGD_SERVER`] by default.
    /// Empty: *Play with Friends* stays hidden and nothing is asked of it.
    pub server: String,
    /// What a Bragd player's request to Chat does: `ask` shows it, `off` refuses it unseen.
    pub bragd_chat: String,
    /// A stranger's Chat lines have the words on the filter's list masked.
    pub bragd_filter: bool,
    /// What a Friend's request for voice, and for the camera, does in a Call: `ask` or `off`.
    pub bragd_voice: String,
    pub bragd_camera: String,
}

impl Default for OnlineConfig {
    fn default() -> Self {
        OnlineConfig { chat: false, server: DEFAULT_BRAGD_SERVER.into(), bragd_chat: "ask".into(), bragd_filter: true, bragd_voice: "ask".into(), bragd_camera: "ask".into() }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            language: "auto".into(),
            look: LookConfig::default(),
            families: FamiliesConfig::default(),
            engines: EnginesConfig::default(),
            tablebases: TablebasesConfig::default(),
            knowledge: KnowledgeConfig::default(),
            helper: HelperConfig::default(),
            updates: UpdatesConfig::default(),
            disk: DiskConfig::default(),
            tips: TipsConfig::default(),
            model: ModelConfig::default(),
            analysis: AnalysisConfig::default(),
            play: PlayConfig::default(),
            peers: PeersConfig::default(),
            online: OnlineConfig::default(),
            themes: BTreeMap::new(),
            refused: vec![],
        }
    }
}

/// `table[key]` into `slot`; a value that does not fit is named in `refused` and the default kept.
fn take<T: DeserializeOwned>(
    table: &toml::Table,
    key: &str,
    slot: &mut T,
    refused: &mut Vec<Refused>,
) {
    if let Some(v) = table.get(key) {
        match v.clone().try_into() {
            Ok(x) => *slot = x,
            Err(e) => refused.push(Refused {
                area: key.into(),
                problem: e.to_string().trim().to_string(),
            }),
        }
    }
}

/// config.toml's format: its top-level `format` key.
pub const FORMAT: crate::format::Toml = crate::format::Toml { file: "config.toml", migrations: &[] };

impl Config {
    /// The tablebase folder: the one set, else `tablebases` in Bragd's data folder.
    pub fn tablebase_folder(&self) -> Option<PathBuf> {
        let tb = self.tablebases.path.trim();
        if tb.is_empty() { Some(crate::dirs::app_data()?.join("tablebases")) } else { Some(PathBuf::from(tb)) }
    }

    pub fn path() -> Option<PathBuf> {
        Some(crate::dirs::app_config()?.join("config.toml"))
    }

    /// The user's config, the defaults when there is no file. A mistake costs only its area
    /// (`lenient`), and a file from a newer Bragd gives the defaults with a notice (`read`);
    /// only a file that cannot be read at all is an error.
    pub fn load() -> Result<Config, String> {
        match Config::path().map(std::fs::read_to_string) {
            Some(Ok(text)) => Ok(Config::read(&text)),
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("config: {e}")),
            _ => Ok(Config::default()),
        }
    }

    /// config.toml's `text`: read as far as it can be (`lenient`). One from a newer Bragd gives
    /// the defaults, named in `refused` so a notice says so; the file is never written over.
    pub fn read(text: &str) -> Config {
        FORMAT.upgrade(text).map_or_else(|e| Config::unreadable(e.to_string()), |t| Config::lenient(&t))
    }

    /// The defaults, with `problem` named in `refused` for the whole file.
    pub fn unreadable(problem: String) -> Config {
        let problem = problem.trim_end_matches('.').to_string();
        Config { refused: vec![Refused { area: String::new(), problem }], ..Config::default() }
    }

    /// `text` as a whole; unknown keys and areas are ignored.
    pub fn parse(text: &str) -> Result<Config, String> {
        toml::from_str(text).map_err(|e| format!("config: {e}"))
    }

    /// `text` read as far as it can be: each area with a mistake is left at its default and
    /// named in `refused`, the rest kept as the user set it. A file that is not TOML at all
    /// gives the defaults.
    pub fn lenient(text: &str) -> Config {
        if let Ok(c) = Config::parse(text) {
            return c;
        }
        let table: toml::Table = match text.parse() {
            Ok(t) => t,
            Err(e) => {
                let why = e.message().to_string();
                return Config {
                    refused: vec![Refused {
                        area: String::new(),
                        problem: t!("config.bad_toml", "why" => why),
                    }],
                    ..Config::default()
                };
            }
        };
        let mut c = Config::default();
        let mut refused = vec![];
        take(&table, "language", &mut c.language, &mut refused);
        take(&table, "look", &mut c.look, &mut refused);
        take(&table, "families", &mut c.families, &mut refused);
        take(&table, "engines", &mut c.engines, &mut refused);
        take(&table, "tablebases", &mut c.tablebases, &mut refused);
        take(&table, "knowledge", &mut c.knowledge, &mut refused);
        take(&table, "helper", &mut c.helper, &mut refused);
        take(&table, "updates", &mut c.updates, &mut refused);
        take(&table, "disk", &mut c.disk, &mut refused);
        take(&table, "tips", &mut c.tips, &mut refused);
        take(&table, "analysis", &mut c.analysis, &mut refused);
        take(&table, "model", &mut c.model, &mut refused);
        take(&table, "peers", &mut c.peers, &mut refused);
        take(&table, "online", &mut c.online, &mut refused);
        take(&table, "themes", &mut c.themes, &mut refused);
        c.refused = refused;
        c
    }

    /// `text` (a config.toml) with the value at `keys` (`["look", "theme"]`) set, its comments
    /// and layout kept.
    pub fn edit(text: &str, keys: &[&str], value: toml_edit::Value) -> Result<String, String> {
        let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("config: {e}"))?;
        let (last, parents) = keys.split_last().ok_or("config: no key")?;
        // Parents as tables or as inline tables (`family = { go = false }`): both parse.
        let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
        let mut inline = false;
        for k in parents {
            if table.get(k).is_none() {
                // A table cannot sit inside an inline one.
                let new = if inline {
                    toml_edit::Item::Value(toml_edit::InlineTable::new().into())
                } else {
                    let mut t = toml_edit::Table::new();
                    t.set_implicit(true);
                    toml_edit::Item::Table(t)
                };
                table.insert(k, new);
            }
            let item = table.get_mut(k).expect("there now");
            inline |= item.is_inline_table();
            table = item
                .as_table_like_mut()
                .ok_or_else(|| t!("config.not_a_table", "key" => k))?;
        }
        // Update in place where the key exists, so its comments stay.
        match table.get_mut(last).and_then(|i| i.as_value_mut()) {
            Some(old) => {
                let decor = old.decor().clone();
                *old = value;
                *old.decor_mut() = decor;
            }
            None => {
                table.insert(last, toml_edit::value(value));
            }
        }
        Ok(doc.to_string())
    }

    /// The settings `new_text` would save, where `old_text` is the file now: refused only when
    /// it has a mistake `old_text` did not have, so Settings still save while the user has not
    /// mended a mistake of their own yet.
    pub fn parse_saved(old_text: &str, new_text: &str) -> Result<Config, String> {
        Config::parse(new_text).or_else(|e| {
            let (old, new) = (Config::lenient(old_text), Config::lenient(new_text));
            let had = |r: &Refused| old.refused.iter().any(|o| o.area == r.area);
            if !new.refused.is_empty() && new.refused.iter().all(had) {
                Ok(new)
            } else {
                Err(e)
            }
        })
    }

    /// Sets one value in the user's config.toml and writes it; only what still parses is written.
    pub fn save_value(keys: &[&str], value: toml_edit::Value) -> Result<Config, String> {
        let path = Config::path().ok_or_else(|| t!("config.no_folder"))?;
        Config::save_value_at(&path, keys, value)
    }

    pub fn save_value_at(
        path: &std::path::Path,
        keys: &[&str],
        value: toml_edit::Value,
    ) -> Result<Config, String> {
        Config::save_values_at(path, vec![(keys, value)])
    }

    /// config.toml's text before a change is written: empty when there is no file. A file that
    /// cannot be read is an error, so it is never written over with a file made from nothing.
    fn read_saved(path: &std::path::Path) -> Result<String, String> {
        match std::fs::read_to_string(path) {
            Ok(t) => Ok(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("config: {e}")),
        }
    }

    /// Sets several values in one write: all of them, or none when one does not fit.
    pub fn save_values_at(path: &std::path::Path, values: Vec<(&[&str], toml_edit::Value)>) -> Result<Config, String> {
        let old = FORMAT.upgrade(&Config::read_saved(path)?).map_err(|e| e.to_string())?;
        let mut new = old.clone();
        for (keys, value) in values {
            new = Config::edit(&new, keys, value)?;
        }
        let cfg = Config::parse_saved(&old, &new)?;
        crate::fs::replace(path, new.as_bytes(), false).map_err(|e| format!("config: {e}"))?;
        Ok(cfg)
    }

    /// Takes the value at `keys` out of the user's config.toml (nothing when it is not there),
    /// the rest of the file and its comments kept.
    pub fn remove_value(keys: &[&str]) -> Result<Config, String> {
        let path = Config::path().ok_or_else(|| t!("config.no_folder"))?;
        Config::remove_value_at(&path, keys)
    }

    pub fn remove_value_at(path: &std::path::Path, keys: &[&str]) -> Result<Config, String> {
        let old = FORMAT.upgrade(&Config::read_saved(path)?).map_err(|e| e.to_string())?;
        let mut doc: toml_edit::DocumentMut = old.parse().map_err(|e| format!("config: {e}"))?;
        let (last, parents) = keys.split_last().ok_or("config: no key")?;
        let mut table: Option<&mut dyn toml_edit::TableLike> = Some(doc.as_table_mut());
        for k in parents {
            table = table.and_then(|t| t.get_mut(k)).and_then(|i| i.as_table_like_mut());
        }
        if let Some(t) = table {
            t.remove(last);
        }
        let new = doc.to_string();
        let cfg = Config::parse_saved(&old, &new)?;
        crate::fs::replace(path, new.as_bytes(), false).map_err(|e| format!("config: {e}"))?;
        Ok(cfg)
    }

    /// Writes Disk watch's limits to `[disk]` in the user's config.toml, its comments kept.
    pub fn save_disk(limits: &DiskConfig) -> Result<Config, String> {
        let path = Config::path().ok_or_else(|| t!("config.no_folder"))?;
        Config::save_disk_at(&path, limits)
    }

    /// `save_disk` to the file at `path`. An item limit no longer given is set to 0, no limit.
    pub fn save_disk_at(path: &std::path::Path, limits: &DiskConfig) -> Result<Config, String> {
        let old = Config::lenient(&Config::read_saved(path)?).disk;
        let n = |v: u64| toml_edit::Value::from(i64::try_from(v).unwrap_or(i64::MAX));
        let keys: Vec<[&str; 3]> = old.items.keys().chain(limits.items.keys()).map(|id| ["disk", "items", id.as_str()]).collect();
        let mut values: Vec<(&[&str], toml_edit::Value)> = vec![(&["disk", "total"], n(limits.total)), (&["disk", "free_below"], n(limits.free_below))];
        values.extend(keys.iter().map(|k| (&k[..], n(limits.items.get(k[2]).copied().unwrap_or(0)))));
        Config::save_values_at(path, values)
    }

    /// Whether the Family `id` is turned on.
    pub fn family_on(&self, id: &str) -> bool {
        self.families.family.get(id) != Some(&false)
    }

    /// Whether the Variant `id` shows: it and its Family are on.
    pub fn variant_on(&self, id: &str) -> bool {
        bragd_games::Variant::from_key(id).is_some_and(|v| self.family_on(v.family().key()))
            && self.families.variant.get(id) != Some(&false)
    }

    /// The Bragd server's address: `BRAGD_FRIENDS_URL` when set, else Settings'; empty when
    /// there is none, and then *Play with Friends* and all that comes with it stay hidden.
    pub fn bragd_server(&self) -> String {
        let set = std::env::var(BRAGD_SERVER_VAR).ok().filter(|u| !u.trim().is_empty());
        set.unwrap_or_else(|| self.online.server.clone()).trim().trim_end_matches('/').to_string()
    }

    /// Whether the Family `id` shows: it is on, and so is one of its Variants at least.
    pub fn family_shown(&self, id: &str) -> bool {
        bragd_games::Family::from_key(id).is_some_and(|f| {
            self.family_on(id) && f.variants().any(|v| self.variant_on(v.key))
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn analysis_hours_wrap_round_midnight() {
        let at = |from, until| AnalysisConfig { from_hour: from, until_hour: until, ..AnalysisConfig::default() };
        assert!((0..24).all(|h| AnalysisConfig::default().hour_allowed(h)));
        assert!((0..24).all(|h| at(9, 9).hour_allowed(h)));
        assert!(at(22, 7).hour_allowed(23) && at(22, 7).hour_allowed(3) && !at(22, 7).hour_allowed(7) && !at(22, 7).hour_allowed(12));
        assert!(at(9, 17).hour_allowed(9) && !at(9, 17).hour_allowed(17) && !at(9, 17).hour_allowed(8));
        assert_eq!(at(0, 0).engines(), 1);
        assert_eq!(AnalysisConfig { threads: 0, ..at(0, 0) }.engines(), 1);
    }

    use super::*;

    #[test]
    fn a_value_taken_out_keeps_the_rest() {
        let d = std::env::temp_dir().join(format!("bragd-config-remove-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("config.toml");
        std::fs::write(&p, "# mine\n[engines]\npaths = { mine = \"/x/mine\", other = \"/y\" }\nadded = { mine = \"chess\" }\n").unwrap();
        let c = Config::remove_value_at(&p, &["engines", "added", "mine"]).unwrap();
        let c2 = Config::remove_value_at(&p, &["engines", "paths", "mine"]).unwrap();
        assert!(c.engines.added.is_empty() && c.engines.paths.contains_key("mine"));
        assert_eq!(c2.engines.paths.keys().collect::<Vec<_>>(), ["other"]);
        assert!(std::fs::read_to_string(&p).unwrap().starts_with("format = 1\n# mine"));
        Config::remove_value_at(&p, &["nothing", "here"]).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_config_that_cannot_be_read_is_never_written_over() {
        let d = std::env::temp_dir().join(format!("bragd-config-unreadable-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("config.toml");
        // A Latin-1 comment: not UTF-8, so the file cannot be read as text.
        let before = b"format = 1\n# \xC6ble\n[engines]\nadded = { mine = \"chess\" }\n[look]\ntheme = \"x\"\n";
        std::fs::write(&p, before).unwrap();
        assert!(Config::remove_value_at(&p, &["engines", "added", "mine"]).is_err());
        assert!(Config::save_disk_at(&p, &DiskConfig::default()).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), before);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn config_defaults_have_everything_on_but_what_goes_online_unasked() {
        let c = Config::parse("").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.look.theme, "racing-green-dark");
        assert_eq!(c.look.board_theme, "racing");
        assert_eq!(c.knowledge.source_priority, ["twic", "lichess-db"]);
        assert!(c.updates.check && !c.tablebases.online && !c.helper.start_with_session);
        assert!(Config::parse("[tablebases]\nonline = true\n").unwrap().tablebases.online, "a stored choice stays");
        for v in &bragd_games::VARIANTS {
            assert!(c.variant_on(v.key), "{}", v.key);
        }
    }

    #[test]
    fn config_tolerates_a_newer_versions_config() {
        let text = r#"
language = "da"
telepathy = true

[look]
theme = "nord"
sparkles = "many"

[families.variant]
chess960 = false
hexchess = false

[holograms]
on = true
"#;
        let c = Config::parse(text).unwrap();
        assert_eq!(c.language, "da");
        assert_eq!(c.look.theme, "nord");
        assert!(!c.variant_on("chess960"));
        assert!(c.variant_on("chess"));
        assert!(c.refused.is_empty());
        // Saving a setting keeps what this version does not know.
        let saved = Config::edit(text, &["look", "theme"], "aqua".into()).unwrap();
        assert!(
            saved.contains("sparkles")
                && saved.contains("[holograms]")
                && saved.contains("hexchess")
        );
        assert_eq!(Config::parse(&saved).unwrap().look.theme, "aqua");
    }

    #[test]
    fn config_a_mistake_costs_only_its_area() {
        let c = Config::lenient("[look]\ntheme = 7\n[updates]\ncheck = false\n");
        assert_eq!(c.look, LookConfig::default());
        assert!(!c.updates.check);
        assert_eq!(c.refused.len(), 1);
        assert_eq!(c.refused[0].area, "look");
        let c = Config::lenient("[look\n");
        assert_eq!(c.refused.len(), 1);
        assert_eq!(c.refused[0].area, "");
        // A file from a newer Bragd gives the defaults, and says so for the whole file.
        let c = Config::read("format = 99\nlanguage = \"da\"\n");
        assert_eq!(c.language, Config::default().language);
        assert_eq!(c.refused.len(), 1);
        assert_eq!(c.refused[0].area, "");
        assert!(!c.refused[0].problem.ends_with('.'), "the notice adds its own full stop");
        // Every area is read: background analysis's limits too.
        let c = Config::lenient("[look]\ntheme = 7\n[analysis]\nthreads = 3\nfrom_hour = 22\nuntil_hour = 7\non_battery = true\n");
        assert_eq!((c.analysis.threads, c.analysis.from_hour, c.analysis.until_hour, c.analysis.on_battery), (3, 22, 7, true));
        assert!(!c.analysis.hour_allowed(12), "the limit is obeyed");
    }

    #[test]
    fn config_family_off_hides_its_variants() {
        let c = Config::parse("[families.family]\ngo = false\n[families.variant]\nur = false\nur-masters = false\nur-blitz = false\nur-aseb = false\n")
            .unwrap();
        assert!(!c.variant_on("go-9"));
        assert!(!c.family_shown("go"));
        assert!(
            !c.family_shown("ur"),
            "a Family with every Variant off does not show"
        );
        assert!(c.family_shown("chess"));
        assert!(!c.variant_on("no-such-variant"));
    }

    #[test]
    fn config_disk_limits_are_written_and_cleared() {
        let path = crate::dirs::config_dir()
            .unwrap()
            .join("save-disk")
            .join("config.toml");
        let _ = std::fs::remove_file(&path);
        let mut limits = DiskConfig {
            total: 50 << 30,
            free_below: 0,
            items: [("downloads:lichess-db".to_string(), 10 << 30)].into(),
        };
        assert_eq!(Config::save_disk_at(&path, &limits).unwrap().disk, limits);
        limits.items.clear();
        let c = Config::save_disk_at(&path, &limits).unwrap();
        assert_eq!(c.disk.items["downloads:lichess-db"], 0, "no limit any more");
        assert!(std::fs::read_to_string(&path).unwrap().contains("[disk.items]"));
    }

    #[test]
    fn config_save_value_writes_and_keeps_comments() {
        let path = crate::dirs::config_dir()
            .unwrap()
            .join("save-value")
            .join("config.toml");
        let _ = std::fs::remove_file(&path);
        Config::save_value_at(&path, &["families", "family", "go"], false.into()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("# mine\n{text}")).unwrap();
        let c = Config::save_value_at(&path, &["updates", "check"], false.into()).unwrap();
        assert!(!c.family_on("go") && !c.updates.check);
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .starts_with("# mine")
        );
        // A value of the wrong kind is not written, nor the values saved with it.
        assert!(Config::save_value_at(&path, &["updates", "check"], "maybe".into()).is_err());
        assert!(Config::save_values_at(&path, vec![(&["model", "url"], "http://x".into()), (&["updates", "check"], "maybe".into())]).is_err());
        assert!(Config::parse(&std::fs::read_to_string(&path).unwrap()).unwrap().model.url.is_empty(), "nothing is saved by half");
        assert!(
            !Config::parse(&std::fs::read_to_string(&path).unwrap())
                .unwrap()
                .updates
                .check
        );
    }
}
