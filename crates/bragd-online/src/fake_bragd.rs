//! A fake Bragd server on 127.0.0.1, for tests and screenshots: the game service's API and the
//! part of Supabase Auth Bragd uses, in memory, on one port. The account is BragdTester (password
//! `bragd-fake`). Anna is a Friend and challenges to chess, Bo is a Friend through the Club
//! Skakklubben, and Carl asks to be a Friend. In a Game, the opponent answers each move with the
//! first legal one, by Bragd's rules.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::fake::{Fake, Reply, Request};

/// The token the fake hands out and accepts.
pub const TOKEN: &str = "fake-access";
pub const REFRESH: &str = "fake-refresh";
pub const PASSWORD: &str = "bragd-fake";

#[derive(Clone, Debug)]
pub struct Game {
    pub id: String,
    pub opponent: String,
    pub first: bool,
    pub challenger: bool,
    pub variant: String,
    pub status: String,
    pub result: String,
    pub reason: String,
    pub moves: Vec<String>,
    /// Who moves first, as backgammon's opening throw decided.
    pub initial: Option<String>,
    pub rated: bool,
    /// The clock as `/v1/state` gives it, or null.
    pub clock: Value,
    pub draw_offered: bool,
    pub friend: bool,
    pub chat_mine: bool,
    pub chat_theirs: bool,
    pub keep_mine: bool,
    /// (mine, text)
    pub lines: Vec<(bool, String)>,
    /// A Club arena's Game, where a player may go berserk; and who did, first seat first.
    pub arena: bool,
    pub berserk: [bool; 2],
}

/// What the fake holds; tests read and change it.
#[derive(Clone, Debug)]
pub struct World {
    pub me: Option<String>,
    pub friends: Vec<(String, bool)>,
    pub asked: Vec<String>,
    pub asking: Vec<String>,
    pub blocked: Vec<String>,
    pub club_friends: bool,
    pub games: Vec<Game>,
    pub reports: Vec<(String, String)>,
    /// The account was deleted, and whether its ended Games were left to the others.
    pub deleted: Option<bool>,
    /// The opponent says yes to a Chat at once, and greets: for the screenshots.
    pub agree: bool,
    /// The open seeks, as `/v1/state` gives them: Bo's to start with.
    pub seeks: Vec<Value>,
    pub ratings: Value,
    /// The online Tournaments, as `/v1/tournaments/<id>` gives them ([`tournaments`]).
    pub tournaments: Vec<Value>,
    next: u32,
}

impl Default for World {
    fn default() -> World {
        World {
            me: Some("BragdTester".into()),
            friends: vec![("Anna".into(), false), ("Bo".into(), true)],
            asked: vec!["Carl".into()],
            asking: vec![],
            blocked: vec![],
            club_friends: true,
            games: vec![Game {
                id: "g-anna".into(),
                opponent: "Anna".into(),
                first: true,
                challenger: false,
                variant: "chess".into(),
                status: "offered".into(),
                result: String::new(),
                reason: String::new(),
                moves: vec![],
                initial: None,
                rated: false,
                clock: Value::Null,
                draw_offered: false,
                friend: true,
                chat_mine: false,
                chat_theirs: false,
                keep_mine: false,
                lines: vec![],
                arena: false,
                berserk: [false; 2],
            }],
            reports: vec![],
            deleted: None,
            agree: false,
            seeks: vec![json!({ "id": "s-bo", "name": "Bo", "variant": "shogi", "minutes": 10, "increment": 5, "rated": true, "mine": false })],
            ratings: json!([{ "family": "chess", "rating": 1612.4, "deviation": 64.0, "games": 23 }, { "family": "shogi", "rating": 1480.0, "deviation": 190.0, "games": 3 }]),
            tournaments: tournaments(),
            next: 1,
        }
    }
}

impl World {
    fn state(&self) -> Value {
        let games: Vec<Value> = self
            .games
            .iter()
            .map(|g| {
                json!({ "id": g.id, "opponent": g.opponent, "first": g.first, "challenger": g.challenger, "variant": g.variant,
                    "status": g.status, "result": g.result, "reason": g.reason, "moves": g.moves, "initial": g.initial, "rated": g.rated, "clock": g.clock, "draw_offered": g.draw_offered, "draw_asked": false,
                    "friend": g.friend, "opponent_id": format!("id-{}", g.opponent.to_lowercase()),
                    "chat": { "mine": g.chat_mine, "theirs": g.chat_theirs, "keep_mine": g.keep_mine, "keep_theirs": false,
                        "lines": g.lines.iter().map(|(m, t)| json!({ "mine": m, "text": t })).collect::<Vec<_>>() },
                    "tournament": if g.arena { json!({ "id": "arena-1", "round": 1, "name": "Julearena", "arena": true }) } else { Value::Null },
                    "berserk": { "sides": g.berserk, "may": g.arena && g.status == "playing" && !g.berserk[usize::from(!g.first)] && g.moves.len() < usize::from(!g.first) + 1 } })
            })
            .collect();
        let clubs = json!([{ "id": "club-1", "name": "Skakklubben", "code": "", "members": 12 }]);
        json!({
            "me": self.me, "id": "id-bragdtester", "games": games, "asked": self.asked, "asking": self.asking, "blocked": self.blocked,
            "friends": self.friends.iter().map(|(n, c)| json!({ "name": n, "club": c })).collect::<Vec<_>>(),
            "clubs": clubs, "club_friends": self.club_friends, "moderator": true, "seeks": self.seeks, "ratings": self.ratings,
        })
    }
}

/// The fake on a free port.
pub fn bragd() -> (Fake, Arc<Mutex<World>>) {
    bragd_on(0)
}

pub fn bragd_on(port: u16) -> (Fake, Arc<Mutex<World>>) {
    let world: Arc<Mutex<World>> = Arc::default();
    let w = world.clone();
    let fake = Fake::start_with_socket(port, move |r, fake| reply(r, fake, &w), realtime);
    (fake, world)
}

fn ok(v: Value) -> Reply {
    Reply::Json(200, v.to_string())
}

fn err(status: u16, code: &str) -> Reply {
    Reply::Json(status, json!({ "error": code }).to_string())
}

fn tokens() -> Reply {
    ok(json!({ "access_token": TOKEN, "refresh_token": REFRESH, "expires_in": 3600, "token_type": "bearer" }))
}

/// The players a Call may be between: BragdTester and the Friends, by their ids in `/v1/state`.
const CALLERS: [&str; 3] = ["id-bragdtester", "id-anna", "id-bo"];

/// Supabase Realtime, as far as Bragd uses it: a join of a private topic `call:<a>:<b>` is
/// answered ok for two of the callers in order with the fake's token, and of `player:<id>` for a
/// caller, and refused otherwise; a broadcast goes to every socket, as from the other side.
fn realtime(text: &str, fake: &Fake) {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let topic = v["topic"].as_str().unwrap_or_default();
    match v["event"].as_str() {
        Some("phx_join") => {
            let pair = topic.strip_prefix("realtime:call:").and_then(|p| p.split_once(':'));
            let player = topic.strip_prefix("realtime:player:");
            let ok = v["payload"]["access_token"] == TOKEN
                && v["payload"]["config"]["private"] == true
                && (pair.is_some_and(|(a, b)| a < b && CALLERS.contains(&a) && CALLERS.contains(&b)) || player.is_some_and(|p| CALLERS.contains(&p)));
            let status = if ok { "ok" } else { "error" };
            fake.tell(&json!({ "topic": topic, "event": "phx_reply", "ref": v["ref"], "payload": { "status": status, "response": {} } }).to_string());
        }
        Some("broadcast") => fake.tell(&json!({ "topic": topic, "event": "broadcast", "ref": null, "payload": v["payload"] }).to_string()),
        Some("heartbeat") => fake.tell(&json!({ "topic": "phoenix", "event": "phx_reply", "ref": v["ref"], "payload": { "status": "ok", "response": {} } }).to_string()),
        _ => {}
    }
}

fn reply(r: &Request, fake: &Fake, world: &Mutex<World>) -> Reply {
    let body: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    let path = r.path.as_str();
    match (r.method.as_str(), path) {
        (_, "/realtime/v1/websocket") if r.ws_key.is_some() => return Reply::Socket,
        ("GET", "/v1/config") => return ok(json!({ "supabase_url": fake.url, "supabase_key": "fake-publishable", "oauth": ["github"] })),
        ("POST", "/auth/v1/token") => {
            return match r.query.as_str() {
                "grant_type=password" if body["password"] == PASSWORD => tokens(),
                "grant_type=password" => Reply::Json(400, json!({ "error_code": "invalid_credentials", "msg": "Invalid login credentials" }).to_string()),
                "grant_type=refresh_token" if body["refresh_token"] == REFRESH => tokens(),
                "grant_type=pkce" if body["auth_code"] == "fake-code" && body["code_verifier"].is_string() => tokens(),
                _ => Reply::Json(400, json!({ "error_code": "bad_jwt" }).to_string()),
            };
        }
        ("POST", "/auth/v1/signup") => return ok(json!({ "id": "new-user", "email": body["email"] })),
        ("POST", "/auth/v1/logout") => return Reply::Json(204, String::new()),
        _ => {}
    }
    if r.auth.as_deref() != Some(&format!("Bearer {TOKEN}")) {
        return err(401, "signed_out");
    }
    let mut w = world.lock().unwrap_or_else(|e| e.into_inner());
    let agree = w.agree;
    let name = || body["name"].as_str().unwrap_or_default().to_string();
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match (r.method.as_str(), parts.as_slice()) {
        ("GET", ["v1", "state"]) => return ok(w.state()),
        ("GET", ["v1", "tournaments"]) => {
            let list: Vec<Value> = w
                .tournaments
                .iter()
                .map(|t| json!({ "id": t["id"], "name": t["tournament"]["name"], "status": t["status"], "club": if t["rules"]["open"] == true { Value::Null } else { json!("Skakklubben") }, "variant": t["rules"]["variant"], "joined": !t["seat"].is_null(), "director": t["director"], "arena": !t["arena"].is_null(), "open": t["rules"]["open"] == true }))
                .collect();
            return ok(json!({ "tournaments": list }));
        }
        ("GET", ["v1", "tournaments", "invite", code]) => {
            return match w.tournaments.iter().find(|t| t["invite"] == *code || *code == "fake-invite") {
                Some(t) => ok(json!({ "id": t["id"], "name": t["tournament"]["name"], "rules": t["rules"] })),
                None => err(404, "no_tournament"),
            };
        }
        ("POST", ["v1", "tournaments"]) => return ok(json!({ "id": "t-new", "invite": "fake-invite" })),
        ("GET", ["v1", "tournaments", id]) => return w.tournaments.iter().find(|t| t["id"] == *id).map_or_else(|| err(404, "no_tournament"), |t| ok(t.clone())),
        ("POST", ["v1", "tournaments", id, what]) => {
            let me = w.me.clone().unwrap_or_default();
            let Some(t) = w.tournaments.iter_mut().find(|t| t["id"] == *id) else { return err(404, "no_tournament") };
            match *what {
                "join" if body["accept"] != true => return err(400, "rules"),
                "join" => {
                    let players = t["tournament"]["players"].as_array_mut().unwrap();
                    players.push(json!({ "name": me, "rating": 0, "member": null, "status": "here", "joined": 0 }));
                    t["seat"] = json!(players.len() - 1);
                }
                "ready" => t["ready"] = json!(true),
                "say" => {
                    let line = json!({ "name": me, "mine": true, "text": body["text"] });
                    if let Some(c) = t["chat"].as_array_mut() {
                        c.push(line);
                    }
                }
                "start" | "resume" => t["status"] = json!("running"),
                "pause" => t["status"] = json!("paused"),
                "remove" if t["moderator"] != true => return err(403, "not_moderator"),
                "remove" => {
                    let p = body["seat"].as_u64().unwrap_or(0) as usize;
                    t["tournament"]["players"][p]["status"] = json!("withdrawn");
                }
                "watch" => t["watch"] = if body["on"] == true { json!("fake-watch-code") } else { Value::Null },
                _ => {}
            }
            return ok(t.clone());
        }
        ("GET", ["v1", "turn"]) => return ok(json!({ "ice_servers": [], "ttl": 43200 })),
        ("PUT", ["v1", "me"]) => {
            if let Some(n) = body["name"].as_str() {
                w.me = Some(n.to_string());
            }
            if let Some(c) = body["club_friends"].as_bool() {
                w.club_friends = c;
            }
        }
        ("DELETE", ["v1", "me"]) => {
            w.deleted = Some(body["keep_games"].as_bool().unwrap_or(false));
            w.me = None;
        }
        ("POST", ["v1", "friends"]) => {
            let n = name();
            if let Some(i) = w.asked.iter().position(|a| *a == n) {
                w.asked.remove(i);
                w.friends.push((n, false));
            } else {
                w.asking.push(n);
            }
        }
        ("POST", ["v1", "friends", "remove"]) => {
            let n = name();
            w.friends.retain(|(f, _)| *f != n);
            w.asked.retain(|f| *f != n);
            w.asking.retain(|f| *f != n);
        }
        ("POST", ["v1", "invites"]) => return ok(json!({ "code": "fake-invite-code" })),
        ("POST", ["v1", "invites", "redeem"]) => return ok(json!({ "name": "Dorte" })),
        ("POST", ["v1", "blocks"]) => {
            let n = name();
            w.friends.retain(|(f, _)| *f != n);
            w.asked.retain(|f| *f != n);
            w.blocked.push(n);
        }
        ("POST", ["v1", "blocks", "remove"]) => {
            let n = name();
            w.blocked.retain(|f| *f != n);
        }
        ("POST", ["v1", "reports"]) => {
            let entry = (name(), body["reason"].as_str().unwrap_or_default().to_string());
            w.reports.push(entry);
        }
        ("POST", ["v1", "clubs"]) => return ok(json!({ "id": "club-2", "code": "fake-club-code" })),
        ("POST", ["v1", "clubs", "join"]) => return ok(json!({ "name": "Skakklubben" })),
        ("POST", ["v1", "clubs", "leave"]) => {}
        ("POST", ["v1", "games"]) => {
            let id = format!("g{}", w.next);
            w.next += 1;
            let first = body["side"] != "second";
            let clock = clock_of(&body);
            let rated = body["rated"] == true;
            w.games.push(Game {
                id: id.clone(),
                opponent: name_of(&body, "opponent"),
                first,
                challenger: true,
                variant: name_of(&body, "variant"),
                status: "offered".into(),
                result: String::new(),
                reason: String::new(),
                moves: vec![],
                initial: None,
                rated,
                clock,
                draw_offered: false,
                friend: false,
                chat_mine: false,
                chat_theirs: false,
                keep_mine: false,
                lines: vec![],
                arena: false,
                berserk: [false; 2],
            });
            return ok(json!({ "id": id }));
        }
        ("POST", ["v1", "seeks"]) => {
            let me = w.me.clone().unwrap_or_default();
            w.seeks.retain(|k| k["mine"] != true);
            let minutes = body["minutes"].clone();
            let seek = json!({ "id": "s-me", "name": me, "variant": body["variant"], "minutes": minutes, "increment": body["increment"].as_u64().unwrap_or(0), "rated": body["rated"] == true, "mine": true });
            w.seeks.push(seek);
            return ok(json!({ "id": "s-me" }));
        }
        ("DELETE", ["v1", "seeks"]) => w.seeks.retain(|k| k["mine"] != true),
        ("POST", ["v1", "seeks", sid, "accept"]) => {
            let Some(k) = w.seeks.iter().position(|k| k["id"] == *sid) else { return err(404, "no_seek") };
            let k = w.seeks.remove(k);
            let id = format!("g{}", w.next);
            w.next += 1;
            let mut clock = clock_of(&k);
            if !clock.is_null() {
                clock["running"] = json!(0);
            }
            w.games.push(Game {
                id: id.clone(),
                opponent: name_of(&k, "name"),
                first: true,
                challenger: false,
                variant: name_of(&k, "variant"),
                status: "playing".into(),
                result: String::new(),
                reason: String::new(),
                moves: vec![],
                initial: None,
                rated: k["rated"] == true,
                clock,
                draw_offered: false,
                friend: false,
                chat_mine: false,
                chat_theirs: false,
                keep_mine: false,
                lines: vec![],
                arena: false,
                berserk: [false; 2],
            });
            return ok(json!({ "id": id }));
        }
        ("POST", ["v1", "games", id, what]) => {
            let Some(g) = w.games.iter_mut().find(|g| g.id == *id) else { return err(404, "no_game") };
            match *what {
                "flag" => {}
                "accept" => {
                    g.status = "playing".into();
                    if !g.clock.is_null() {
                        g.clock["running"] = json!(if g.first { 0 } else { 1 });
                    }
                    answer(g);
                }
                "decline" => g.status = "declined".into(),
                "cancel" => g.status = "cancelled".into(),
                "resign" => {
                    g.status = "over".into();
                    g.result = if g.first { "0-1" } else { "1-0" }.into();
                    g.reason = "resign".into();
                }
                "draw" => g.draw_offered = false,
                "berserk" => {
                    let mine = usize::from(!g.first);
                    if !g.arena || g.berserk[mine] {
                        return err(409, "not_now");
                    }
                    g.berserk[mine] = true;
                    g.clock["left"][mine] = json!(g.clock["left"][mine].as_u64().unwrap_or(0) / 2);
                }
                "chat" if body["on"] == true => {
                    g.chat_mine = true;
                    if agree {
                        g.chat_theirs = true;
                        g.lines.push((false, "Good luck, have fun!".into()));
                    }
                }
                "chat" => (g.chat_mine, g.chat_theirs) = (false, false),
                "keep" => g.keep_mine = body["on"] == true,
                "say" if g.chat_mine && g.chat_theirs => g.lines.push((true, name_of(&body, "text"))),
                "say" => return err(409, "chat_closed"),
                // The referee's throw: the first the rules allow.
                "throw" => {
                    let Ok(st) = bragd_games::replay(&g.variant, g.initial.as_deref(), &g.moves) else { return err(500, "server") };
                    let Some(t) = st.throws.first() else { return err(409, "not_now") };
                    g.moves.push(t.clone());
                }
                "move" => {
                    let entry = body["entry"].as_str().unwrap_or_default();
                    match bragd_games::apply(&g.variant, g.initial.as_deref(), &g.moves, entry) {
                        Ok(_) => {
                            g.moves.push(entry.to_string());
                            answer(g);
                        }
                        Err(_) => return err(400, "illegal"),
                    }
                }
                _ => return err(404, "not_found"),
            }
        }
        _ => return err(404, "not_found"),
    }
    ok(json!({}))
}

/// Three Tournaments of Skakklubben: Julehygge, which BragdTester directs, in its second Round,
/// with one board waiting for an absent player; Nytårsturnering, open for joining; and
/// Julearena, an arena BragdTester directs, 24 minutes from its end with two Games on and Anna
/// on a streak.
pub fn tournaments() -> Vec<Value> {
    let names = [("Anna Holm", 1850, Some(1)), ("Bo Berg", 1790, Some(2)), ("Carl Dahl", 1720, Some(3)), ("Dorte Lund", 1700, None), ("Eva Nør", 1650, Some(5)), ("Finn Juhl", 1600, Some(6))];
    let players: Vec<Value> =
        names.iter().map(|(n, r, m)| json!({ "name": n, "rating": r, "member": m, "status": "here", "joined": 0, "title": "", "fide_id": "", "national_id": "", "federation": "", "team": 0 })).collect();
    let game = |w: u32, b: u32, r: Option<&str>| json!({ "white": w, "black": b, "result": r, "handicap": 0, "playoff": null });
    let rules = |minutes: u32, rated: bool| json!({ "variant": "chess", "system": { "kind": "dutch", "baku": false }, "rounds": 5, "minutes": minutes, "increment": 5, "rated": rated, "in_loop": true, "loop_minutes": 3, "absent_minutes": 5 });
    let clock = |a: u32, b: u32, running: u32| json!({ "left": [a, b], "running": running, "increment": 5000 });
    let jul = json!({
        "id": "t-jul", "status": "running", "director": true, "member": true, "seat": null, "ready": false, "playing": false,
        "rules": rules(15, true), "invite": "fake-invite", "watch": null, "pairing_due": null, "forfeit_due": 140, "blocked": "tournaments.error.results_missing",
        "tournament": {
            "format": 1, "name": "Julehygge", "date": "2026-12-22", "place": "", "arbiter": "BragdTester", "system": { "kind": "dutch", "baku": false },
            "rounds": 5, "white_first": true, "tiebreaks": ["BH-C1", "BH"], "players": players, "seeds": [], "log": [], "rated": false, "variant": "chess",
            "handicap": null, "match_to": null, "online": "",
            "played": [
                { "games": [game(0, 3, Some("white")), game(4, 1, Some("black")), game(2, 5, Some("draw"))], "bye": null, "half": [] },
                { "games": [game(1, 0, None), game(3, 2, None), game(5, 4, None)], "bye": null, "half": [] },
            ],
        },
        "boards": [
            { "board": 0, "game": "tg-1", "status": "playing", "result": "", "reason": "", "initial": null, "moves": ["e2e4", "e7e5", "g1f3", "b8c6", "f1b5"], "clock": clock(812000, 760000, 1) },
            { "board": 1, "game": "tg-2", "status": "playing", "result": "", "reason": "", "initial": null, "moves": ["d2d4", "g8f6", "c2c4"], "clock": clock(845000, 830000, 1) },
            { "board": 2, "game": "tg-3", "status": "waiting", "result": "", "reason": "", "initial": null, "moves": [], "clock": clock(900000, 900000, 0) },
        ],
        "chat": [{ "name": "Carl", "mine": false, "text": "Bo has the Spanish again." }, { "name": "BragdTester", "mine": true, "text": "Board 3 waits for Finn." }],
        "roster": names.iter().filter_map(|(n, r, m)| m.map(|m| json!({ "member": m, "name": n, "rating": r }))).collect::<Vec<_>>(),
        "links": [{ "member": 1, "name": "Anna" }, { "member": 2, "name": "Bo" }, { "member": 3, "name": "Carl" }, { "member": 5, "name": "Eva" }],
        "accounts": ["Anna", "Bo", "BragdTester", "Carl", "Eva", "Finn"],
    });
    let ny = json!({
        "id": "t-ny", "status": "open", "director": false, "member": true, "seat": null, "ready": false, "playing": false,
        "rules": rules(10, false), "pairing_due": null, "forfeit_due": null, "blocked": null, "boards": [], "chat": [],
        "tournament": {
            "format": 1, "name": "Nytårsturnering", "date": "2026-12-31", "place": "", "arbiter": "Anna", "system": { "kind": "dutch", "baku": false },
            "rounds": 5, "white_first": true, "tiebreaks": ["BH-C1", "BH"], "players": [], "played": [], "seeds": [], "log": [], "rated": false, "variant": "chess",
            "handicap": null, "match_to": null, "online": "",
        },
    });
    // One Game a Round, in the order paired.
    let played = json!([
        { "games": [game(0, 1, Some("white"))], "bye": null, "half": [] },
        { "games": [game(2, 3, Some("black"))], "bye": null, "half": [] },
        { "games": [game(4, 5, Some("draw"))], "bye": null, "half": [] },
        { "games": [game(3, 0, Some("black"))], "bye": null, "half": [] },
        { "games": [game(1, 2, None)], "bye": null, "half": [] },
        { "games": [game(0, 3, None)], "bye": null, "half": [] },
    ]);
    let arena = json!({
        "id": "t-arena", "status": "running", "director": true, "member": true, "seat": null, "ready": false, "playing": false,
        "rules": { "variant": "chess", "system": { "kind": "arena" }, "rounds": 0, "minutes": 3, "increment": 2, "rated": true, "in_loop": false, "loop_minutes": 5, "absent_minutes": 2, "arena_minutes": 60 },
        "arena": { "minutes": 60, "starts_in": 0, "ends_in": 1420 },
        "invite": "fake-arena", "watch": null, "pairing_due": null, "forfeit_due": null, "blocked": null,
        "tournament": {
            "format": 1, "name": "Julearena", "date": "2026-12-22", "place": "", "arbiter": "BragdTester", "system": { "kind": "arena" },
            "rounds": 0, "white_first": true, "tiebreaks": [], "players": players, "seeds": [], "log": [], "rated": false, "variant": "chess",
            "handicap": null, "match_to": null, "online": "", "played": played,
        },
        "boards": [
            { "round": 5, "board": 0, "game": "ta-5", "status": "playing", "result": "", "reason": "", "initial": null, "moves": ["e2e4", "c7c5", "g1f3"], "clock": clock(151000, 166000, 1) },
            { "round": 6, "board": 0, "game": "ta-6", "status": "playing", "result": "", "reason": "", "initial": null, "moves": ["d2d4", "d7d5"], "clock": clock(174000, 178000, 0) },
        ],
        "chat": [{ "name": "Eva", "mine": false, "text": "Anna is on fire tonight." }],
        "roster": names.iter().filter_map(|(n, r, m)| m.map(|m| json!({ "member": m, "name": n, "rating": r }))).collect::<Vec<_>>(),
        "links": [{ "member": 1, "name": "Anna" }, { "member": 2, "name": "Bo" }, { "member": 3, "name": "Carl" }, { "member": 5, "name": "Eva" }],
        "accounts": ["Anna", "Bo", "BragdTester", "Carl", "Eva", "Finn"],
    });
    // Weekend arena: open to anyone signed in from 1400 to 2000 with 10 rated Games, run by
    // BragdTester as a moderator, with a player reported.
    let mut open = arena.clone();
    open["id"] = json!("t-open");
    open["invite"] = json!("fake-open");
    open["tournament"]["name"] = json!("Weekend arena");
    open["member"] = json!(false);
    open["moderator"] = json!(true);
    open["rules"]["open"] = json!(true);
    open["rules"]["min_rating"] = json!(1400);
    open["rules"]["max_rating"] = json!(2000);
    open["rules"]["min_games"] = json!(10);
    open["reports"] = json!([{ "name": "Carl Dahl", "seat": 2, "reason": "Played every move in two seconds, all of them the engine's first choice." }]);
    for k in ["roster", "links", "accounts"] {
        open[k] = json!([]);
    }
    vec![jul, ny, arena, open]
}

/// The clock of a Game with `body`'s time control, before it starts; null without one.
fn clock_of(body: &Value) -> Value {
    match body["minutes"].as_u64() {
        Some(m) => json!({ "left": [m * 60_000, m * 60_000], "running": null, "increment": body["increment"].as_u64().unwrap_or(0) * 1000 }),
        None => Value::Null,
    }
}

fn name_of(body: &Value, field: &str) -> String {
    body[field].as_str().unwrap_or_default().to_string()
}

/// The opponent's move when it is theirs: the first legal one.
fn answer(g: &mut Game) {
    let Ok(st) = bragd_games::replay(&g.variant, g.initial.as_deref(), &g.moves) else { return };
    let mine = if g.first { 0 } else { 1 };
    if let (Some(seat), Some(mv)) = (st.to_move, st.moves.first())
        && seat.index != mine
    {
        g.moves.push(mv.wire.clone());
    }
}
