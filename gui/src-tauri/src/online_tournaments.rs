//! Online Tournaments (`bragd_online::tournaments`): a Club's Tournament run by the Bragd server.
//! The director hands it over from the Clubs page and brings its results home there; everyone
//! else finds it on Play with Friends, reads its rules, joins, plays its Games on Play online, and
//! watches the other boards. The record is the Club file's own Tournament, so its standings are
//! worked out as over the board ([`crate::tournaments::view`]).

use bragd_clubs::export::FORMAT;
use bragd_clubs::tournament::{Status, Tournament};
use bragd_core::t;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State};

use crate::clubs::{Held, on};
use crate::{Ctx, Res};

/// The Bragd server, signed in from the keychain as Play with Friends signs in: the Side boards
/// window can be the first to ask.
fn server() -> &'static bragd_online::bragd_server::BragdServer {
    let s = crate::friends::server();
    let _ = bragd_online::Play::open(s);
    s
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn family_of(variant: &str) -> &'static str {
    bragd_games::variant(variant).map_or("", |v| v.family().key())
}

/// A Tournament as the list shows it.
#[derive(Serialize)]
pub struct Listed {
    id: String,
    name: String,
    /// How it stands, in words.
    status: String,
    /// Its Club, or for an open arena words saying it is open to anyone.
    club: String,
    variant: String,
    joined: bool,
    director: bool,
    arena: bool,
    open: bool,
}

/// `open`, `running`, `paused` or `over`, in words.
fn status_text(status: &str) -> String {
    t!(&format!("online_tournaments.status.{status}"))
}

/// The Tournaments of the user's Clubs on the Bragd server, and those they play in, of the
/// Families and Variants turned on.
#[tauri::command(async)]
pub fn ot_list(ctx: State<'_, Ctx>) -> Res<Vec<Listed>> {
    let cfg = ctx.cfg();
    Ok(server()
        .tournaments()?
        .iter()
        .filter(|t| cfg.variant_on(t["variant"].as_str().unwrap_or_default()))
        .map(|t| Listed {
            id: s(&t["id"]),
            name: s(&t["name"]),
            status: status_text(t["status"].as_str().unwrap_or_default()),
            club: t["club"].as_str().map_or_else(|| t!("online_tournaments.open_arena"), str::to_string),
            open: t["open"] == true,
            variant: t!(&format!("variant.{}", s(&t["variant"]))),
            joined: t["joined"].as_bool().unwrap_or(false),
            director: t["director"].as_bool().unwrap_or(false),
            arena: t["arena"].as_bool().unwrap_or(false),
        })
        .collect())
}

/// The rules a player accepts on joining, one line each, in the user's language: the same
/// lines as the docs' page.
fn rules(r: &Value) -> Vec<String> {
    let n = |k: &str| r[k].as_u64().unwrap_or(0).to_string();
    let mut out = vec![];
    if r["open"] == true {
        out.push(t!("online_tournaments.rules.open"));
    }
    // Who may join, by server rating in the Variant's Family.
    match (r["min_rating"].as_u64(), r["max_rating"].as_u64()) {
        (Some(lo), Some(hi)) => out.push(t!("online_tournaments.rules.rating_between", "min" => lo.to_string(), "max" => hi.to_string())),
        (Some(lo), None) => out.push(t!("online_tournaments.rules.rating_min", "min" => lo.to_string())),
        (None, Some(hi)) => out.push(t!("online_tournaments.rules.rating_max", "max" => hi.to_string())),
        (None, None) => {}
    }
    if let Some(n) = r["min_games"].as_u64().filter(|&n| n > 0) {
        out.push(t!("online_tournaments.rules.min_games", "games" => n.to_string()));
    }
    if let Some(m) = r["arena_minutes"].as_u64() {
        out.push(t!("online_tournaments.rules.arena", "minutes" => m.to_string()));
        out.push(t!("online_tournaments.rules.arena_score"));
    }
    out.extend([
        t!("online_tournaments.rules.time", "minutes" => n("minutes"), "increment" => n("increment")),
        // An open arena has no Club rating to change.
        t!(match (r["rated"] == true, r["open"] == true) {
            (true, false) => "online_tournaments.rules.rated",
            (true, true) => "online_tournaments.rules.rated_open",
            _ => "online_tournaments.rules.casual",
        }),
        t!("online_tournaments.rules.absent", "minutes" => n("absent_minutes")),
        t!("online_tournaments.rules.disconnected"),
        t!("online_tournaments.rules.withdraw"),
        t!("online_tournaments.rules.chat"),
    ]);
    if r["in_loop"] == true {
        out.push(t!("online_tournaments.rules.in_loop", "minutes" => n("loop_minutes")));
    }
    out
}

/// A board of the Round under way, with its Game live.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    /// Its number: the board, or in an arena the Game's (from 0).
    board: u64,
    /// Its Round (from 0) and its board there, for a director's result.
    round: u64,
    at: u64,
    game: String,
    /// `waiting`, `playing` or `over`, and in words.
    status: String,
    status_text: String,
    white: String,
    black: String,
    /// The board's result as crosstables write it, once there is one.
    result: String,
    moves: Vec<String>,
    initial: Option<String>,
    clock: Value,
    /// The Game's seat of the board's White: 1 where the Variant seats Black first (go).
    white_seat: usize,
    /// A backgammon match's score so far, White's then Black's.
    score: Option<[u32; 2]>,
}

/// A Spectators' Chat line.
#[derive(Serialize)]
pub struct Line {
    name: String,
    mine: bool,
    text: String,
}

/// A Club member and the account linked to them, for the director.
#[derive(Serialize)]
pub struct Linked {
    member: i64,
    name: String,
    account: Option<String>,
}

/// An online Tournament as its page shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    id: String,
    name: String,
    status: String,
    status_text: String,
    variant: String,
    family: &'static str,
    rules: Vec<String>,
    /// Standings, crosstable and Rounds, as over the board.
    table: crate::tournaments::View,
    boards: Vec<Board>,
    /// The user's place among the players, and how they stand.
    seat: Option<usize>,
    player_status: Option<Status>,
    ready: bool,
    playing: bool,
    director: bool,
    /// An open arena, which anyone signed in may join and report from.
    open: bool,
    /// One of the server's moderators, and what players reported from this arena.
    moderator: bool,
    reports: Vec<Report>,
    /// Spectators' Chat; none while the user's own Game is on, or through a watch code.
    chat: Option<Vec<Line>>,
    /// Seconds until the server goes ahead without the director.
    pairing_due: Option<i64>,
    forfeit_due: Option<i64>,
    blocked: Option<String>,
    /// An arena's time, and who is on a streak.
    arena: Option<ArenaTime>,
    streaks: Vec<bool>,
    invite: Option<String>,
    watch: Option<String>,
    members: Vec<Linked>,
    accounts: Vec<String>,
}

/// A player reported from an arena: their name, their seat when they play in it, and why.
#[derive(Serialize, serde::Deserialize)]
pub struct Report {
    name: Option<String>,
    seat: Option<usize>,
    reason: String,
}

/// An arena's length in minutes, and the seconds until it starts and until its last pairing.
#[derive(Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArenaTime {
    minutes: u64,
    #[serde(alias = "starts_in")]
    starts_in: i64,
    #[serde(alias = "ends_in")]
    ends_in: i64,
}

fn tournament_of(v: &Value) -> Res<Tournament> {
    let mut t = v["tournament"].clone();
    FORMAT.upgrade(&mut t).map_err(|e| e.to_string())?;
    serde_json::from_value(t).map_err(|e| e.to_string())
}

fn view_of(v: &Value) -> Res<View> {
    let t = tournament_of(v)?;
    let name = |p: &Value| p.as_u64().and_then(|p| t.players.get(p as usize)).map(|p| p.name.clone()).unwrap_or_default();
    let boards = v["boards"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|b| {
            let (i, round) = (b["board"].as_u64().unwrap_or(0), b["round"].as_u64().unwrap_or(0).saturating_sub(1));
            let g = t.played.get(round as usize).and_then(|r| r.games.get(i as usize));
            let status = s(&b["status"]);
            let white_seat = usize::from(b["white_seat"].as_u64() == Some(1));
            Board {
                board: if v["arena"].is_null() { i } else { round },
                round,
                at: i,
                game: s(&b["game"]),
                status_text: t!(&format!("online_tournaments.board.{status}")),
                status,
                white: g.map(|g| name(&json!(g.white))).unwrap_or_default(),
                black: g.map(|g| name(&json!(g.black))).unwrap_or_default(),
                result: g.and_then(|g| g.result).map_or(String::new(), |o| o.text().into()),
                moves: b["moves"].as_array().map(|m| m.iter().map(s).collect()).unwrap_or_default(),
                initial: b["initial"].as_str().map(str::to_string),
                clock: b["clock"].clone(),
                white_seat,
                score: serde_json::from_value::<[u32; 2]>(b["score"].clone()).ok().map(|s| [s[white_seat], s[1 - white_seat]]),
            }
        })
        .collect();
    let seat = v["seat"].as_u64().map(|p| p as usize);
    let links = v["links"].as_array().cloned().unwrap_or_default();
    let members = v["roster"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let member = m["member"].as_i64().unwrap_or(0);
            let account = links.iter().find(|l| l["member"].as_i64() == Some(member)).map(|l| s(&l["name"]));
            Linked { member, name: s(&m["name"]), account }
        })
        .collect();
    let status = s(&v["status"]);
    Ok(View {
        id: s(&v["id"]),
        name: t.name.clone(),
        status_text: status_text(&status),
        status,
        variant: t!(&format!("variant.{}", t.variant)),
        family: family_of(&t.variant),
        rules: rules(&v["rules"]),
        boards,
        player_status: seat.and_then(|p| t.players.get(p)).map(|p| p.status),
        seat,
        ready: v["ready"].as_bool().unwrap_or(false),
        playing: v["playing"].as_bool().unwrap_or(false),
        director: v["director"].as_bool().unwrap_or(false),
        open: v["rules"]["open"] == true,
        moderator: v["moderator"] == true,
        reports: serde_json::from_value(v["reports"].clone()).unwrap_or_default(),
        chat: v["chat"].as_array().map(|a| {
            a.iter()
                .map(|l| Line { name: l["name"].as_str().map_or_else(|| t!("friends.deleted_player"), str::to_string), mine: l["mine"] == true, text: s(&l["text"]) })
                .collect()
        }),
        pairing_due: v["pairing_due"].as_i64(),
        forfeit_due: v["forfeit_due"].as_i64(),
        blocked: v["blocked"].as_str().map(|k| t!(k)),
        arena: serde_json::from_value(v["arena"].clone()).ok(),
        streaks: {
            let games: Vec<_> = t.played.iter().flat_map(|r| r.games.iter().copied()).collect();
            bragd_clubs::arena::scores(t.players.len(), &games).iter().map(|s| s.streak && !v["arena"].is_null()).collect()
        },
        invite: v["invite"].as_str().map(str::to_string),
        watch: v["watch"].as_str().map(str::to_string),
        members,
        accounts: v["accounts"].as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default(),
        table: crate::tournaments::view(0, t),
    })
}

/// Whether the user is a player who is there for the Round and has not said so yet: their
/// Bragd says so while this page is open.
fn due_ready(v: &Value) -> bool {
    let Some(p) = v["seat"].as_u64() else { return false };
    v["status"] == "running" && v["ready"] == false && v["tournament"]["players"][p as usize]["status"] == "here"
}

/// A Tournament, moved on to now. A player who is checked in is there for the Round.
#[tauri::command(async)]
pub fn ot_view(id: String) -> Res<View> {
    let mut v = server().tournament(&id)?;
    if due_ready(&v) {
        v = server().tournament_act(&id, "ready", &json!({}))?;
    }
    view_of(&v)
}

/// The Tournament an invite code is for, and the rules to accept before joining.
#[derive(Serialize)]
pub struct Invite {
    id: String,
    name: String,
    rules: Vec<String>,
}

#[tauri::command(async)]
pub fn ot_invite(code: String) -> Res<Invite> {
    let v = server().tournament_invite(&code)?;
    Ok(Invite { id: s(&v["id"]), name: s(&v["name"]), rules: rules(&v["rules"]) })
}

/// Joins, the rules accepted: as a linked member, or as a guest with `invite`.
#[tauri::command(async)]
pub fn ot_join(id: String, invite: Option<String>) -> Res<View> {
    let v = server().tournament_act(&id, "join", &json!({ "accept": true, "invite": invite }))?;
    if v["rules"]["open"] == true {
        bragd_core::tips::used("open_arenas");
    } else if v["arena"].is_null() {
        bragd_core::tips::used("online_tournaments");
    } else {
        bragd_core::tips::used("arenas");
    }
    view_of(&v)
}

/// A player's or the director's action ([`bragd_online::bragd_server::BragdServer::tournament_act`]).
#[tauri::command(async)]
pub fn ot_act(id: String, what: String, body: Value) -> Res<View> {
    view_of(&server().tournament_act(&id, &what, &body)?)
}

/// Hands Tournament `id` of the open Club to the Bragd server, for the members of the server's
/// Club `club`: the Club's members go with it, so that the director can link them to their
/// accounts. Its id on the server.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments, reason = "one argument per field of the Run online form")]
pub fn ot_create(
    by: i64,
    id: i64,
    club: String,
    minutes: u32,
    increment: u32,
    rated: bool,
    in_loop: bool,
    loop_minutes: u32,
    absent_minutes: u32,
    arena_minutes: Option<u32>,
    starts_at: Option<i64>,
    open: bool,
    min_rating: Option<u32>,
    max_rating: Option<u32>,
    min_games: Option<u32>,
    held: State<'_, Held>,
) -> Res<String> {
    let (t, roster) = on(&held, |c| {
        let roster: Vec<Value> = c.members()?.iter().map(|m| json!({ "member": m.id, "name": m.name, "rating": m.rating.rating.round() as u32 })).collect();
        Ok((c.tournament(id)?, roster))
    })?;
    if !t.online.is_empty() {
        return Err(t!("tournaments.error.online"));
    }
    if !t.played.is_empty() {
        return Err(t!("tournaments.error.started"));
    }
    let mut body = serde_json::to_value(&t).map_err(|e| e.to_string())?;
    FORMAT.stamp(&mut body);
    let v = server().tournament_create(&json!({
        "club": club, "tournament": body, "roster": roster, "minutes": minutes, "increment": increment, "rated": rated,
        "in_loop": in_loop, "loop_minutes": loop_minutes, "absent_minutes": absent_minutes,
        "arena_minutes": arena_minutes, "starts_at": starts_at,
        "open": open, "min_rating": min_rating, "max_rating": max_rating, "min_games": min_games,
    }))?;
    let online = s(&v["id"]);
    on(&held, |c| {
        c.change_tournament(by, id, |t, _| {
            t.online = online.clone();
            Ok(())
        })
    })?;
    if open {
        bragd_core::tips::used("open_arenas");
    } else if arena_minutes.is_some() {
        bragd_core::tips::used("arenas");
    } else {
        bragd_core::tips::used("online_tournaments");
    }
    Ok(online)
}

/// Brings Tournament `id` of the open Club home from the Bragd server: its Rounds and results,
/// and the Club ratings of each members' Game that ended. How many Games were rated.
#[tauri::command(async)]
pub fn ot_bring_home(by: i64, id: i64, held: State<'_, Held>) -> Res<usize> {
    let online = on(&held, |c| Ok(c.tournament(id)?.online))?;
    if online.is_empty() {
        return Err(t!("tournaments.error.not_online"));
    }
    let remote = tournament_of(&server().tournament(&online)?)?;
    on(&held, |c| c.bring_home(by, id, &remote))
}

/// A Tournament through its public watch link's code, without signing in.
#[tauri::command(async)]
pub fn ot_watch(code: String) -> Res<View> {
    view_of(&server().tournament_watch(&code)?)
}

/// The Side boards window's label, title and app id: fixed, so a window manager's rule can
/// match it (`docs/clubs/online-tournaments.md`).
const SIDE: &str = "side-boards";
const SIDE_TITLE: &str = "Bragd – Side boards";

/// Opens the Side boards window on Tournament `id`, or shows it the Tournament when it is open:
/// the other boards live beside the user's own Game. It never takes the focus from the Game.
#[tauri::command(async)]
pub fn side_boards_open(id: String, app: AppHandle) -> Res<()> {
    let url = format!("index.html?side-boards={}", urlencode(&id));
    if let Some(w) = app.get_webview_window(SIDE) {
        // Shown the Tournament, but not brought forward: the Game keeps the focus.
        return w.eval(format!("location.replace({:?})", format!("/{url}"))).map_err(|e| e.to_string());
    }
    let mut b = tauri::WebviewWindowBuilder::new(&app, SIDE, tauri::WebviewUrl::App(url.into()))
        .title(SIDE_TITLE)
        .focused(false)
        .inner_size(720.0, 520.0)
        .min_inner_size(240.0, 240.0);
    // On Wayland an app does not place its windows: the compositor does.
    let placed = !wayland();
    if let Some(p) = bragd_core::state::AppState::load().side_boards {
        b = b.inner_size(p.width.max(240.0), p.height.max(240.0));
        if placed {
            b = b.position(p.x, p.y);
        }
    }
    let w = b.build().map_err(|e| e.to_string())?;
    // On Wayland the compositor focuses a new window whatever it asks, and refuses to give the
    // focus back to the Game: a window rule keeps it (`docs/clubs/online-tournaments.md`).
    w.on_window_event({
        let w = w.clone();
        move |e| {
            if matches!(e, tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) | tauri::WindowEvent::CloseRequested { .. }) {
                remember(&w);
            }
        }
    });
    bragd_core::tips::used("side_boards");
    Ok(())
}

/// Keeps the Side boards window's place and size for the next time. The size is the page's, as
/// `inner_size` sets it: on Wayland the window's own counts GTK's title bar and shadow, so it
/// would grow at each opening.
fn remember(w: &tauri::WebviewWindow) {
    let (Ok(scale), Ok(size), Ok(pos)) = (w.scale_factor(), w.as_ref().size(), w.outer_position()) else { return };
    let (size, pos) = (size.to_logical::<f64>(scale), pos.to_logical::<f64>(scale));
    let placed = bragd_core::state::Placed { x: pos.x, y: pos.y, width: size.width, height: size.height };
    let _ = bragd_core::state::AppState::update(|st| st.side_boards = Some(placed));
}

fn wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var("GDK_BACKEND").map_or(true, |b| !b.starts_with("x11"))
}

fn urlencode(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}
