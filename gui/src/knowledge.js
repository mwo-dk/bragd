// The Tauri commands of Knowledge (gui/src-tauri/src/knowledge.rs): the Helper and its jobs,
// Foreign databases, Libraries, Slices, Sources and Disk use. Every text and value comes from
// Rust; the pages only draw them and send back what the user chose.
import { invoke } from "@tauri-apps/api/core";

/** @typedef {Record<string, any>} Obj */

/** @returns {Promise<any>} */
export const helperStatus = () => invoke("helper_status");
/** @returns {Promise<any>} */
export const helperRetry = () => invoke("helper_retry");
export const jobCancel = (/** @type {number} */ id) => invoke("job_cancel", { id });

/** @returns {Promise<any>} */
export const dbPick = () => invoke("db_pick");
/** @returns {Promise<any>} */
/** @returns {Promise<any>} */
export const dbCurrent = () => invoke("db_current");
export const dbClose = () => invoke("db_close");
/** @returns {Promise<any>} */
export const dbRows = (/** @type {Obj} */ query, /** @type {number} */ from, /** @type {number} */ count) => invoke("db_rows", { query, from, count });
/** @returns {Promise<any>} */
export const dbGame = (/** @type {number} */ id) => invoke("db_game", { id });
/** @returns {Promise<number>} */
export const dbImport = () => invoke("db_import");
/** What importing the open file would take: `{ ask, short, lines }`. @returns {Promise<any>} */
export const dbImportCheck = () => invoke("db_import_check");
/** @returns {Promise<any>} */
export const dbSaveAs = () => invoke("db_save_as");
/** @returns {Promise<any>} */
export const dbSaveTo = () => invoke("db_save_to");

/** @returns {Promise<any[]>} */
/** The Libraries, counted for `family`'s page (every Family without one). */
export const libraries = (/** @type {string|null} */ family = null) => invoke("libraries_list", { family });
/** @returns {Promise<any>} */
export const libraryRows = (/** @type {string} */ path, /** @type {Obj} */ query, /** @type {number} */ from, /** @type {number} */ count) =>
  invoke("library_rows", { path, query, from, count });
/** @returns {Promise<any>} */
export const libraryGame = (/** @type {string} */ path, /** @type {number} */ id) => invoke("library_game", { path, id });
/** @returns {Promise<any>} */
export const dbPlayer = (/** @type {string} */ name) => invoke("db_player", { name });
export const libraryPlayer = (/** @type {string} */ path, /** @type {string} */ name) => invoke("library_player", { path, name });
/** @returns {Promise<[string, number][]>} */
export const libraryPlayers = (/** @type {string} */ path, /** @type {string} */ text) => invoke("library_players", { path, text });
/** @returns {Promise<any>} */
export const libraryReview = (/** @type {string} */ path, /** @type {string|null} */ family = null) => invoke("library_review", { path, family });
/** @returns {Promise<number>} */
export const libraryDedupe = (/** @type {string} */ path) => invoke("library_dedupe", { path });
export const libraryExport = (/** @type {string} */ path) => invoke("library_export", { path });
export const positionsExport = () => invoke("positions_export");
export const positionsImport = () => invoke("positions_import");
/** @returns {Promise<number>} */
export const libraryPrune = (/** @type {boolean} */ dryRun) => invoke("library_prune", { dryRun });
/** @returns {Promise<{list: {id: string, name: string}[], choices: {id: string, name: string}[]}>} */
export const priorityGet = (/** @type {string|null} */ family = null) => invoke("priority_get", { family });
/** @returns {Promise<{list: {id: string, name: string}[], choices: {id: string, name: string}[]}>} */
export const prioritySave = (/** @type {string[]} */ list, /** @type {string|null} */ family = null) => invoke("priority_save", { list, family });

/** @returns {Promise<Record<string, any[]>>} */
export const slices = () => invoke("slices_list");
export const sliceSave = (/** @type {string} */ library, /** @type {string} */ name, /** @type {Obj} */ query) => invoke("slice_save", { library, name, query });
/** @returns {Promise<string>} */
export const sliceMaterialise = (/** @type {string} */ library, /** @type {string} */ name) => invoke("slice_materialise", { library, name });
/** @returns {Promise<string>} */
export const positionKey = (/** @type {string} */ family, /** @type {string} */ fen) => invoke("position_key", { family, fen });

/** @returns {Promise<any>} */
export const sources = () => invoke("sources_list");
export const sourceSet = (/** @type {string} */ id, /** @type {Obj} */ options, /** @type {string | null} */ diskCap = null, /** @type {string | null} */ maxDownload = null) =>
  invoke("source_set", { id, options, diskCap, maxDownload });
export const sourceAdd = (/** @type {string} */ name, /** @type {string} */ url) => invoke("source_add", { name, url });
export const sourceRemove = (/** @type {string} */ id) => invoke("source_remove", { id });
/** @returns {Promise<number>} */
export const sourceFetch = (/** @type {string} */ id) => invoke("source_fetch", { id });
export const sourceFetchGame = (/** @type {string} */ id, /** @type {string} */ game) => invoke("source_fetch_game", { id, game });
/** @returns {Promise<number>} */
export const sourceAllow = (/** @type {string} */ id) => invoke("source_allow", { id });
/** @returns {Promise<number>} */
export const sourceStrip = (/** @type {string} */ id, /** @type {boolean} */ dryRun) => invoke("source_strip", { id, dryRun });

/** @returns {Promise<any>} */
export const diskReport = () => invoke("disk_report");
export const diskLimitsSet = (/** @type {string} */ total, /** @type {string} */ freeBelow, /** @type {Record<string, string>} */ items) =>
  invoke("disk_limits_set", { total, freeBelow, items });

/** An error from a command, as text. */
export const why = (/** @type {any} */ e) => String(e?.reason ?? e);
export const sliceAnalyse = (/** @type {string} */ library, /** @type {string} */ name, /** @type {string} */ family, /** @type {{engine: string, minVersion: string}[]} */ engines, /** @type {number | null} */ depth, /** @type {number | null} */ seconds, /** @type {number} */ top) =>
  invoke("slice_analyse", { library, name, family, engines, depth, seconds, top });
/** @returns {Promise<number>} the judged moves of the Slice the model would write Commentary on */
export const sliceCommentaryCount = (/** @type {string} */ library, /** @type {string} */ name, /** @type {string} */ family) => invoke("slice_commentary_count", { library, name, family });
/** @returns {Promise<number>} the Helper job's id */
export const sliceCommentary = (/** @type {string} */ library, /** @type {string} */ name, /** @type {string} */ family) => invoke("slice_commentary", { library, name, family });
/** @returns {Promise<{engines: {key: string, name: string}[], defaults: string[], more: boolean}>} */
export const backgroundEngines = (/** @type {string[]} */ variants) => invoke("background_engines", { variants });
export const storeReport = () => invoke("store_report");
export const storePrune = (/** @type {string} */ what) => invoke("store_prune", { what });
