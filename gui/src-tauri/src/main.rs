//! Bragd's desktop app: the Tauri commands. Svelte draws what these hand it and sends input
//! back; every rule, setting, text and colour is worked out here or in the crates below.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod clubs;
mod leagues;
mod tournaments;
mod online_tournaments;
mod help;
mod databases;
mod helper_link;
mod knowledge;
mod matches;
mod model;
mod friends;
mod online;
mod peers;
mod analyse;
mod engine_commands;
mod engines;
mod files;
mod learn;
mod rules;
mod tablebases;
mod ur_tables;
mod wizard;

use std::collections::HashMap;
use std::sync::RwLock;

use bragd_core::config::Config;
use bragd_core::settings::{self, Area, Sidebar};
use bragd_core::themes::{self, Appearance};
use bragd_core::{i18n, update};
use bragd_games::{Family, GameError, State, Variant};
use serde::Serialize;
use serde_json::Value;

pub(crate) struct Ctx {
    cfg: RwLock<Config>,
}

impl Ctx {
    pub(crate) fn cfg(&self) -> Config {
        self.cfg.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Everything the page needs to draw itself: texts, colours, the sidebar and Settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    version: &'static str,
    language: &'static str,
    rtl: bool,
    /// The shortcut modifier's label ("Ctrl", "⌘") and its name in `aria-keyshortcuts`.
    modifier: &'static str,
    modifier_aria: &'static str,
    strings: HashMap<String, Value>,
    appearance: Appearance,
    sidebar: Sidebar,
    families: Vec<FamilyView>,
    /// The areas of Settings, in order, with their names.
    areas: Vec<(Area, String)>,
    settings: Vec<OptView>,
    /// Play with Friends shows: a Bragd server address is set ([`friends::shown`]).
    friends: bool,
}

/// A Game family with its Variants, named in the current language, and whether each is on.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FamilyView {
    id: &'static str,
    name: String,
    shown: bool,
    /// Raced along a track by throws of the dice: backgammon, Ur and senet.
    race: bool,
    /// An outside Engine plays it: it can be analysed, also in the background.
    engine: bool,
    /// The file formats Bragd reads for it: "PGN", "SGF"…
    formats: &'static [&'static str],
    /// Those a custom URL Source can fetch: "PGN" for chess, not SCID.
    url_formats: Vec<&'static str>,
    variants: Vec<VariantView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VariantView {
    key: &'static str,
    name: String,
    on: bool,
}

/// One option as Settings draws it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OptView {
    name: &'static str,
    area: Area,
    /// Listed in its area; otherwise a page of its own draws it (Families, Disk use).
    listed: bool,
    label: String,
    hint: String,
    value: Value,
    /// The values it can take, when it is a choice: a list for a `<select>`.
    choices: Vec<Choice>,
}

#[derive(Serialize)]
struct Choice {
    value: String,
    label: String,
    /// The heading it is listed under, or empty.
    group: String,
}

/// What a command gives the page: its answer, or the refusal it shows.
pub type Res<T> = Result<T, String>;

/// A mutex's guard, even after a thread panicked holding it: the data is still whole.
pub fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn choice(value: &str, label: String, group: &str) -> Choice {
    Choice {
        value: value.to_string(),
        label,
        group: if group.is_empty() { String::new() } else { i18n::tr(group, &[]) },
    }
}

fn choices(name: &str, cfg: &Config) -> Vec<Choice> {
    match name {
        "theme" => themes::names(cfg)
            .into_iter()
            .map(|(n, g)| {
                let label = i18n::tr(&format!("theme.{n}"), &[]);
                let label = if label.starts_with("theme.") { n.clone() } else { label };
                choice(&n, label, g)
            })
            .collect(),
        "look" => std::iter::once(choice("", i18n::tr("look.theme", &[]), ""))
            .chain(themes::LOOKS.iter().map(|l| choice(l, i18n::tr(&format!("look.{l}"), &[]), "")))
            .collect(),
        "board_theme" => themes::BOARD_THEMES
            .iter()
            .map(|b| choice(b, i18n::tr(&format!("board_theme.{b}"), &[]), ""))
            .collect(),
        "language" => std::iter::once(choice("auto", i18n::tr("settings.language_auto", &[]), ""))
            .chain(i18n::LANGUAGES.iter().map(|l| choice(l.code, l.name.to_string(), l.group)))
            .collect(),
        "file_picker" => picker_choices(files::coxswain_if_known().is_some()),
        // What a request for a Chat or a Call channel does.
        "bragd_chat" | "bragd_voice" | "bragd_camera" => ["ask", "off"].iter().map(|c| choice(c, i18n::tr(&format!("online.consent.{c}"), &[]), "")).collect(),
        "tips" => bragd_core::tips::FREQUENCIES.iter().map(|f| choice(f, i18n::tr(&format!("tips.{f}"), &[]), "")).collect(),
        "engines_runtime" => vec![
            choice("auto", i18n::tr("settings.runtime_auto", &[]), ""),
            choice("podman", "podman".into(), ""),
            choice("docker", "docker".into(), ""),
        ],
        _ => vec![],
    }
}

/// The file pickers to choose from. Coxswain's is named only where it is installed; elsewhere
/// the system's dialog is the one choice, and nothing says what is missing.
fn picker_choices(coxswain: bool) -> Vec<Choice> {
    let system = || i18n::tr("settings.file_picker_system", &[]);
    if !coxswain {
        return vec![choice("auto", system(), "")];
    }
    vec![
        choice("auto", i18n::tr("settings.file_picker_auto_found", &[]), ""),
        choice("coxswain", "Coxswain".into(), ""),
        choice("system", system(), ""),
    ]
}

fn snapshot(cfg: &Config) -> Snapshot {
    let language = i18n::resolve(&cfg.language);
    i18n::set_language(language);
    let values = settings::values(cfg);
    Snapshot {
        version: update::VERSION,
        language,
        rtl: i18n::is_rtl(language),
        modifier: i18n::this_modifier().0,
        modifier_aria: i18n::this_modifier().1,
        strings: i18n::catalogue(language),
        appearance: themes::appearance(cfg),
        sidebar: settings::sidebar(cfg),
        families: Family::ALL
            .iter()
            .map(|f| FamilyView {
                id: f.key(),
                name: i18n::tr(&format!("family.{}", f.key()), &[]),
                shown: cfg.family_shown(f.key()),
                race: f.race(),
                engine: f.has_engine(),
                formats: bragd_library::formats(f.key()),
                url_formats: bragd_library::url_formats(f.key()),
                variants: f
                    .variants()
                    .map(|v| VariantView {
                        key: v.key,
                        name: i18n::tr(&format!("variant.{}", v.key), &[]),
                        on: cfg.variant_on(v.key),
                    })
                    .collect(),
            })
            .collect(),
        areas: settings::areas(cfg).into_iter().map(|a| (a, a.label())).collect(),
        settings: settings::options()
            .map(|o| OptView {
                name: o.name,
                area: o.area,
                listed: o.listed_for(cfg),
                label: o.label(),
                hint: o.hint(),
                value: values.get(o.name).cloned().unwrap_or(Value::Null),
                choices: choices(o.name, cfg),
            })
            .collect(),
        friends: friends::shown(cfg),
    }
}

#[tauri::command]
fn get_snapshot(ctx: tauri::State<'_, Ctx>) -> Snapshot {
    snapshot(&ctx.cfg())
}

/// Saves one option to config.toml; the page redraws from the new snapshot.
#[tauri::command]
fn save_setting(name: String, value: Value, ctx: tauri::State<'_, Ctx>) -> Result<Snapshot, String> {
    let cfg = save_with(&name, &value, register_helper)?;
    if let Some(f) = bragd_core::tips::of_setting(&name) {
        bragd_core::tips::used(f);
    }
    let snap = snapshot(&cfg);
    *ctx.cfg.write().unwrap_or_else(|e| e.into_inner()) = cfg;
    Ok(snap)
}

/// Saves several options in one write, all or none: a language model's server with its model.
#[tauri::command]
fn save_settings(values: Vec<(String, Value)>, ctx: tauri::State<'_, Ctx>) -> Result<Snapshot, String> {
    if values.iter().any(|(name, _)| name == "start_with_session") {
        return Err("start_with_session is saved on its own".into());
    }
    let cfg = settings::save_all(&values)?;
    for (name, _) in &values {
        if let Some(f) = bragd_core::tips::of_setting(name) {
            bragd_core::tips::used(f);
        }
    }
    let snap = snapshot(&cfg);
    *ctx.cfg.write().unwrap_or_else(|e| e.into_inner()) = cfg;
    Ok(snap)
}

/// Saves one option. *Start with my session* registers the Helper with the session, or takes
/// the registration away, first (`register`): a registration that failed saves nothing.
fn save_with(name: &str, value: &Value, register: impl FnOnce(bool) -> std::io::Result<()>) -> Result<Config, String> {
    if name == "start_with_session" {
        let on = value.as_bool().ok_or_else(|| format!("{name}: not true or false"))?;
        register(on).map_err(|e| e.to_string())?;
    }
    settings::save(name, value)
}

/// Registers the `bragd-helper` beside this program with the session, or unregisters it.
fn register_helper(on: bool) -> std::io::Result<()> {
    if on { bragd_helper::service::install(&bragd_helper::helper::program()?) } else { bragd_helper::service::uninstall() }
}

/// Turns the Family `family` back on, with its Variants when every one was off.
#[tauri::command]
fn family_turn_on(family: String, ctx: tauri::State<'_, Ctx>) -> Result<Snapshot, String> {
    save_switches(&settings::turn_on(&ctx.cfg(), &family), &ctx)
}

/// Only the Family `family` shows: the wizard's *Only chess*. Its switches are written together, in one write.
#[tauri::command]
fn families_only(family: String, ctx: tauri::State<'_, Ctx>) -> Result<Snapshot, String> {
    let snap = save_switches(&settings::only(&ctx.cfg(), &family), &ctx)?;
    bragd_core::tips::used("families");
    Ok(snap)
}

/// Saves the Family and Variant switches in one write, and keeps what was written.
fn save_switches(switches: &[(String, Value)], ctx: &Ctx) -> Result<Snapshot, String> {
    if !switches.is_empty() {
        *ctx.cfg.write().unwrap_or_else(|e| e.into_inner()) = settings::save_all(switches)?;
    }
    Ok(snapshot(&ctx.cfg()))
}

/// The Game after `entries`, from `initial` or the Variant's start.
#[tauri::command]
fn game_replay(variant: String, initial: Option<String>, entries: Vec<String>) -> Result<State, GameError> {
    let mut state = bragd_games::replay(&variant, initial.as_deref(), &entries)?;
    i18n::move_words(&mut state);
    Ok(state)
}

#[derive(Serialize)]
struct Started {
    /// The position the Game starts from: a Chess960 array, else none (the Variant's start).
    initial: Option<String>,
    /// The Chess960 array's number, 0–959.
    array: Option<u16>,
    state: State,
}

/// A new Game of `variant`: Chess960 starts from an array picked at random.
#[tauri::command]
fn game_new(variant: String) -> Result<Started, GameError> {
    bragd_core::tips::used("play");
    if bragd_games::variant(&variant)?.family() == bragd_games::Family::Ur {
        bragd_core::tips::used("ur");
    }
    let array = (bragd_games::variant(&variant)? == Variant::Chess960).then(bragd_core::throw::chess960_array);
    let initial = array.map(bragd_games::chess960_start);
    let state = bragd_games::replay::<&str>(&variant, initial.as_deref(), &[])?;
    Ok(Started { initial, array, state })
}

/// The Game after one more entry, or why the rules refuse it.
#[tauri::command]
fn game_play(variant: String, initial: Option<String>, entries: Vec<String>, entry: String) -> Result<State, GameError> {
    let mut state = bragd_games::apply(&variant, initial.as_deref(), &entries, &entry)?;
    if entries.is_empty() {
        learn::played(state.variant.family());
    }
    i18n::move_words(&mut state);
    Ok(state)
}

/// Go: the entry proposing `stones` as dead, as picked on the board while the score is counted.
#[tauri::command]
fn game_dead(stones: Vec<String>) -> Result<String, GameError> {
    bragd_games::dead_stones(&stones)
}

#[derive(Serialize)]
struct Thrown {
    /// Who moves first, which backgammon's opening throw decides; else the `initial` passed in.
    initial: Option<String>,
    entry: String,
    state: State,
}

/// Throws the dice or sticks for the side to act, and plays the throw.
#[tauri::command]
fn game_throw(variant: String, mut initial: Option<String>, entries: Vec<String>) -> Result<Thrown, GameError> {
    let state = bragd_games::replay(&variant, initial.as_deref(), &entries)?;
    let family = state.variant.family();
    let entry = match bragd_core::throw::opening(family, &entries) {
        Some((first, roll)) => {
            initial = Some(first);
            Some(roll)
        }
        None => bragd_core::throw::throw(family, &state.throws),
    }
    .ok_or_else(|| GameError::Refused {
        index: entries.len(),
        entry: String::new(),
        reason: "no throw is awaited".into(),
    })?;
    let state = bragd_games::apply(&variant, initial.as_deref(), &entries, &entry)?;
    Ok(Thrown { initial, entry, state })
}

/// Backgammon: the turn so far played one checker at a time (`part`), and the turn's entry
/// once the dice are used.
#[tauri::command]
fn game_step(variant: String, initial: Option<String>, entries: Vec<String>, part: Vec<String>) -> Result<bragd_games::Stepped, GameError> {
    bragd_games::step(&variant, initial.as_deref(), &entries, &part)
}

/// Senet and Ur: saves the Game played as a `.senet` or `.ur` file where the user picks, with
/// its players (empty: not named) and `date` (`YYYY.MM.DD`). The path saved to, or none when
/// the user cancelled.
#[tauri::command(async)]
fn game_save_as(variant: String, initial: Option<String>, entries: Vec<String>, players: [String; 2], date: String, app: tauri::AppHandle, ctx: tauri::State<'_, Ctx>) -> Result<Option<String>, String> {
    let ext = if variant == "senet" { "senet" } else { "ur" };
    let mut tags: Vec<(String, String)> = ["White", "Black"].into_iter().zip(players).filter(|(_, p)| !p.trim().is_empty()).map(|(k, p)| (k.to_string(), p)).collect();
    let name = format!("{}.{ext}", date.replace('.', "-"));
    tags.push(("Date".into(), date));
    let text = bragd_library::records::write(&variant, initial.as_deref(), &entries, tags).ok_or_else(|| format!("{variant} Games are not saved as files"))?;
    let title = i18n::tr("files.save_game", &[]);
    let ask = files::Ask { title: title.clone(), save: Some(name), filters: vec![(title, vec![ext.into()])], ..Default::default() };
    let Some(path) = files::pick_one(&app, &ctx.cfg(), &ask)? else { return Ok(None) };
    bragd_core::fs::replace(&path, text.as_bytes(), false).map_err(|e| e.to_string())?;
    bragd_core::tips::used(if ext == "senet" { "senet_files" } else { "ur_files" });
    Ok(Some(path.display().to_string()))
}

/// The Rules page of a Family: its docs and its teaching positions.
#[tauri::command(async)]
fn rules_page(family: String) -> Result<rules::Page, String> {
    let family = Family::from_key(&family).ok_or_else(|| format!("no Family {family}"))?;
    Ok(rules::page(family))
}

/// Learn to play: the tutorial steps of a Family's Variants that are on.
#[tauri::command(async)]
fn learn_steps(family: String) -> Result<Vec<learn::Lesson>, String> {
    let family = Family::from_key(&family).ok_or_else(|| format!("no Family {family}"))?;
    let cfg = Config::load().unwrap_or_else(Config::unreadable);
    Ok(learn::lessons(family, &cfg, &bragd_core::state::AppState::load()))
}

/// Learn to play is offered on Play for `family`: no Game of it played yet, and no step reached.
#[tauri::command]
fn learn_offer(family: String) -> bool {
    Family::from_key(&family).is_some_and(|f| learn::offered(f, &bragd_core::state::AppState::load()))
}

/// Learn to play: a try at a step, checked by the Family's rules.
#[tauri::command]
fn learn_try(key: String, from: Option<String>, to: Option<String>, drop: Option<String>, wire: Option<String>, part: Vec<String>) -> Result<learn::Answer, GameError> {
    learn::answer(&key, &bragd_games::learn::Try { from, to, drop, wire, part })
}

/// `BRAGD_WINDOW_SIZE=WxH`: the window's size, for screenshots at a given width.
fn window_size() -> Option<(f64, f64)> {
    let v = std::env::var("BRAGD_WINDOW_SIZE").ok()?;
    let (w, h) = v.split_once(['x', 'X'])?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn main() {
    if let Some("--version" | "-V") = std::env::args().nth(1).as_deref() {
        return println!("bragd-gui {}", update::VERSION);
    }
    // A mistake in config.toml costs only its area; a file that cannot be read leaves defaults,
    // and a notice says so (`notices::refused`).
    let cfg = Config::load().unwrap_or_else(Config::unreadable);
    i18n::set_language(i18n::resolve(&cfg.language));
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Ctx { cfg: RwLock::new(cfg) })
        .manage(knowledge::Knowledge::default())
        .manage(help::Ways::default())
        .manage(clubs::Held::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(engines::Held::default())
        .manage(analyse::Held::default())
        .manage(tablebases::Held::default())
        .setup(|app| {
            knowledge::start(app.handle());
            files::look_early();
            online::start_fairplay(app.handle());
            let mut window = app.config().app.windows.first().cloned().ok_or("no window in the config")?;
            if let Some((w, h)) = window_size() {
                (window.width, window.height) = (w, h);
                window.min_width = window.min_width.map(|m| m.min(w));
            }
            let main = tauri::WebviewWindowBuilder::from_config(app.handle(), &window)?.build()?;
            friends::media(&main);
            // Ask for focus once, so a compositor that opens new windows out of sight (niri, a
            // scrolling one) brings this one into view. On Wayland GTK presents the window with
            // the XDG_ACTIVATION_TOKEN (or DESKTOP_STARTUP_ID) the launcher gave Bragd.
            let _ = main.set_focus();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_setting,
            save_settings,
            game_new,
            family_turn_on,
            families_only,
            game_replay,
            game_play,
            game_dead,
            game_throw,
            game_step,
            game_save_as,
            rules_page,
            learn_steps,
            learn_try,
            learn_offer,
            model::model_status,
            model::model_find,
            model::model_models,
            model::model_key,
            model::comment_view,
            model::comment_translate,
            model::commentary_view,
            model::commentary_write,
            model::slice_commentary_count,
            model::slice_commentary,
            friends::friends_view,
            friends::webview_webrtc,
            friends::friends_sign_in,
            friends::friends_sign_up,
            friends::friends_sign_in_with,
            friends::friends_name,
            friends::friends_club_friends,
            friends::friends_act,
            friends::friends_delete_account,
            friends::friends_chat,
            friends::friends_keep,
            friends::friends_call_want,
            friends::friends_call_signal,
            friends::friends_call_take,
            online::online_view,
            online::online_servers,
            online::online_sign_in,
            online::online_cancel_sign_in,
            online::online_sign_out,
            online::online_reconnect,
            online::online_seek,
            online::online_seek_cancel,
            online::online_challenge,
            online::online_answer,
            online::online_move,
            online::online_action,
            online::online_say,
            peers::peers_view,
            peers::peers_apply,
            peers::pair_show,
            peers::pair_hide,
            peers::pair_with,
            peers::peer_unpair,
            peers::peers_look,
            peers::peers_sync,
            help::feature_list,
            help::walk_list,
            help::walk_reach,
            help::nav_go,
            help::nav_back,
            help::key_used,
            help::action_ran,
            help::notice_list,
            help::notice_dismiss,
            help::family_hint,
            help::update_check,
            help::open_config,
            help::suggest_translation,
            help::open_url,
            files::pick_path,
            clubs::clubs_page,
            clubs::club_open,
            clubs::club_pick,
            clubs::club_create,
            clubs::club_close,
            clubs::club_forget,
            clubs::club_add,
            clubs::club_update,
            clubs::club_remove,
            clubs::club_rating,
            clubs::club_system,
            clubs::club_take_over,
            clubs::club_log,
            clubs::rating_search,
            tournaments::tournament_new,
            tournaments::tournament_variants,
            tournaments::tournament_view,
            leagues::league_new,
            leagues::league_view,
            leagues::league_remove,
            leagues::league_add_team,
            leagues::league_pair,
            leagues::league_line_up,
            leagues::league_result,
            tournaments::tournament_remove,
            tournaments::tournament_register,
            tournaments::tournament_register_list,
            tournaments::tournament_defaults,
            tournaments::tournament_status,
            tournaments::tournament_check_in_all,
            tournaments::tournament_pair,
            tournaments::tournament_pair_again,
            tournaments::tournament_check,
            tournaments::tournament_set_pairing,
            tournaments::tournament_result,
            tournaments::tournament_playoff,
            tournaments::tournament_team,
            tournaments::tournament_tiebreaks,
            tournaments::tournament_rate,
            tournaments::tournament_export,
            tournaments::tournament_import,
            tournaments::tournament_show,
            online_tournaments::ot_list,
            online_tournaments::ot_view,
            online_tournaments::ot_invite,
            online_tournaments::ot_join,
            online_tournaments::ot_act,
            online_tournaments::ot_create,
            online_tournaments::ot_bring_home,
            online_tournaments::ot_watch,
            online_tournaments::side_boards_open,
            wizard::guide_due,
            wizard::wizard_open,
            wizard::wizard_chosen,
            wizard::wizard_done,
            wizard::wizard_seen,
            wizard::tour_seen,
            wizard::whats_new,
            wizard::tip_next,
            wizard::tip_silence,
            knowledge::helper_status,
            knowledge::helper_retry,
            knowledge::job_cancel,
            matches::matches_page,
            ur_tables::ur_tables,
            ur_tables::ur_table_make,
            ur_tables::ur_table_delete,
            matches::match_start,
            matches::match_book_pick,
            knowledge::db_pick,
            knowledge::db_current,
            knowledge::db_close,
            knowledge::db_rows,
            knowledge::db_game,
            knowledge::db_import,
            knowledge::db_import_check,
            knowledge::db_save_as,
            knowledge::db_save_to,
            knowledge::libraries_list,
            knowledge::library_rows,
            knowledge::library_game,
            knowledge::library_review,
            knowledge::library_player,
            knowledge::db_player,
            background::slice_analyse,
            background::background_engines,
            background::store_report,
            background::store_prune,
            knowledge::library_players,
            knowledge::library_dedupe,
            knowledge::library_export,
            knowledge::positions_export,
            knowledge::positions_import,
            knowledge::library_prune,
            knowledge::priority_get,
            knowledge::priority_save,
            knowledge::slices_list,
            knowledge::slice_save,
            knowledge::slice_materialise,
            knowledge::position_key,
            knowledge::sources_list,
            knowledge::source_set,
            knowledge::source_add,
            knowledge::source_remove,
            knowledge::source_fetch,
            knowledge::source_fetch_game,
            knowledge::source_allow,
            knowledge::source_strip,
            knowledge::disk_report,
            knowledge::disk_limits_set,
            engine_commands::engines_page,
            engine_commands::engine_network_download,
            engine_commands::engine_default,
            engine_commands::engine_add,
            engine_commands::engine_remove,
            engine_commands::engine_options,
            engine_commands::engine_set_option,
            engine_commands::engine_reset_options,
            engine_commands::engine_pull,
            engine_commands::engine_choices,
            engine_commands::engine_move,
            engine_commands::engine_move_stop,
            engine_commands::analysis_start,
            engine_commands::analysis_now,
            engine_commands::analysis_stop,
            engine_commands::review_start,
            engine_commands::review_now,
            engine_commands::review_stop,
            engine_commands::position_known,
            engine_commands::tablebase_probe,
            engine_commands::position_setup,
            engine_commands::tablebases_page,
            engine_commands::tablebase_plan,
            engine_commands::tablebase_download,
            engine_commands::tablebase_stop,
            engine_commands::books_page,
            engine_commands::book_add,
            engine_commands::book_remove,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Bragd");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Go's dead stones read as words in the move list, not as the record stores them.
    #[test]
    fn the_move_list_writes_dead_stones_in_words() {
        let played: Vec<String> = ["e5", "c3", "pass", "pass"].map(String::from).to_vec();
        let st = game_play("go-9".into(), None, played.clone(), "dead:c3,e5".into()).unwrap();
        assert_eq!(st.written.last().unwrap(), &i18n::tr("move.list.dead", &[("stones", "c3, e5")]));
        assert_eq!(st.history.last().unwrap(), "dead:c3,e5", "the record keeps its own entry");
        let none = game_replay("go-9".into(), None, [played, vec!["dead:".into()]].concat()).unwrap();
        assert_eq!(none.written.last().unwrap(), &i18n::tr("move.list.none_dead", &[]));
    }

    /// *Start with my session* registers the Helper with the session, or takes it away, before
    /// the setting is saved: a registration that failed saves nothing. No other setting does.
    #[test]
    fn start_with_session_is_registered_before_it_is_saved() {
        let mut asked = vec![];
        let failed = save_with("start_with_session", &Value::Bool(true), |on| {
            asked.push(on);
            Err(std::io::Error::other("no session service"))
        });
        assert!(failed.is_err_and(|e| e.contains("no session service")));
        assert!(!Config::load().unwrap_or_default().helper.start_with_session, "a failed registration saves nothing");
        let cfg = save_with("start_with_session", &Value::Bool(true), |on| {
            asked.push(on);
            Ok(())
        })
        .unwrap();
        assert!(cfg.helper.start_with_session);
        let cfg = save_with("start_with_session", &Value::Bool(false), |on| {
            asked.push(on);
            Ok(())
        })
        .unwrap();
        assert!(!cfg.helper.start_with_session);
        save_with("check_updates", &Value::Bool(true), |_| panic!("only the session setting registers")).unwrap();
        assert_eq!(asked, [true, true, false]);
    }

    /// Without Coxswain installed, the file picker offers the system's dialog alone and names
    /// no other program; with it, Coxswain's picker is a choice.
    #[test]
    fn coxswain_is_named_only_where_it_is_installed() {
        let labels = |found| picker_choices(found).into_iter().map(|c| c.label).collect::<Vec<_>>();
        let without = labels(false);
        assert_eq!(without.len(), 1);
        assert!(without.iter().all(|l| !l.contains("Coxswain")), "{without:?}");
        assert!(labels(true).iter().any(|l| l == "Coxswain"));
    }
}
