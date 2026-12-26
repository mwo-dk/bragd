//! Online Tournaments: a Club's Tournament run by the game service. Time passes by moving the
//! Tournament's and its Games' times back, as `play.rs` does for clocks.

use bragd_clubs::tournament::{System, Tournament};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};

use crate::support::{Db, LOCAL, Pg, User};

pub const CASES: &[crate::Case] = &[
    ("members_join_once_linked_and_guests_by_invite_after_the_rules", members_join_once_linked_and_guests_by_invite_after_the_rules),
    ("a_round_is_paired_and_its_games_start_once_both_are_there", a_round_is_paired_and_its_games_start_once_both_are_there),
    ("an_absent_player_forfeits_after_the_wait_and_sits_out_until_back", an_absent_player_forfeits_after_the_wait_and_sits_out_until_back),
    ("a_player_who_left_loses_on_time", a_player_who_left_loses_on_time),
    ("a_withdrawal_keeps_the_games_played_and_leaves_later_rounds", a_withdrawal_keeps_the_games_played_and_leaves_later_rounds),
    ("in_the_loop_the_server_waits_for_the_director_then_goes_ahead", in_the_loop_the_server_waits_for_the_director_then_goes_ahead),
    ("the_director_changes_a_pairing_corrects_a_result_and_pauses", the_director_changes_a_pairing_corrects_a_result_and_pauses),
    ("spectators_watch_and_talk_where_players_cannot_hear", spectators_watch_and_talk_where_players_cannot_hear),
    ("the_public_watch_link_is_the_directors_to_make", the_public_watch_link_is_the_directors_to_make),
    ("the_service_moves_tournaments_on_while_nobody_looks", the_service_moves_tournaments_on_while_nobody_looks),
    ("one_broken_tournament_holds_up_no_other", one_broken_tournament_holds_up_no_other),
    ("reading_a_tournament_writes_nothing", reading_a_tournament_writes_nothing),
    ("the_watch_link_is_limited_for_each_address", the_watch_link_is_limited_for_each_address),
    ("go_handicap_games_start_with_the_stones_and_black_is_the_weaker", go_handicap_games_start_with_the_stones_and_black_is_the_weaker),
    ("a_backgammon_match_is_played_game_by_game_with_the_crawford_rule", a_backgammon_match_is_played_game_by_game_with_the_crawford_rule),
    ("a_tournament_needs_a_club_and_a_clock", a_tournament_needs_a_club_and_a_clock),
];

/// A Club with Anna directing, members Bo, Carl and Dan linked to Club members 2, 3 and 4, Eve
/// with no Club, and Finn in the Club but not linked.
pub struct Club {
    pub anna: User,
    pub bo: User,
    pub carl: User,
    pub dan: User,
    pub eve: User,
    pub finn: User,
    pub club: String,
}

pub fn club(db: &Db) -> Club {
    let anna = db.user("Anna");
    let (bo, carl, dan, eve, finn) = (db.user("Bo"), db.user("Carl"), db.user("Dan"), db.user("Eve"), db.user("Finn"));
    let c = db.call(&anna, "POST", "/v1/clubs", json!({ "name": "Skakklubben" })).1;
    for u in [&bo, &carl, &dan, &finn] {
        assert_eq!(db.call(u, "POST", "/v1/clubs/join", json!({ "code": c["code"] })).0, 200);
    }
    Club { anna, bo, carl, dan, eve, finn, club: c["id"].as_str().unwrap().to_string() }
}

/// A Swiss of `rounds` Rounds of chess, 5 minutes a side, as Anna's Club file has it.
pub fn create(db: &Db, c: &Club, rounds: u32, extra: Value) -> (String, String) {
    let t = Tournament::new("Juleturnering", System::Dutch { baku: false }, rounds, "2026-12-22").unwrap();
    let mut body = json!({
        "club": c.club, "tournament": serde_json::to_value(&t).unwrap(), "minutes": 5,
        "roster": [{ "member": 1, "name": "Anna Holm", "rating": 1900 }, { "member": 2, "name": "Bo Berg", "rating": 1800 },
                   { "member": 3, "name": "Carl Dahl", "rating": 1700 }, { "member": 4, "name": "Dan Eng", "rating": 1600 },
                   { "member": 5, "name": "Finn Juhl", "rating": 1500 }],
    });
    body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let (s, v) = db.call(&c.anna, "POST", "/v1/tournaments", body);
    assert_eq!(s, 200, "{v}");
    let id = v["id"].as_str().unwrap().to_string();
    for (m, name) in [(2, "Bo"), (3, "Carl"), (4, "Dan")] {
        let (s, v) = act(db, &c.anna, &id, "link", json!({ "member": m, "name": name }));
        assert_eq!(s, 200, "{v}");
    }
    (id, v["invite"].as_str().unwrap().to_string())
}

pub fn act(db: &Db, u: &User, id: &str, what: &str, body: Value) -> (u16, Value) {
    db.call(u, "POST", &format!("/v1/tournaments/{id}/{what}"), body)
}

/// The Tournament as `u` sees it after the service's next tick: reading it moves nothing on.
pub fn view(db: &Db, u: &User, id: &str) -> Value {
    view_at(db, u, id, None)
}

/// The Tournament as `u` sees it after a tick at `at`, or by the database's clock.
fn view_at(db: &Db, u: &User, id: &str, at: Option<SystemTime>) -> Value {
    db.service.tick_at(at).unwrap();
    let (s, v) = db.call(u, "GET", &format!("/v1/tournaments/{id}"), json!({}));
    assert_eq!(s, 200, "{v}");
    v
}

/// Bo, Carl and Dan join as members and Eve as a guest; the Tournament starts.
fn four(db: &Db, c: &Club, rounds: u32, extra: Value) -> String {
    let (id, invite) = create(db, c, rounds, extra);
    for u in [&c.bo, &c.carl, &c.dan] {
        let (s, v) = act(db, u, &id, "join", json!({ "accept": true }));
        assert_eq!(s, 200, "{v}");
    }
    assert_eq!(act(db, &c.eve, &id, "join", json!({ "accept": true, "invite": invite })).0, 200);
    let (s, v) = act(db, &c.anna, &id, "start", json!({}));
    assert_eq!(s, 200, "{v}");
    id
}

/// Moves the last Round's start, and the time the next one was proposed, back by `secs`.
fn wait(db: &Db, id: &str, secs: i32) {
    db.owner()
        .execute(
            &format!(
                "update public.tournaments set round_started = round_started - make_interval(secs => {secs}), \
                 proposed_at = proposed_at - make_interval(secs => {secs}) where id = '{id}'"
            ),
            &[],
        )
        .unwrap();
}

/// The moment `secs` after the time `sql` reads: an exact moment to tick at.
fn after(db: &Db, sql: &str, secs: u64) -> Option<SystemTime> {
    Some(db.owner().query_one(sql, &[]).unwrap().get::<_, SystemTime>(0) + Duration::from_secs(secs))
}

/// The player of each seat, by name.
fn seat_of(v: &Value, name: &str) -> usize {
    v["tournament"]["players"].as_array().unwrap().iter().position(|p| p["name"] == name).unwrap_or_else(|| panic!("{name} in {v}"))
}

/// The boards of the last Round: (white, black, result) by player name.
fn round(v: &Value) -> Vec<(String, String, Value)> {
    let players = v["tournament"]["players"].as_array().unwrap();
    let name = |i: &Value| players[i.as_u64().unwrap() as usize]["name"].as_str().unwrap().to_string();
    v["tournament"]["played"].as_array().unwrap().last().map_or(vec![], |r| {
        r["games"].as_array().unwrap().iter().map(|g| (name(&g["white"]), name(&g["black"]), g["result"].clone())).collect()
    })
}

fn rounds(v: &Value) -> usize {
    v["tournament"]["played"].as_array().unwrap().len()
}

fn users(c: &Club) -> [(&'static str, &User); 4] {
    [("Bo Berg", &c.bo), ("Carl Dahl", &c.carl), ("Dan Eng", &c.dan), ("Eve", &c.eve)]
}

/// Everyone says they are there.
fn all_ready(db: &Db, c: &Club, id: &str) {
    for (_, u) in users(c) {
        assert_eq!(act(db, u, id, "ready", json!({})).0, 200);
    }
}

/// The Game of `u` in the last Round, as their own `/v1/state` lists it.
fn my_game(db: &Db, u: &User) -> Value {
    let st = db.call(u, "GET", "/v1/state", json!({})).1;
    st["games"].as_array().unwrap().iter().find(|g| g["status"] == "playing").cloned().unwrap_or(Value::Null)
}

/// Each board's White resigns: Black wins every board of the Round still to play.
fn black_wins_all(db: &Db, c: &Club, id: &str) {
    let v = view(db, &c.anna, id);
    for (white, _, _) in round(&v).into_iter().filter(|(_, _, r)| r.is_null()) {
        let u = users(c).into_iter().find(|(n, _)| *n == white).unwrap().1;
        let g = my_game(db, u);
        assert_eq!(db.call(u, "POST", &format!("/v1/games/{}/resign", g["id"].as_str().unwrap()), json!({})).0, 200, "{g}");
    }
}

fn members_join_once_linked_and_guests_by_invite_after_the_rules(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let (id, invite) = create(&db, &c, 3, json!({ "increment": 2, "rated": true, "absent_minutes": 10 }));
    // The rules come first, and joining without accepting them is refused.
    let (s, v) = db.call(&c.eve, "GET", &format!("/v1/tournaments/invite/{invite}"), json!({}));
    assert_eq!(s, 200, "{v}");
    assert_eq!((v["id"].as_str(), &v["rules"]["minutes"], &v["rules"]["increment"]), (Some(id.as_str()), &json!(5), &json!(2)));
    assert_eq!((&v["rules"]["rated"], &v["rules"]["absent_minutes"]), (&json!(true), &json!(10)));
    assert_eq!(act(&db, &c.bo, &id, "join", json!({})), (400, json!({ "error": "rules" })));
    assert_eq!(act(&db, &c.bo, &id, "join", json!({ "accept": true })).0, 200);
    assert_eq!(act(&db, &c.bo, &id, "join", json!({ "accept": true })), (409, json!({ "error": "joined" })));
    // Finn is in the Club but not linked; Eve is not in the Club and has no invite.
    assert_eq!(act(&db, &c.finn, &id, "join", json!({ "accept": true })), (403, json!({ "error": "not_linked" })));
    assert_eq!(db.call(&c.eve, "GET", &format!("/v1/tournaments/{id}"), json!({})).0, 404);
    assert_eq!(act(&db, &c.eve, &id, "join", json!({ "accept": true, "invite": "wrong-code-123" })), (403, json!({ "error": "refused" })));
    assert_eq!(act(&db, &c.eve, &id, "join", json!({ "accept": true, "invite": invite })).0, 200);
    let v = view(&db, &c.anna, &id);
    let players = &v["tournament"]["players"];
    // A member plays under their Club name and rating; a guest under their account's name.
    assert_eq!((&players[0]["name"], &players[0]["member"], &players[0]["rating"]), (&json!("Bo Berg"), &json!(2), &json!(1800)));
    assert_eq!((&players[1]["name"], &players[1]["member"], &players[1]["status"]), (&json!("Eve"), &Value::Null, &json!("here")));
    // Only the director links, and links are the Club's: Finn, once linked, joins.
    assert_eq!(act(&db, &c.bo, &id, "link", json!({ "member": 5, "name": "Finn" })), (403, json!({ "error": "not_director" })));
    assert_eq!(act(&db, &c.anna, &id, "link", json!({ "member": 5, "name": "Eve" })), (404, json!({ "error": "no_user" })), "Eve is not in the Club");
    assert_eq!(act(&db, &c.anna, &id, "link", json!({ "member": 5, "name": "Finn" })).0, 200);
    assert_eq!(act(&db, &c.finn, &id, "join", json!({ "accept": true })).0, 200);
    assert_eq!(view(&db, &c.anna, &id)["links"].as_array().unwrap().len(), 4);
    let list = db.call(&c.eve, "GET", "/v1/tournaments", json!({})).1;
    assert_eq!((&list["tournaments"][0]["name"], &list["tournaments"][0]["joined"]), (&json!("Juleturnering"), &json!(true)));
    // The codes are the director's only.
    assert_eq!(view(&db, &c.bo, &id)["invite"], Value::Null);
    assert_eq!(view(&db, &c.anna, &id)["invite"], json!(invite));
}

fn a_round_is_paired_and_its_games_start_once_both_are_there(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 2, json!({ "rated": true }));
    let v = view(&db, &c.anna, &id);
    assert_eq!((rounds(&v), v["status"].as_str()), (1, Some("running")));
    assert_eq!(round(&v).len(), 2);
    assert!(v["boards"].as_array().unwrap().iter().all(|b| b["status"] == "waiting"), "{v}");
    // A Game waiting for its players is not on anyone's list of Games yet.
    assert_eq!(my_game(&db, &c.bo), Value::Null);
    all_ready(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert!(v["boards"].as_array().unwrap().iter().all(|b| b["status"] == "playing"), "{v}");
    let g = my_game(&db, &c.bo);
    // The Tournament's time control, Black's clock not yet started.
    assert_eq!((&g["rated"], &g["clock"]["left"][1], &g["tournament"]["round"]), (&json!(true), &json!(300000), &json!(1)), "{g}");
    // The two players of a Tournament's Game have no Chat.
    assert_eq!(db.call(&c.bo, "POST", &format!("/v1/games/{}/chat", g["id"].as_str().unwrap()), json!({ "on": true })), (409, json!({ "error": "no_chat" })));
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!(rounds(&v), 2, "Round 2 is paired once Round 1 has its results: {v}");
    let r1 = &v["tournament"]["played"][0]["games"];
    assert!(r1.as_array().unwrap().iter().all(|g| g["result"] == "black"), "{r1}");
    let rated: i64 = db.owner().query_one("select count(*) from public.ratings where games > 0", &[]).unwrap().get(0);
    assert_eq!(rated, 4, "rated on the server as any rated Game");
    all_ready(&db, &c, &id);
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!((rounds(&v), v["status"].as_str()), (2, Some("over")));
}

fn an_absent_player_forfeits_after_the_wait_and_sits_out_until_back(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 3, json!({}));
    let v = view(&db, &c.anna, &id);
    // Everyone but Dan is there.
    for (n, u) in users(&c) {
        if n != "Dan Eng" {
            act(&db, u, &id, "ready", json!({}));
        }
    }
    let dan = seat_of(&v, "Dan Eng");
    let started = format!("select round_started from public.tournaments where id = '{id}'");
    let v = view_at(&db, &c.anna, &id, after(&db, &started, 299));
    assert!(round(&v).iter().all(|(_, _, r)| r.is_null()), "the wait is not over: {v}");
    let v = view_at(&db, &c.anna, &id, after(&db, &started, 300));
    let (w, _, r) = round(&v).into_iter().find(|(w, b, _)| w == "Dan Eng" || b == "Dan Eng").unwrap();
    assert_eq!(r, if w == "Dan Eng" { json!("black_forfeit") } else { json!("white_forfeit") });
    assert_eq!(v["tournament"]["players"][dan]["status"], "away");
    // Round 2 leaves him out: three players, one bye.
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!(rounds(&v), 2);
    assert!(round(&v).iter().all(|(w, b, _)| w != "Dan Eng" && b != "Dan Eng"), "{v}");
    assert_ne!(v["tournament"]["played"][1]["bye"], Value::Null);
    // Back: he is paired in Round 3.
    assert_eq!(act(&db, &c.dan, &id, "ready", json!({})).0, 200);
    assert_eq!(view(&db, &c.dan, &id)["tournament"]["players"][dan]["status"], "here");
    all_ready(&db, &c, &id);
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!(rounds(&v), 3);
    assert!(round(&v).iter().any(|(w, b, _)| w == "Dan Eng" || b == "Dan Eng"), "{v}");
}

fn a_player_who_left_loses_on_time(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 1, json!({}));
    all_ready(&db, &c, &id);
    // White's clock runs on the server whether or not they are connected.
    let game = view(&db, &c.anna, &id)["boards"][0]["game"].as_str().unwrap().to_string();
    let started = format!("select turn_started from public.games where id = '{game}'");
    assert!(view_at(&db, &c.anna, &id, after(&db, &started, 299))["tournament"]["played"][0]["games"][0]["result"].is_null());
    let v = view_at(&db, &c.anna, &id, after(&db, &started, 300));
    assert_eq!(v["tournament"]["played"][0]["games"][0]["result"], "black");
    assert_eq!((v["boards"][0]["reason"].as_str(), v["boards"][0]["result"].as_str()), (Some("time"), Some("0-1")));
}

fn a_withdrawal_keeps_the_games_played_and_leaves_later_rounds(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 3, json!({}));
    all_ready(&db, &c, &id);
    black_wins_all(&db, &c, &id);
    all_ready(&db, &c, &id);
    // Carl withdraws in Round 2, his Game under way: it is resigned, Round 1's result stays.
    let v = view(&db, &c.anna, &id);
    let carl = seat_of(&v, "Carl Dahl");
    let before = v["tournament"]["played"][0].clone();
    assert_eq!(act(&db, &c.carl, &id, "withdraw", json!({})).0, 200);
    let v = view(&db, &c.anna, &id);
    assert_eq!(v["tournament"]["played"][0], before);
    let (w, _, r) = round(&v).into_iter().find(|(w, b, _)| w == "Carl Dahl" || b == "Carl Dahl").unwrap();
    assert_eq!(r, if w == "Carl Dahl" { json!("black") } else { json!("white") });
    assert_eq!(v["tournament"]["players"][carl]["status"], "withdrawn");
    assert_eq!(act(&db, &c.carl, &id, "ready", json!({})), (409, json!({ "error": "withdrawn" })));
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!(rounds(&v), 3);
    assert!(round(&v).iter().all(|(w, b, _)| w != "Carl Dahl" && b != "Carl Dahl"), "{v}");
}

fn in_the_loop_the_server_waits_for_the_director_then_goes_ahead(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 3, json!({ "in_loop": true, "loop_minutes": 2 }));
    // Starting is the director's say: Round 1 is paired at once.
    assert_eq!(rounds(&view(&db, &c.anna, &id)), 1);
    all_ready(&db, &c, &id);
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!((rounds(&v), v["pairing_due"].as_i64()), (1, Some(120)), "proposed, waiting for the director: {v}");
    let proposed = format!("select proposed_at from public.tournaments where id = '{id}'");
    assert_eq!(rounds(&view_at(&db, &c.bo, &id, after(&db, &proposed, 119))), 1);
    let v = view_at(&db, &c.bo, &id, after(&db, &proposed, 120));
    assert_eq!(rounds(&v), 2, "the server went ahead on its own");
    assert_eq!(v["pairing_due"], Value::Null);
    // A forfeit waits the absence time and then the director's time too, unless approved.
    for (n, u) in users(&c) {
        if n != "Dan Eng" {
            act(&db, u, &id, "ready", json!({}));
        }
    }
    wait(&db, &id, 301);
    let v = view(&db, &c.anna, &id);
    assert!(round(&v).iter().all(|(_, _, r)| r.is_null()), "{v}");
    assert_eq!(v["forfeit_due"].as_i64().map(|s| s <= 120), Some(true));
    assert_eq!(act(&db, &c.bo, &id, "approve", json!({})), (403, json!({ "error": "not_director" })));
    let (s, v) = act(&db, &c.anna, &id, "approve", json!({}));
    assert_eq!(s, 200, "{v}");
    assert!(round(&v).iter().any(|(_, _, r)| r.as_str().is_some_and(|r| r.ends_with("forfeit"))), "{v}");
    // Approving the next pairing pairs it at once.
    black_wins_all(&db, &c, &id);
    assert_eq!(rounds(&view(&db, &c.anna, &id)), 2);
    assert_eq!(rounds(&act(&db, &c.anna, &id, "approve", json!({})).1), 3);
}

fn the_director_changes_a_pairing_corrects_a_result_and_pauses(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 3, json!({}));
    let v = view(&db, &c.anna, &id);
    let s = |n: &str| seat_of(&v, n);
    let pairs = json!([[s("Bo Berg"), s("Carl Dahl")], [s("Dan Eng"), s("Eve")]]);
    assert_eq!(act(&db, &c.anna, &id, "pairing", json!({ "pairs": pairs, "bye": null })), (400, json!({ "error": "why" })));
    let (st, v2) = act(&db, &c.anna, &id, "pairing", json!({ "pairs": pairs, "bye": null, "why": "Bo and Carl asked" }));
    assert_eq!(st, 200, "{v2}");
    assert_eq!(round(&v2)[0].0, "Bo Berg");
    assert_eq!(round(&v2)[0].1, "Carl Dahl");
    assert_eq!(v2["tournament"]["log"].as_array().unwrap().last().unwrap()["what"], "pairing");
    let games: i64 = db.owner().query_one("select count(*) from public.games where tournament_id = $1::text::uuid", &[&id]).unwrap().get(0);
    assert_eq!(games, 2, "the old boards' Games are gone");
    all_ready(&db, &c, &id);
    assert_eq!(act(&db, &c.anna, &id, "pairing", json!({ "pairs": pairs, "bye": null, "why": "again" })), (409, json!({ "error": "begun" })));
    // The director decides a board under way: its Game ends with that result.
    let (st, v) = act(&db, &c.anna, &id, "result", json!({ "round": 0, "board": 0, "result": "draw", "why": "both agreed by phone" }));
    assert_eq!(st, 200, "{v}");
    assert_eq!(round(&v)[0].2, "draw");
    assert_eq!(v["boards"][0]["status"], "over");
    assert_eq!(my_game(&db, &c.bo), Value::Null);
    // Paused, nobody forfeits; the Games under way go on.
    assert_eq!(act(&db, &c.anna, &id, "pause", json!({})).1["status"], "paused");
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!(rounds(&v), 1, "no Round is paired while paused");
    assert_eq!(act(&db, &c.anna, &id, "resume", json!({})).0, 200);
    let v = view(&db, &c.anna, &id);
    assert_eq!(rounds(&v), 2);
    // A correction of a result entered needs a reason, and is logged.
    let (st, v) = act(&db, &c.anna, &id, "result", json!({ "round": 0, "board": 0, "result": "white", "why": "scoresheet" }));
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["tournament"]["log"].as_array().unwrap().last().unwrap()["what"], "result");
}

fn spectators_watch_and_talk_where_players_cannot_hear(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 1, json!({}));
    all_ready(&db, &c, &id);
    // Bo plays e4 on his board, if he is White there; Finn, a member, sees it live.
    let g = my_game(&db, &c.bo);
    if g["first"] == true {
        assert_eq!(db.call(&c.bo, "POST", &format!("/v1/games/{}/move", g["id"].as_str().unwrap()), json!({ "ply": 0, "entry": "e2e4" })).0, 200);
    }
    let v = view(&db, &c.finn, &id);
    let board = v["boards"].as_array().unwrap().iter().find(|b| b["game"] == g["id"]).unwrap();
    assert_eq!(board["moves"], if g["first"] == true { json!(["e2e4"]) } else { json!([]) });
    assert!(board["clock"]["left"][0].as_i64().is_some());
    // Finn and Anna talk; the players, their Games on, neither read nor write it.
    assert_eq!(act(&db, &c.finn, &id, "say", json!({ "text": "Bo plays fast" })).0, 200);
    assert_eq!(view(&db, &c.anna, &id)["chat"], json!([{ "name": "Finn", "mine": false, "text": "Bo plays fast" }]));
    assert_eq!(view(&db, &c.bo, &id)["chat"], Value::Null);
    assert_eq!(act(&db, &c.bo, &id, "say", json!({ "text": "thanks" })), (409, json!({ "error": "playing" })));
    // Not in the Club and not playing: nothing to see.
    let stranger = db.user("Gus");
    assert_eq!(db.call(&stranger, "GET", &format!("/v1/tournaments/{id}"), json!({})), (404, json!({ "error": "no_tournament" })));
    assert_eq!(act(&db, &stranger, &id, "say", json!({ "text": "hi" })).0, 404);
    // Once his Game is over, Bo reads the Chat.
    black_wins_all(&db, &c, &id);
    assert_eq!(view(&db, &c.bo, &id)["chat"][0]["text"], "Bo plays fast");
    // Supabase's own API reaches none of it.
    assert!(db.sql_as(&c.finn, "select * from public.tournament_chat").is_err());
    assert!(db.sql_as(&c.anna, "select * from public.tournaments").is_err());
}

fn the_public_watch_link_is_the_directors_to_make(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 1, json!({}));
    assert_eq!(view(&db, &c.anna, &id)["watch"], Value::Null, "never public by default");
    assert_eq!(act(&db, &c.bo, &id, "watch", json!({ "on": true })).0, 403);
    let code = act(&db, &c.anna, &id, "watch", json!({ "on": true })).1["watch"].as_str().unwrap().to_string();
    act(&db, &c.finn, &id, "say", json!({ "text": "members only" }));
    let (s, v) = db.service.handle(LOCAL, "GET", &format!("/v1/watch/{code}"), None, "");
    assert_eq!(s, 200, "{v}");
    assert_eq!((v["tournament"]["name"].as_str(), &v["chat"], &v["invite"]), (Some("Juleturnering"), &Value::Null, &Value::Null));
    assert_eq!(v["boards"].as_array().unwrap().len(), 2);
    act(&db, &c.anna, &id, "watch", json!({ "on": false }));
    assert_eq!(db.service.handle(LOCAL, "GET", &format!("/v1/watch/{code}"), None, "").0, 404);
}

fn the_service_moves_tournaments_on_while_nobody_looks(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 2, json!({}));
    wait(&db, &id, 301);
    assert_eq!(db.service.tick().unwrap(), 1);
    let state: Value = db.owner().query_one("select state from public.tournaments where id = $1::text::uuid", &[&id]).unwrap().get(0);
    let r1 = state["played"][0]["games"].as_array().unwrap();
    assert!(r1.iter().all(|g| g["result"] == "double_forfeit"), "nobody came: {state}");
    assert!(state["players"].as_array().unwrap().iter().all(|p| p["status"] == "away"));
    assert_eq!(state["played"].as_array().unwrap().len(), 1, "nobody is there to pair");
}

/// A Tournament of `variant` with `handicap` and `match_to` set as the Club file has them, run
/// with Bo, Carl, Dan and Eve.
fn one_broken_tournament_holds_up_no_other(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let broken = four(&db, &c, 2, json!({}));
    let id = four(&db, &c, 2, json!({}));
    // A state from a newer server, which this one refuses to read.
    db.owner().execute("update public.tournaments set state = '{\"format\": 999999}' where id = $1::text::uuid", &[&broken]).unwrap();
    wait(&db, &id, 301);
    assert_eq!(db.service.tick().unwrap(), 2, "the tick goes on past the broken one");
    let state: Value = db.owner().query_one("select state from public.tournaments where id = $1::text::uuid", &[&id]).unwrap().get(0);
    assert!(state["played"][0]["games"].as_array().unwrap().iter().all(|g| g["result"] == "double_forfeit"), "{state}");
}

/// The row's version: every UPDATE of it, even one that changes nothing, makes a new one.
fn version(db: &Db, id: &str) -> String {
    db.owner().query_one("select xmin::text from public.tournaments where id = $1::text::uuid", &[&id]).unwrap().get(0)
}

fn reading_a_tournament_writes_nothing(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 2, json!({}));
    all_ready(&db, &c, &id);
    let code = act(&db, &c.anna, &id, "watch", json!({ "on": true })).1["watch"].as_str().unwrap().to_string();
    let before = version(&db, &id);
    for _ in 0..5 {
        assert_eq!(db.call(&c.finn, "GET", &format!("/v1/tournaments/{id}"), json!({})).0, 200);
        assert_eq!(db.service.handle(LOCAL, "GET", &format!("/v1/watch/{code}"), None, "").0, 200);
    }
    assert_eq!(version(&db, &id), before, "ten reads, no write");
    // The tick has nothing to move on either: nobody's Game ended.
    db.service.tick().unwrap();
    assert_eq!(version(&db, &id), before, "a tick that changes nothing writes nothing");
}

fn the_watch_link_is_limited_for_each_address(pg: &Pg) {
    let mut db = pg.fresh();
    let c = club(&db);
    let id = four(&db, &c, 1, json!({}));
    let code = act(&db, &c.anna, &id, "watch", json!({ "on": true })).1["watch"].as_str().unwrap().to_string();
    db.service.watchers = bragd_server::api::Limits::new(3.0, 0.0);
    let get = |from: [u8; 4], code: &str| db.service.handle(from.into(), "GET", &format!("/v1/watch/{code}"), None, "").0;
    assert_eq!([get([203, 0, 113, 1], &code), get([203, 0, 113, 1], "nothing"), get([203, 0, 113, 1], &code)], [200, 404, 200]);
    assert_eq!(get([203, 0, 113, 1], &code), 429, "a wrong code counts too");
    assert_eq!(get([203, 0, 113, 2], &code), 200, "another address is not held up");
}

fn four_of(db: &Db, c: &Club, variant: &str, handicap: Option<bragd_clubs::tournament::Handicap>, match_to: Option<u32>) -> String {
    let mut t = Tournament::new("Juleturnering", System::Dutch { baku: false }, 1, "2026-12-22").unwrap();
    t.set_game(variant, handicap, match_to).unwrap();
    four(db, c, 1, json!({ "tournament": serde_json::to_value(&t).unwrap() }))
}

/// The state of `u`'s Game on, and whether `u` is to move in it.
fn on(db: &Db, u: &User) -> (Value, bragd_games::State, bool) {
    let g = my_game(db, u);
    let entries: Vec<String> = serde_json::from_value(g["moves"].clone()).unwrap();
    let state = bragd_games::replay(g["variant"].as_str().unwrap(), g["initial"].as_str(), &entries).unwrap();
    let mine = (state.to_move.unwrap().index == 0) == (g["first"] == true);
    (g, state, mine)
}

fn go_handicap_games_start_with_the_stones_and_black_is_the_weaker(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four_of(&db, &c, "go-19", Some(Default::default()), None);
    all_ready(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    let games = v["tournament"]["played"][0]["games"].as_array().unwrap().clone();
    let players = v["tournament"]["players"].as_array().unwrap().clone();
    let mut stones = 0;
    for (b, g) in games.iter().enumerate() {
        let (white, black) = (&players[g["white"].as_u64().unwrap() as usize], &players[g["black"].as_u64().unwrap() as usize]);
        let n = g["handicap"].as_u64().unwrap() as u32;
        if n > 0 {
            assert!(black["rating"].as_u64() <= white["rating"].as_u64(), "the weaker player takes Black: {g}");
        }
        stones += n;
        let board = &v["boards"][b];
        assert_eq!(board["initial"].as_str().map(str::to_string), bragd_games::go_handicap("go-19", n).unwrap(), "{board}");
        assert_eq!(board["white_seat"], 1, "go seats Black first");
        // The board's Black plays Black: the Game's first seat.
        let u = users(&c).into_iter().find(|(name, _)| *name == black["name"]).unwrap().1;
        let (game, state, _) = on(&db, u);
        assert_eq!(game["first"], true, "{game}");
        let to_move = if n >= 2 { "White" } else { "Black" };
        assert_eq!(state.to_move.unwrap().name, to_move, "{n} stones");
        assert_eq!(state.board.pieces.len(), if n >= 2 { n as usize } else { 0 });
    }
    assert!(stones > 0, "the roster's ratings give stones: {games:?}");
    // Each board's White resigns: the board is Black's, not the Game's first seat's opponent.
    black_wins_all(&db, &c, &id);
    let v = view(&db, &c.anna, &id);
    assert!(round(&v).iter().all(|(_, _, r)| r == "black"), "{v}");
}

fn a_backgammon_match_is_played_game_by_game_with_the_crawford_rule(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = four_of(&db, &c, "backgammon", None, Some(3));
    all_ready(&db, &c, &id);
    let (white, black) = {
        let r = round(&view(&db, &c.anna, &id));
        (r[0].0.clone(), r[0].1.clone())
    };
    let user = |name: &str| users(&c).into_iter().find(|(n, _)| *n == name).unwrap().1;
    // Whoever is to move resigns, a gammon (2 points) the first time, then a single game.
    let resign = |grade: &str| -> String {
        let (g, state, mine) = on(&db, user(&white));
        let (who, loser) = if mine { (user(&white), white.clone()) } else { (user(&black), black.clone()) };
        assert!(state.moves.iter().any(|m| m.wire == grade), "{grade} in {:?}", state.moves);
        let ply = state.history.len();
        let (s, v) = db.call(who, "POST", &format!("/v1/games/{}/move", g["id"].as_str().unwrap()), json!({ "ply": ply, "entry": grade }));
        assert_eq!(s, 200, "{v}");
        loser
    };
    let first_loser = resign("resign_gammon");
    let v = view(&db, &c.anna, &id);
    assert!(round(&v)[0].2.is_null(), "2 points of 3: the match goes on: {v}");
    let leader = if first_loser == white { 1 } else { 0 };
    let mut score = [0, 0];
    score[leader] = 2;
    assert_eq!(v["boards"][0]["score"], json!(score), "{v}");
    assert_eq!(v["boards"][0]["status"], "playing", "the next game starts at once");
    // A point short: the Crawford game, with no cube.
    let initial = v["boards"][0]["initial"].as_str().unwrap();
    assert!(initial.ends_with("crawford"), "{initial}");
    let (_, state, _) = on(&db, user(&white));
    assert!(!state.moves.iter().any(|m| m.wire == "double"));
    let second_loser = resign("resign");
    let v = view(&db, &c.anna, &id);
    let r = &round(&v)[0];
    if second_loser == first_loser {
        assert_eq!(r.2, if first_loser == white { "black" } else { "white" }, "3 points: the match is won: {v}");
    } else {
        // 2-1 after the Crawford game: the next one has the cube again.
        assert!(r.2.is_null(), "{v}");
        assert!(!v["boards"][0]["initial"].as_str().unwrap_or("").ends_with("crawford"), "{v}");
        let games: i64 = db.owner().query_one("select count(*) from public.games where board = 0 and tournament_id::text = $1", &[&id]).unwrap().get(0);
        assert_eq!(games, 3);
    }
}

fn a_tournament_needs_a_club_and_a_clock(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    // Not a member of the server's Club: no Tournament for it.
    let t = Tournament::new("T", System::Dutch { baku: false }, 3, "").unwrap();
    let body = json!({ "club": c.club, "tournament": serde_json::to_value(&t).unwrap(), "minutes": 30 });
    assert_eq!(db.call(&c.eve, "POST", "/v1/tournaments", body.clone()), (404, json!({ "error": "no_club" })));
    let mut no_clock = body;
    no_clock.as_object_mut().unwrap().remove("minutes");
    assert_eq!(db.call(&c.anna, "POST", "/v1/tournaments", no_clock), (400, json!({ "error": "bad_request" })));
}
