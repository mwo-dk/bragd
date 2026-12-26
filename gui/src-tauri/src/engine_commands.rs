//! The Tauri commands of Engines, Analyse, Tablebases and Opening books. Those that start an
//! engine or go to the network run off the main thread (`async`), so the window never waits.

use bragd_core::config::Config;
use bragd_engines::options::EngineInfo;
use bragd_engines::syzygy::Set;
use bragd_engines::ur_table;
use bragd_games::{Family, State};
use serde::Serialize;
use serde_json::Value;
use tauri::State as Managed;

use crate::engines;
use bragd_core::i18n::tr;
use crate::{Ctx, Res, analyse, tablebases};

fn family(key: &str) -> Res<Family> {
    Family::from_key(key).ok_or_else(|| tr("engines.unknown", &[("name", key)]))
}

/// The settings now, after a change saved by `saved`.
fn keep(ctx: &Ctx, saved: Res<Config>) -> Res<Config> {
    let cfg = saved?;
    *ctx.cfg.write().unwrap_or_else(|e| e.into_inner()) = cfg.clone();
    Ok(cfg)
}

#[tauri::command(async)]
pub fn engines_page(family_key: String, ctx: Managed<'_, Ctx>, held: Managed<'_, engines::Held>) -> Res<engines::Page> {
    Ok(engines::page(&ctx.cfg(), &held, family(&family_key)?))
}

#[tauri::command]
pub fn engine_network_download(key: String, held: Managed<'_, engines::Held>) -> Res<()> {
    engines::download_network(&held, &key)
}

#[tauri::command]
pub fn engine_default(variant: String, engine: String, ctx: Managed<'_, Ctx>) -> Res<()> {
    keep(&ctx, engines::set_default(&variant, &engine)).map(drop)
}

/// *Add an Engine*: the program is chosen in the file dialog here, never named by the page, so
/// only a program the user picked is started. False when the dialog was closed.
#[tauri::command(async)]
pub fn engine_add(family_key: String, app: tauri::AppHandle, ctx: Managed<'_, Ctx>) -> Res<bool> {
    let family = family(&family_key)?;
    let ask = crate::files::Ask { title: tr("files.pick_engine", &[]), ..Default::default() };
    let Some(path) = crate::files::pick_one(&app, &ctx.cfg(), &ask)? else { return Ok(false) };
    keep(&ctx, engines::add(family, &path)).map(|_| true)
}

#[tauri::command]
pub fn engine_remove(key: String, ctx: Managed<'_, Ctx>) -> Res<()> {
    keep(&ctx, engines::remove(&ctx.cfg(), &key)).map(drop)
}

#[tauri::command(async)]
pub fn engine_options(key: String, variant: String, ctx: Managed<'_, Ctx>, held: Managed<'_, engines::Held>) -> Res<EngineInfo> {
    engines::options_of(&ctx.cfg(), &held, &key, &variant)
}

#[tauri::command]
pub fn engine_set_option(key: String, name: String, value: Option<Value>, held: Managed<'_, engines::Held>) -> Res<EngineInfo> {
    engines::set_option(&held, &key, &name, value.as_ref())
}

#[tauri::command]
pub fn engine_reset_options(key: String, held: Managed<'_, engines::Held>) -> Res<EngineInfo> {
    engines::reset_options(&held, &key)
}

#[tauri::command]
pub fn engine_pull(key: String, ctx: Managed<'_, Ctx>, held: Managed<'_, engines::Held>) -> Res<()> {
    engines::pull(&ctx.cfg(), &held, &key)
}

/// An engine as Play and Analyse offer it: only one there to run.
#[derive(Serialize)]
pub struct Choice {
    key: String,
    name: String,
}

/// What Play and Analyse offer for a Variant.
#[derive(Serialize)]
pub struct Choices {
    /// The engines there to run now.
    engines: Vec<Choice>,
    /// The one used unless another is picked, when it is there to run.
    default: Option<String>,
    /// More engines play this Variant but are not there to run yet: the Engines page gets them.
    more: bool,
    /// The Variant's two Sides, named in the current language.
    sides: Vec<String>,
    /// Bragd's own Bot, for a Variant it plays: Play offers it, Analyse does not.
    bot: Option<Choice>,
}

/// The key Play sends for Bragd's own Bot.
const BOT: &str = "bot";

#[tauri::command(async)]
pub fn engine_choices(variant: String, ctx: Managed<'_, Ctx>) -> Choices {
    choices(&ctx.cfg(), &variant)
}

fn choices(cfg: &Config, variant: &str) -> Choices {
    let all = engines::engines_for(cfg, variant);
    let availability = engines::availabilities(cfg);
    let ready: Vec<String> = all.iter().filter(|k| availability(k).ready()).cloned().collect();
    let engines = ready.iter().map(|key| Choice { key: key.clone(), name: bragd_engines::known::known(key).map_or_else(|| key.clone(), |k| k.name.to_string()) }).collect();
    let sides = bragd_games::Variant::from_key(variant).map(|v| v.info().sides.iter().map(|s| tr(&format!("side.{}", s.to_lowercase()), &[])).collect()).unwrap_or_default();
    let bot = bragd_games::Variant::from_key(variant)
        .is_some_and(|v| v.family() == bragd_games::Family::Ur)
        .then(|| Choice { key: BOT.into(), name: tr("engines.bot", &[]) });
    let mut engines: Vec<Choice> = engines;
    // An Ur rule set's solved table, once made, plays and judges like an Engine; until then the
    // Engines page offers to make it.
    let solved = bragd_games::ur_rules(variant).map(|rules| bragd_engines::ur_table::Table::installed(rules).is_some());
    if solved == Some(true) {
        engines.insert(0, Choice { key: ur_table::KEY.into(), name: tr("ur.solved", &[]) });
    }
    Choices { engines, default: engines::default_by(cfg, variant, &availability).filter(|d| ready.contains(d)), more: all.len() > ready.len() || solved == Some(false), sides, bot }
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments, reason = "one argument per thing the page sends")]
pub fn engine_move(variant: String, initial: Option<String>, entries: Vec<String>, engine: Option<String>, ms: u32, skill: Option<u8>, ctx: Managed<'_, Ctx>, held: Managed<'_, engines::Held>) -> Res<engines::Moved> {
    // No Engine plays for anyone while a rated online Game against a person is on.
    analyse::guard()?;
    // Counted once a Game, at the Engine's first move, not at every move.
    if entries.len() < 2 {
        bragd_core::tips::used("engines");
    }
    if engine.as_deref() == Some(BOT) {
        let entry = bragd_games::bot_move(&variant, initial.as_deref(), &entries)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| tr("engines.no_move", &[]))?;
        return Ok(engines::Moved { entry: entry.clone(), notation: entry });
    }
    if engine.as_deref() == Some(ur_table::KEY) {
        let entry = solved_move(&variant, initial.as_deref(), &entries, skill.unwrap_or(rules_ur::bot::PERFECT))?;
        return Ok(engines::Moved { entry: entry.clone(), notation: entry });
    }
    engines::engine_move(&ctx.cfg(), &held, &variant, initial.as_deref(), &entries, engine.as_deref(), ms, skill)
}

/// The move an Ur rule set's solved table plays at `strength` (0 to 20).
fn solved_move(variant: &str, initial: Option<&str>, entries: &[String], strength: u8) -> Res<String> {
    let rules = bragd_games::ur_rules(variant).ok_or_else(|| tr("engines.no_move", &[]))?;
    let table = ur_table::Table::installed(rules).ok_or_else(|| tr("ur.no_table", &[]))?;
    let game = bragd_games::ur_game(variant, initial, entries).map_err(|e| e.to_string())?;
    let throw = game.pending_throw().ok_or_else(|| tr("engines.no_move", &[]))?;
    // A different draw each time: the weaker strengths are not to play one Game twice the same.
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let space = rules_ur::solve::Space::new(rules);
    let chosen = rules_ur::bot::choose_solved(&space, &table, game.position(), throw, strength, seed).ok_or_else(|| tr("engines.no_move", &[]))?;
    Ok(chosen.to_wire(rules))
}

#[tauri::command(async)]
pub fn analysis_start(variant: String, initial: Option<String>, entries: Vec<String>, engine: Option<String>, lines: Option<u32>, ctx: Managed<'_, Ctx>, held: Managed<'_, analyse::Held>) -> Res<()> {
    bragd_core::tips::used("analyse");
    analyse::start(&ctx.cfg(), &held, &variant, initial, entries, engine, lines)
}

#[tauri::command(async)]
pub fn analysis_now(held: Managed<'_, analyse::Held>) -> Option<analyse::Now> {
    analyse::now(&held)
}

/// Stops the engine's move under way in Play: Play was left.
#[tauri::command]
pub fn engine_move_stop(held: Managed<'_, engines::Held>) {
    engines::stop_move(&held)
}

#[tauri::command]
pub fn analysis_stop(held: Managed<'_, analyse::Held>) {
    analyse::stop(&held)
}

#[tauri::command(async)]
pub fn review_start(variant: String, initial: Option<String>, entries: Vec<String>, engine: Option<String>, ctx: Managed<'_, Ctx>, held: Managed<'_, analyse::Held>) -> Res<()> {
    analyse::review_start(&ctx.cfg(), &held, &variant, initial.as_deref(), &entries, engine)
}

#[tauri::command(async)]
pub fn review_now(held: Managed<'_, analyse::Held>) -> Option<analyse::ReviewView> {
    analyse::review_now(&held)
}

#[tauri::command]
pub fn review_stop(held: Managed<'_, analyse::Held>) {
    analyse::review_stop(&held)
}

#[tauri::command(async)]
pub fn position_known(variant: String, initial: Option<String>, entries: Vec<String>, ctx: Managed<'_, Ctx>) -> Res<analyse::Known> {
    analyse::known(&ctx.cfg(), &variant, initial.as_deref(), &entries)
}

#[tauri::command(async)]
pub fn tablebase_probe(variant: String, initial: Option<String>, entries: Vec<String>, ctx: Managed<'_, Ctx>) -> Res<Option<analyse::TableView>> {
    analyse::tablebase(&ctx.cfg(), &variant, initial.as_deref(), &entries)
}

#[tauri::command]
pub fn position_setup(variant: String, text: String) -> Res<State> {
    analyse::setup(&variant, &text)
}

#[tauri::command(async)]
pub fn tablebases_page(ctx: Managed<'_, Ctx>, held: Managed<'_, tablebases::Held>) -> tablebases::Page {
    bragd_core::tips::used("tablebases");
    tablebases::page(&ctx.cfg(), &held)
}

#[tauri::command(async)]
pub fn tablebase_plan(set: Set, held: Managed<'_, tablebases::Held>) -> Res<u64> {
    tablebases::plan(&held, set)
}

#[tauri::command]
pub fn tablebase_download(set: Set, ctx: Managed<'_, Ctx>, held: Managed<'_, tablebases::Held>) -> Res<()> {
    tablebases::download(&ctx.cfg(), &held, set)
}

#[tauri::command]
pub fn tablebase_stop(held: Managed<'_, tablebases::Held>) {
    tablebases::stop(&held)
}

#[tauri::command(async)]
pub fn books_page(ctx: Managed<'_, Ctx>) -> Vec<tablebases::Book> {
    tablebases::books(&ctx.cfg())
}

#[tauri::command]
pub fn book_add(path: String, ctx: Managed<'_, Ctx>) -> Res<()> {
    keep(&ctx, tablebases::add_book(&ctx.cfg(), &path)).map(drop)
}

#[tauri::command]
pub fn book_remove(path: String, ctx: Managed<'_, Ctx>) -> Res<()> {
    keep(&ctx, tablebases::remove_book(&ctx.cfg(), &path)).map(drop)
}

#[cfg(test)]
mod tests {
    /// Issue 747: Play and Analyse ask the runtime about each image once, the default included.
    #[cfg(unix)]
    #[test]
    fn the_choices_ask_the_runtime_once_per_image() {
        crate::engines::asks_once_per_image("choices", |cfg| drop(super::choices(cfg, "chess")));
    }
}
