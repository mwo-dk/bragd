// The Tauri commands of bragd-gui (gui/src-tauri/src/main.rs). Every rule, text, setting and
// colour comes through here; the page only draws and passes input back.
import { invoke } from "@tauri-apps/api/core";

/**
 * Runs a command: its answer, with `fail("")` to clear a refusal shown before; or, refused,
 * `undefined`, with `fail` given the refusal.
 * @param {() => Promise<any>} f
 * @param {(error: string) => void} fail
 */
export async function attempt(f, fail) {
  try {
    const v = await f();
    fail("");
    return v;
  } catch (e) {
    fail(String(e));
  }
}

/** @returns {Promise<any>} */
export const snapshot = () => invoke("get_snapshot");
/** @returns {Promise<any>} */
export const saveSetting = (/** @type {string} */ name, /** @type {any} */ value) => invoke("save_setting", { name, value });
/** Several options in one write: all of them, or none. */
export const saveSettings = (/** @type {[string, any][]} */ values) => invoke("save_settings", { values });
/** Turns a Family that is off back on; the new snapshot. @returns {Promise<any>} */
export const familyTurnOn = (/** @type {string} */ family) => invoke("family_turn_on", { family });
/** A new Game: its start (a Chess960 array, picked by Rust) and its state. @returns {Promise<{initial: string|null, array: number|null, state: any}>} */
export const newGame = (/** @type {string} */ variant) => invoke("game_new", { variant });
/** @returns {Promise<any>} */
export const replay = (/** @type {string} */ variant, /** @type {string|null} */ initial, /** @type {string[]} */ entries) =>
  invoke("game_replay", { variant, initial, entries });
/** @returns {Promise<any>} */
export const play = (/** @type {string} */ variant, /** @type {string|null} */ initial, /** @type {string[]} */ entries, /** @type {string} */ entry) =>
  invoke("game_play", { variant, initial, entries, entry });
/** Go: the entry proposing these stones as dead. */
export const gameDead = (/** @type {string[]} */ stones) => invoke("game_dead", { stones });
/** @returns {Promise<{initial: string|null, entry: string, state: any}>} */
export const throwDice = (/** @type {string} */ variant, /** @type {string|null} */ initial, /** @type {string[]} */ entries) =>
  invoke("game_throw", { variant, initial, entries });
/** Backgammon: the checkers moved so far this turn (`part`); `entry` is the whole turn once the dice are used. @returns {Promise<{entry: string|null, state: any}>} */
export const step = (/** @type {string} */ variant, /** @type {string|null} */ initial, /** @type {string[]} */ entries, /** @type {string[]} */ part) =>
  invoke("game_step", { variant, initial, entries, part });
/** Senet and Ur: the Game saved as a file the user picks, with its players (empty: not named) and date (`YYYY.MM.DD`); the path, or null when cancelled. @returns {Promise<string|null>} */
export const gameSaveAs = (/** @type {string} */ variant, /** @type {string|null} */ initial, /** @type {string[]} */ entries, /** @type {string[]} */ players, /** @type {string} */ date) =>
  invoke("game_save_as", { variant, initial, entries, players, date });
/** @returns {Promise<{html: string, positions: any[]}>} */
export const rulesPage = (/** @type {string} */ family) => invoke("rules_page", { family });
/** Learn to play: the steps of a Family's Variants that are on. @returns {Promise<any[]>} */
export const learnSteps = (/** @type {string} */ family) => invoke("learn_steps", { family });
/** Learn to play: a try at step `key`, judged by Rust. @returns {Promise<{verdict: any, text: string}>} */
export const learnTry = (/** @type {string} */ key, /** @type {{from: string|null, to: string|null, drop: string|null, wire: string|null, part: string[]}} */ x) =>
  invoke("learn_try", { key, ...x });
/** Whether Play offers Learn to play for `family`: none of its Games played, no step reached. @returns {Promise<boolean>} */
export const learnOffer = (/** @type {string} */ family) => invoke("learn_offer", { family });
/** @returns {Promise<any[]>} */
export const featureList = (/** @type {string} */ query) => invoke("feature_list", { query });
export const walkList = () => invoke("walk_list");
export const walkReach = (/** @type {string} */ id, /** @type {number} */ n) => invoke("walk_reach", { id, n });
/** Back (bragd_core::history): report a move from one place to another; true when Back has somewhere to go. */
export const navGo = (/** @type {any} */ from, /** @type {any} */ to) => invoke("nav_go", { from, to });
/** Back: [place, more] or null. */
export const navBack = () => invoke("nav_back");
/** A key on Play or a board was used (its usage signal). */
export const keyUsed = () => invoke("key_used");
/** An action of Play ran, by its key or from its button: the hint naming its key, or null. */
export const actionRan = (/** @type {string} */ action, /** @type {boolean} */ byKey, /** @type {boolean} */ canShow) => invoke("action_ran", { action, byKey, canShow });
/** @returns {Promise<{wizard: boolean, cards: any[]}>} */
export const guideDue = () => invoke("guide_due");
/** @returns {Promise<any>} */
export const wizardOpen = () => invoke("wizard_open");
/** @returns {Promise<{totals: any, summary: string[]}>} */
export const wizardChosen = (/** @type {string[]} */ chosen) => invoke("wizard_chosen", { chosen });
/** @returns {Promise<string[]>} */
export const wizardDone = (/** @type {string[]} */ chosen) => invoke("wizard_done", { chosen });
export const wizardSeen = () => invoke("wizard_seen");
export const tourSeen = () => invoke("tour_seen");
/** Only the Family `family` shows: the wizard's *Only chess*. @returns {Promise<any>} */
export const familiesOnly = (/** @type {string} */ family) => invoke("families_only", { family });
/** The Tip due now, if any, counted as shown; `busy` when a live Game or the wizard is on screen. @returns {Promise<any|null>} */
export const tipNext = (/** @type {boolean} */ busy) => invoke("tip_next", { busy });
/** *Don't suggest this again* for the Tip `id`. */
export const tipSilence = (/** @type {string} */ id) => invoke("tip_silence", { id });
/** @returns {Promise<[string, any[]][]>} */
export const whatsNew = () => invoke("whats_new");
/** @returns {Promise<any[]>} */
export const noticeList = (/** @type {boolean} */ start) => invoke("notice_list", { start });
/** Closes a notice; for a hint, the next hint due comes back. @returns {Promise<any>} */
export const noticeDismiss = (/** @type {string} */ id) => invoke("notice_dismiss", { id });
/** The offer shown on entering a Family's place, if one is due. @returns {Promise<any>} */
export const familyHint = (/** @type {string} */ family) => invoke("family_hint", { family });
/** @returns {Promise<any[]>} */
export const updateCheck = () => invoke("update_check");
export const openConfig = () => invoke("open_config");
export const suggestTranslation = (/** @type {string} */ shown) => invoke("suggest_translation", { shown });
/** A path chosen with the file picker for a field: "engine", "book" or "tablebases"; null when cancelled. @returns {Promise<string|null>} */
export const pickPath = (/** @type {string} */ what) => invoke("pick_path", { what });
export const openUrl = (/** @type {string} */ url) => invoke("open_url", { url });

// Engines, Analyse, Tablebases and Opening books (gui/src-tauri/src/engine_commands.rs).
/** @typedef {{variant: string, initial: string|null, entries: string[]}} Game */
/** @returns {Promise<any>} */
export const enginesPage = (/** @type {string} */ familyKey) => invoke("engines_page", { familyKey });
/** @returns {Promise<void>} */
export const engineDefault = (/** @type {string} */ variant, /** @type {string} */ engine) => invoke("engine_default", { variant, engine });
/** @returns {Promise<void>} */
export const engineAdd = (/** @type {string} */ familyKey) => invoke("engine_add", { familyKey });
/** @returns {Promise<void>} */
export const engineRemove = (/** @type {string} */ key) => invoke("engine_remove", { key });
/** @returns {Promise<any>} */
export const engineOptions = (/** @type {string} */ key, /** @type {string} */ variant) => invoke("engine_options", { key, variant });
/** @returns {Promise<any>} */
export const engineSetOption = (/** @type {string} */ key, /** @type {string} */ name, /** @type {any} */ value) =>
  invoke("engine_set_option", { key, name, value });
/** @returns {Promise<any>} */
export const engineResetOptions = (/** @type {string} */ key) => invoke("engine_reset_options", { key });
/** @returns {Promise<void>} */
export const enginePull = (/** @type {string} */ key) => invoke("engine_pull", { key });
export const engineNetworkDownload = (/** @type {string} */ key) => invoke("engine_network_download", { key });
/** Engine matches of a Family: what a match can be set up with, and every match so far (gui/src-tauri/src/matches.rs). @returns {Promise<any>} */
export const matchesPage = (/** @type {string} */ familyKey) => invoke("matches_page", { familyKey });
/** Starts a match in the Helper: its job id. @returns {Promise<number>} */
export const matchStart = (/** @type {any} */ setup) => invoke("match_start", { setup });
/** Asks for an opening book or a file of opening lines: its path, and whether it is a Polyglot book, followed to a depth. @returns {Promise<{path: string, deep: boolean}|null>} */
export const matchBookPick = () => invoke("match_book_pick");
/** The engines there to run for a Variant, whether more could be got, and Bragd's own Bot where it plays. @returns {Promise<{engines: {key: string, name: string}[], default: string|null, more: boolean, sides: string[], bot: {key: string, name: string}|null}>} */
export const engineChoices = (/** @type {string} */ variant) => invoke("engine_choices", { variant });
/** @returns {Promise<{entry: string, notation: string}>} */
export const engineMove = (/** @type {Game} */ g, /** @type {string|null} */ engine, /** @type {number} */ ms, /** @type {number|null} */ skill) =>
  invoke("engine_move", { ...g, engine, ms, skill });
/** Stops the Engine's move under way in Play. @returns {Promise<void>} */
export const engineMoveStop = () => invoke("engine_move_stop");
/** @returns {Promise<void>} */
export const analysisStart = (/** @type {Game} */ g, /** @type {string|null} */ engine, /** @type {number} */ lines) =>
  invoke("analysis_start", { ...g, engine, lines });
/** @returns {Promise<any>} */
export const analysisNow = () => invoke("analysis_now");
/** @returns {Promise<void>} */
export const analysisStop = () => invoke("analysis_stop");
/** @returns {Promise<void>} */
/** Ur's solved tables of the Variants that are on. @returns {Promise<any[]>} */
export const urTables = () => invoke("ur_tables");
export const urTableMake = (/** @type {string} */ variant) => invoke("ur_table_make", { variant });
export const urTableDelete = (/** @type {string} */ variant) => invoke("ur_table_delete", { variant });
export const reviewStart = (/** @type {Game} */ g, /** @type {string|null} */ engine) => invoke("review_start", { ...g, engine });
/** @returns {Promise<any>} */
export const reviewNow = () => invoke("review_now");
/** @returns {Promise<void>} */
export const reviewStop = () => invoke("review_stop");
/** @returns {Promise<any>} */
export const positionKnown = (/** @type {Game} */ g) => invoke("position_known", { ...g });
/** @returns {Promise<any>} */
export const tablebaseProbe = (/** @type {Game} */ g) => invoke("tablebase_probe", { ...g });
/** @returns {Promise<any>} */
export const positionSetup = (/** @type {string} */ variant, /** @type {string} */ text) => invoke("position_setup", { variant, text });
/** @returns {Promise<any>} */
export const tablebasesPage = () => invoke("tablebases_page");
/** @returns {Promise<number>} */
export const tablebasePlan = (/** @type {string} */ set) => invoke("tablebase_plan", { set });
/** @returns {Promise<void>} */
export const tablebaseDownload = (/** @type {string} */ set) => invoke("tablebase_download", { set });
/** @returns {Promise<void>} */
export const tablebaseStop = () => invoke("tablebase_stop");
/** @returns {Promise<any[]>} */
export const booksPage = () => invoke("books_page");
/** @returns {Promise<void>} */
export const bookAdd = (/** @type {string} */ path) => invoke("book_add", { path });
/** @returns {Promise<void>} */
export const bookRemove = (/** @type {string} */ path) => invoke("book_remove", { path });

// Clubs (gui/src-tauri/src/clubs.rs).
/** The Club files known here, the Club open and the rating lists. @returns {Promise<any>} */
export const clubsPage = () => invoke("clubs_page");
/** @returns {Promise<any>} */
export const clubOpen = (/** @type {string} */ path) => invoke("club_open", { path });
/** A Club file chosen with the file dialog; null when none was. @returns {Promise<any>} */
export const clubPick = () => invoke("club_pick");
/** @returns {Promise<any>} */
export const clubCreate = (/** @type {string} */ name, /** @type {string} */ system, /** @type {string} */ director) => invoke("club_create", { name, system, director });
export const clubClose = () => invoke("club_close");
/** Takes a Club off the list; its file stays. @returns {Promise<any>} */
export const clubForget = (/** @type {string} */ path) => invoke("club_forget", { path });
/** @returns {Promise<any>} */
export const clubAdd = (/** @type {number|null} */ by, /** @type {any} */ details, /** @type {number|null} */ rating) => invoke("club_add", { by, details, rating });
/** @returns {Promise<any>} */
export const clubUpdate = (/** @type {number|null} */ by, /** @type {number} */ id, /** @type {any} */ details) => invoke("club_update", { by, id, details });
/** @returns {Promise<any>} */
export const clubRemove = (/** @type {number|null} */ by, /** @type {number} */ id) => invoke("club_remove", { by, id });
/** @returns {Promise<any>} */
export const clubRating = (/** @type {number|null} */ by, /** @type {number} */ id, /** @type {number} */ rating, /** @type {string} */ why) => invoke("club_rating", { by, id, rating, why });
/** @returns {Promise<any>} */
export const clubSystem = (/** @type {number|null} */ by, /** @type {string} */ system, /** @type {string} */ why) => invoke("club_system", { by, system, why });
/** @returns {Promise<any>} */
export const clubTakeOver = (/** @type {number|null} */ by) => invoke("club_take_over", { by });
/** The open Club's audit log entries after the newest `skip`. @returns {Promise<any[]>} */
export const clubLog = (/** @type {number} */ skip) => invoke("club_log", { skip });
/** Players in the rating lists by name or ID. @returns {Promise<any[]>} */
export const ratingSearch = (/** @type {string} */ query) => invoke("rating_search", { query });

// Tournaments of the open Club (gui/src-tauri/src/tournaments.rs). Each change gives the
// Tournament's view back; creating, removing and importing give the Club's.
/** @typedef {number|null} By */
/** @returns {Promise<any>} */
export const tournamentNew = (
  /** @type {By} */ by,
  /** @type {string} */ name,
  /** @type {any} */ system,
  /** @type {number} */ rounds,
  /** @type {string} */ date,
  /** @type {string} */ place,
  /** @type {string} */ variant,
  /** @type {any} */ handicap,
  /** @type {number|null} */ matchTo,
) => invoke("tournament_new", { by, name, system, rounds, date, place, variant, handicap, matchTo });
/** The Variants a Tournament can be played in. @returns {Promise<any[]>} */
export const tournamentVariants = () => invoke("tournament_variants");
/** @returns {Promise<any>} */
export const tournamentView = (/** @type {number} */ id) => invoke("tournament_view", { id });
/** @returns {Promise<any>} */
export const tournamentRemove = (/** @type {By} */ by, /** @type {number} */ id) => invoke("tournament_remove", { by, id });
/** @returns {Promise<any>} */
export const tournamentRegister = (/** @type {By} */ by, /** @type {number} */ id, /** @type {any} */ player, /** @type {boolean} */ here) => invoke("tournament_register", { by, id, player, here });
/** What the New Tournament form shows for a system: its tiebreaks, and whether the director declares its Rounds. @returns {Promise<{tiebreaks: {code: string, name: string}[], declaresRounds: boolean}>} */
export const tournamentDefaults = (/** @type {any} */ system) => invoke("tournament_defaults", { system });
/** @returns {Promise<any>} */
export const tournamentRegisterList = (/** @type {By} */ by, /** @type {number} */ id, /** @type {string} */ text, /** @type {boolean} */ here) => invoke("tournament_register_list", { by, id, text, here });
/** @returns {Promise<any>} */
export const tournamentStatus = (/** @type {By} */ by, /** @type {number} */ id, /** @type {number} */ player, /** @type {string} */ status) => invoke("tournament_status", { by, id, player, status });
/** @returns {Promise<any>} */
export const tournamentCheckInAll = (/** @type {By} */ by, /** @type {number} */ id) => invoke("tournament_check_in_all", { by, id });
/** @returns {Promise<any>} */
export const tournamentPair = (/** @type {By} */ by, /** @type {number} */ id) => invoke("tournament_pair", { by, id });
/** @returns {Promise<any>} */
export const tournamentPairAgain = (/** @type {By} */ by, /** @type {number} */ id, /** @type {string} */ why) => invoke("tournament_pair_again", { by, id, why });
/** The warnings a pairing made by hand raises, in words. @returns {Promise<string[]>} */
export const tournamentCheck = (/** @type {number} */ id, /** @type {any[]} */ pairs, /** @type {number|null} */ bye) => invoke("tournament_check", { id, pairs, bye });
/** @returns {Promise<any>} */
export const tournamentSetPairing = (/** @type {By} */ by, /** @type {number} */ id, /** @type {any[]} */ pairs, /** @type {number|null} */ bye, /** @type {string} */ why) =>
  invoke("tournament_set_pairing", { by, id, pairs, bye, why });
/** @returns {Promise<any>} */
export const tournamentResult = (/** @type {By} */ by, /** @type {number} */ id, /** @type {number} */ round, /** @type {number} */ board, /** @type {string|null} */ result, /** @type {string} */ why) =>
  invoke("tournament_result", { by, id, round, board, result, why });
/** @returns {Promise<any>} */
export const tournamentPlayoff = (/** @type {By} */ by, /** @type {number} */ id, /** @type {number} */ round, /** @type {number} */ board, /** @type {number|null} */ winner, /** @type {string} */ why) =>
  invoke("tournament_playoff", { by, id, round, board, winner, why });
/** @returns {Promise<any>} */
export const tournamentTeam = (/** @type {By} */ by, /** @type {number} */ id, /** @type {number} */ player, /** @type {number} */ team) => invoke("tournament_team", { by, id, player, team });
/** @returns {Promise<any>} */
export const tournamentTiebreaks = (/** @type {By} */ by, /** @type {number} */ id, /** @type {string[]} */ codes) => invoke("tournament_tiebreaks", { by, id, codes });
/** Rates the Club's members from the Tournament's games; the Club's view. @returns {Promise<any>} */
export const tournamentRate = (/** @type {By} */ by, /** @type {number} */ id) => invoke("tournament_rate", { by, id });
/** Saves `trf`, `pgn`, `html` or `bundle`; the path, or null. @returns {Promise<string|null>} */
export const tournamentExport = (/** @type {number} */ id, /** @type {string} */ kind) => invoke("tournament_export", { id, kind });
/** Adds a bundle's Tournament to the Club; the Club's view, or null. @returns {Promise<any>} */
export const tournamentImport = (/** @type {By} */ by) => invoke("tournament_import", { by });
/** Shows a Round's pairings in a window of their own. */
export const tournamentShow = (/** @type {number} */ id, /** @type {number} */ round) => invoke("tournament_show", { id, round });

// Team Leagues of the open Club (gui/src-tauri/src/leagues.rs). Each change gives the League's
// view back; creating and removing give the Club's.
/** @returns {Promise<any>} */
export const leagueNew = (/** @type {By} */ by, /** @type {string} */ name, /** @type {number} */ boards, /** @type {boolean} */ double, /** @type {string} */ date) =>
  invoke("league_new", { by, name, boards, double, date });
/** @returns {Promise<any>} */
export const leagueView = (/** @type {number} */ id) => invoke("league_view", { id });
/** @returns {Promise<any>} */
export const leagueRemove = (/** @type {By} */ by, /** @type {number} */ id) => invoke("league_remove", { by, id });
/** @returns {Promise<any>} */
export const leagueAddTeam = (/** @type {By} */ by, /** @type {number} */ id, /** @type {string} */ name, /** @type {any[]} */ players) => invoke("league_add_team", { by, id, name, players });
/** @returns {Promise<any>} */
export const leaguePair = (/** @type {By} */ by, /** @type {number} */ id) => invoke("league_pair", { by, id });
/** @returns {Promise<any>} */
export const leagueLineUp = (/** @type {By} */ by, /** @type {number} */ id, /** @type {number} */ round, /** @type {number} */ m, /** @type {boolean} */ away, /** @type {(number|null)[]} */ players) =>
  invoke("league_line_up", { by, id, round, m, away, players });
/** @returns {Promise<any>} */
export const leagueResult = (
  /** @type {By} */ by,
  /** @type {number} */ id,
  /** @type {number} */ round,
  /** @type {number} */ m,
  /** @type {number} */ board,
  /** @type {string|null} */ result,
  /** @type {string} */ why,
) => invoke("league_result", { by, id, round, m, board, result, why });
/** The language model as Settings shows it. @returns {Promise<any>} */
export const modelStatus = () => invoke("model_status");
/** Local model servers running now, with their models. @returns {Promise<any[]>} */
export const modelFind = () => invoke("model_find");
/** The models a server offers. @returns {Promise<string[]>} */
export const modelModels = () => invoke("model_models");
/** Keeps a key for the address set, in the keychain; empty removes it. @returns {Promise<any>} */
export const modelKey = (/** @type {string} */ key) => invoke("model_key", { key });
/** Whether to offer Translate on a Comment, and its kept translation. @returns {Promise<any>} */
export const commentView = (/** @type {string} */ text) => invoke("comment_view", { text });
/** A Comment translated into the reader's language. @returns {Promise<any>} */
export const commentTranslate = (/** @type {string} */ text) => invoke("comment_translate", { text });
/** Commentary on the Game's last move: whether it can be written, why not, and the one kept. @returns {Promise<any>} */
export const commentaryView = (/** @type {Game} */ g, /** @type {string|null} */ engine) => invoke("commentary_view", { ...g, engine });
/** Commentary on the Game's last move, written by the language model through the shared queue. @returns {Promise<any>} */
export const commentaryWrite = (/** @type {Game} */ g, /** @type {string|null} */ engine) => invoke("commentary_write", { ...g, engine });
/** Peers as Settings shows them; with `hello`, each is asked whether it is there. @returns {Promise<any>} */
export const peersView = (/** @type {boolean} */ hello) => invoke("peers_view", { hello });
/** The Helper listens for Peers, or stops, as Settings say now. @returns {Promise<any>} */
export const peersApply = () => invoke("peers_apply");
/** Shows a pairing code. @returns {Promise<any>} */
export const pairShow = () => invoke("pair_show");
/** Takes the pairing code away. @returns {Promise<any>} */
export const pairHide = () => invoke("pair_hide");
/** Pairs with the machine at `addr` that shows `code`. @returns {Promise<any>} */
export const pairWith = (/** @type {string} */ addr, /** @type {string} */ code) => invoke("pair_with", { addr, code });
/** Forgets a Peer, and tells it. @returns {Promise<any>} */
export const peerUnpair = (/** @type {string} */ id) => invoke("peer_unpair", { id });
/** Other Helpers on the home network. @returns {Promise<any[]>} */
export const peersLook = () => invoke("peers_look");
/** Takes what is new from every Peer now, in the background. @returns {Promise<any>} */
export const peersSync = () => invoke("peers_sync");

// Play online (bragd-online, gui/src-tauri/src/online.rs), on the server `server`: lichess,
// lishogi or ogs.
/** The servers on offer for the Families that are on. @returns {Promise<any[]>} */
export const onlineServers = () => invoke("online_servers");
/** The page: the account, the challenges, the Game and its chat. @returns {Promise<any>} */
export const onlineView = (/** @type {string} */ server) => invoke("online_view", { server });
/** Signs in in the browser; resolves once it came back. @returns {Promise<any>} */
export const onlineSignIn = (/** @type {string} */ server) => invoke("online_sign_in", { server });
export const onlineCancelSignIn = (/** @type {string} */ server) => invoke("online_cancel_sign_in", { server });
/** @returns {Promise<any>} */
export const onlineSignOut = (/** @type {string} */ server) => invoke("online_sign_out", { server });
/** @returns {Promise<any>} */
export const onlineReconnect = (/** @type {string} */ server) => invoke("online_reconnect", { server });
/** `time` is one of the page's `times`. @returns {Promise<any>} */
export const onlineSeek = (/** @type {string} */ server, /** @type {string} */ variant, /** @type {string} */ time, /** @type {boolean} */ rated) =>
  invoke("online_seek", { server, variant, time, rated });
export const onlineSeekCancel = (/** @type {string} */ server) => invoke("online_seek_cancel", { server });
/** `time` is one of the page's `challengeTimes`. @returns {Promise<any>} */
export const onlineChallenge = (/** @type {string} */ server, /** @type {string} */ user, /** @type {string} */ variant, /** @type {string} */ time, /** @type {boolean} */ rated, /** @type {string} */ color) =>
  invoke("online_challenge", { server, user, variant, time, rated, color });
/** Accepts, declines or cancels a challenge. @returns {Promise<any>} */
export const onlineAnswer = (/** @type {string} */ server, /** @type {string} */ id, /** @type {string} */ what) => invoke("online_answer", { server, id, what });
export const onlineMove = (/** @type {string} */ server, /** @type {string} */ entry) => invoke("online_move", { server, entry });
/** draw, no_draw, takeback, no_takeback, resign, abort, score or leave. */
export const onlineAction = (/** @type {string} */ server, /** @type {string} */ what) => invoke("online_action", { server, what });
export const onlineSay = (/** @type {string} */ server, /** @type {string} */ text) => invoke("online_say", { server, text });

// Play with Friends (bragd-online's bragd_server, gui/src-tauri/src/friends.rs): the account on
// the Bragd server, Friends and Clubs. Its Games are Play online's, on the server `bragd`.
/** @returns {Promise<any>} */
export const friendsView = () => invoke("friends_view");
/** Whether the webview has WebRTC, for Calls (Rust decides what follows). @returns {Promise<void>} */
export const webviewWebrtc = (/** @type {boolean} */ has) => invoke("webview_webrtc", { has });
export const friendsSignIn = (/** @type {string} */ email, /** @type {string} */ password) => invoke("friends_sign_in", { email, password });
export const friendsSignUp = (/** @type {string} */ email, /** @type {string} */ password) => invoke("friends_sign_up", { email, password });
export const friendsSignInWith = (/** @type {string} */ provider) => invoke("friends_sign_in_with", { provider });
export const friendsName = (/** @type {string} */ name) => invoke("friends_name", { name });
export const friendsDeleteAccount = (/** @type {string} */ confirm, /** @type {boolean} */ keepGames) => invoke("friends_delete_account", { confirm, keepGames });
export const friendsClubFriends = (/** @type {boolean} */ on) => invoke("friends_club_friends", { on });
/** A Friends action: `friends`, `friends/remove`, `invites`, `invites/redeem`, `blocks`, `blocks/remove`, `reports`, `clubs`, `clubs/join`, `clubs/leave`. */
export const friendsChat = (/** @type {boolean} */ on) => invoke("friends_chat", { on });
export const friendsKeep = (/** @type {boolean} */ on) => invoke("friends_keep", { on });
export const friendsCallWant = (/** @type {string} */ channel, /** @type {boolean} */ on) => invoke("friends_call_want", { channel, on });
export const friendsCallSignal = (/** @type {any} */ signal) => invoke("friends_call_signal", { signal });
/** @returns {Promise<any[]>} */
export const friendsCallTake = () => invoke("friends_call_take");
export const friendsAct = (/** @type {string} */ what, /** @type {any} */ body) => invoke("friends_act", { what, body });

// Online Tournaments on the Bragd server (gui/src-tauri/src/online_tournaments.rs).
export const otList = () => invoke("ot_list");
export const otView = (/** @type {string} */ id) => invoke("ot_view", { id });
export const otInvite = (/** @type {string} */ code) => invoke("ot_invite", { code });
export const otJoin = (/** @type {string} */ id, /** @type {string|null} */ invite) => invoke("ot_join", { id, invite });
export const otAct = (/** @type {string} */ id, /** @type {string} */ what, /** @type {any} */ body = {}) => invoke("ot_act", { id, what, body });
export const otCreate = (/** @type {any} */ form) => invoke("ot_create", form);
export const otBringHome = (/** @type {number} */ by, /** @type {number} */ id) => invoke("ot_bring_home", { by, id });
export const otWatch = (/** @type {string} */ code) => invoke("ot_watch", { code });
export const sideBoardsOpen = (/** @type {string} */ id) => invoke("side_boards_open", { id });
