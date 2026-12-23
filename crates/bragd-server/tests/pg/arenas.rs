//! Club arenas: an online Tournament with no Rounds, for a fixed time. Time passes by moving
//! the arena's start back, as `tournaments.rs` moves a Round's.

use bragd_clubs::tournament::{System, Tournament};
use serde_json::{Value, json};

use crate::support::{Db, Pg, User};
use crate::tournaments::{Club, act, club, view};

pub const CASES: &[crate::Case] = &[
    ("an_arena_starts_at_its_time_and_pairs_whoever_is_free_and_there", an_arena_starts_at_its_time_and_pairs_whoever_is_free_and_there),
    ("a_free_player_is_paired_again_but_never_twice_in_a_row_with_the_same", a_free_player_is_paired_again_but_never_twice_in_a_row_with_the_same),
    ("blocked_players_are_never_paired_in_an_arena", blocked_players_are_never_paired_in_an_arena),
    ("an_arena_ends_at_its_time_and_its_games_are_played_out", an_arena_ends_at_its_time_and_its_games_are_played_out),
    ("an_arena_has_a_start_a_length_and_no_rounds", an_arena_has_a_start_a_length_and_no_rounds),
    ("berserk_halves_a_clock_before_the_first_move_and_drops_its_increment", berserk_halves_a_clock_before_the_first_move_and_drops_its_increment),
    ("berserk_is_refused_outside_an_arena", berserk_is_refused_outside_an_arena),
];

/// Seconds since 1970 by the database's clock, `secs` from now.
fn epoch(db: &Db, secs: i64) -> i64 {
    db.owner().query_one("select extract(epoch from now())::bigint + $1", &[&secs]).unwrap().get(0)
}

/// An arena of chess in Anna's Club, 3 minutes a side, starting in ten minutes for an hour.
fn arena_body(db: &Db, c: &Club) -> Value {
    let t = Tournament::new("Julearena", System::Arena, 0, "2026-12-22").unwrap();
    json!({
        "club": c.club, "tournament": serde_json::to_value(&t).unwrap(), "minutes": 3,
        "starts_at": epoch(db, 600), "arena_minutes": 60,
        "roster": [{ "member": 2, "name": "Bo Berg", "rating": 1800 }, { "member": 3, "name": "Carl Dahl", "rating": 1700 },
                   { "member": 4, "name": "Dan Eng", "rating": 1600 }],
    })
}

/// Bo, Carl and Dan join as members and Eve as a guest; each says they are there.
fn arena(db: &Db, c: &Club) -> String {
    arena_with(db, c, json!({}))
}

/// [`arena`], with `extra` in the arena's settings.
fn arena_with(db: &Db, c: &Club, extra: Value) -> String {
    let mut body = arena_body(db, c);
    body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let (s, v) = db.call(&c.anna, "POST", "/v1/tournaments", body);
    assert_eq!(s, 200, "{v}");
    let id = v["id"].as_str().unwrap().to_string();
    for (m, name) in [(2, "Bo"), (3, "Carl"), (4, "Dan")] {
        assert_eq!(act(db, &c.anna, &id, "link", json!({ "member": m, "name": name })).0, 200);
    }
    for u in [&c.bo, &c.carl, &c.dan] {
        assert_eq!(act(db, u, &id, "join", json!({ "accept": true })).0, 200);
    }
    assert_eq!(act(db, &c.eve, &id, "join", json!({ "accept": true, "invite": v["invite"] })).0, 200);
    for u in [&c.bo, &c.carl, &c.dan, &c.eve] {
        here(db, u, &id);
    }
    id
}

fn here(db: &Db, u: &User, id: &str) {
    let (s, v) = act(db, u, id, "ready", json!({}));
    assert_eq!(s, 200, "{v}");
}

/// Moves the arena's start back by `secs`.
fn wait(db: &Db, id: &str, secs: i32) {
    db.owner().execute(&format!("update public.tournaments set starts_at = starts_at - make_interval(secs => {secs}) where id = '{id}'"), &[]).unwrap();
}

/// The arena's Games by player name, White first, with their results.
fn games(v: &Value) -> Vec<(String, String, Value)> {
    let players = v["tournament"]["players"].as_array().unwrap();
    let name = |i: &Value| players[i.as_u64().unwrap() as usize]["name"].as_str().unwrap().to_string();
    v["tournament"]["played"].as_array().unwrap().iter().map(|r| &r["games"][0]).map(|g| (name(&g["white"]), name(&g["black"]), g["result"].clone())).collect()
}

/// The Game `u` is playing, as their own `/v1/state` lists it.
fn my_game(db: &Db, u: &User) -> Value {
    let st = db.call(u, "GET", "/v1/state", json!({})).1;
    st["games"].as_array().unwrap().iter().find(|g| g["status"] == "playing").cloned().unwrap_or(Value::Null)
}

fn resign(db: &Db, u: &User) {
    let g = my_game(db, u);
    assert_eq!(db.call(u, "POST", &format!("/v1/games/{}/resign", g["id"].as_str().unwrap()), json!({})).0, 200, "{g}");
}

fn tick(db: &Db) {
    db.service.tick().unwrap();
}

fn an_arena_starts_at_its_time_and_pairs_whoever_is_free_and_there(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = arena(&db, &c);
    tick(&db);
    let v = view(&db, &c.anna, &id);
    assert_eq!((v["status"].as_str(), games(&v).len()), (Some("open"), 0), "{v}");
    assert_eq!((&v["arena"]["minutes"], v["arena"]["starts_in"].as_i64().is_some_and(|s| s > 590)), (&json!(60), true), "{v}");
    wait(&db, &id, 601);
    tick(&db);
    let v = view(&db, &c.anna, &id);
    assert_eq!(v["status"], "running");
    // By score, then rating: Bo against Carl, Dan against Eve (unrated). Both are there, so each
    // Game is on at once.
    assert_eq!(games(&v), [("Bo Berg".into(), "Carl Dahl".into(), Value::Null), ("Dan Eng".into(), "Eve".into(), Value::Null)]);
    assert!(v["boards"].as_array().unwrap().iter().all(|b| b["status"] == "playing"), "{v}");
    let g = my_game(&db, &c.bo);
    // Black's clock has not started yet.
    assert_eq!((&g["clock"]["left"][1], &g["tournament"]["round"]), (&json!(180000), &json!(1)), "{g}");
    // The players do not read the spectators' Chat while their Game is on; Anna does.
    assert_eq!(act(&db, &c.bo, &id, "say", json!({ "text": "hej" })).0, 409);
    assert_eq!(act(&db, &c.anna, &id, "say", json!({ "text": "Godt spil!" })).0, 200);
    assert_eq!(view(&db, &c.bo, &id)["chat"], Value::Null);
    assert_eq!(view(&db, &c.anna, &id)["chat"][0]["text"], "Godt spil!");
}

fn a_free_player_is_paired_again_but_never_twice_in_a_row_with_the_same(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = arena(&db, &c);
    wait(&db, &id, 601);
    tick(&db);
    resign(&db, &c.bo);
    // Carl won, but nobody is free until they say they are there again.
    tick(&db);
    assert_eq!(games(&view(&db, &c.anna, &id)).len(), 2);
    here(&db, &c.bo, &id);
    here(&db, &c.carl, &id);
    tick(&db);
    let v = view(&db, &c.anna, &id);
    assert_eq!(games(&v)[0].2, json!("black"));
    assert_eq!(games(&v).len(), 2, "Bo and Carl just played each other: {v}");
    // A player in the queue says so.
    assert_eq!((&view(&db, &c.carl, &id)["ready"], &view(&db, &c.carl, &id)["playing"]), (&json!(true), &json!(false)));
    resign(&db, &c.dan);
    // Pairing is continuous: Eve, free and there, meets Carl at once, both having won one; Bo waits.
    here(&db, &c.eve, &id);
    let g = games(&view(&db, &c.anna, &id));
    assert_eq!(g[2..].iter().map(|(w, b, _)| [w.as_str(), b.as_str()]).collect::<Vec<_>>(), [["Carl Dahl", "Eve"]]);
    here(&db, &c.dan, &id);
    let v = view(&db, &c.anna, &id);
    assert_eq!(games(&v)[3..].iter().map(|(w, b, _)| [w.as_str(), b.as_str()]).collect::<Vec<_>>(), [["Bo Berg", "Dan Eng"]], "{v}");
    let points: Vec<u32> = serde_json::from_value::<Tournament>(v["tournament"].clone()).unwrap().points();
    assert_eq!(points, [0, 4, 0, 4], "a win is 2 points, in halves");
}

fn blocked_players_are_never_paired_in_an_arena(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    assert_eq!(db.call(&c.bo, "POST", "/v1/blocks", json!({ "name": "Carl" })).0, 200);
    let id = arena(&db, &c);
    wait(&db, &id, 601);
    tick(&db);
    let v = view(&db, &c.anna, &id);
    assert_eq!(games(&v).iter().map(|(w, b, _)| [w.as_str(), b.as_str()]).collect::<Vec<_>>(), [["Bo Berg", "Dan Eng"], ["Carl Dahl", "Eve"]], "{v}");
}

fn an_arena_ends_at_its_time_and_its_games_are_played_out(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let id = arena(&db, &c);
    wait(&db, &id, 601);
    tick(&db);
    resign(&db, &c.bo);
    wait(&db, &id, 3600);
    here(&db, &c.bo, &id);
    here(&db, &c.carl, &id);
    tick(&db);
    let v = view(&db, &c.anna, &id);
    assert_eq!((v["status"].as_str(), games(&v).len(), &v["arena"]["ends_in"]), (Some("running"), 2, &json!(0)), "Dan and Eve play on: {v}");
    resign(&db, &c.eve);
    tick(&db);
    let v = view(&db, &c.anna, &id);
    assert_eq!(v["status"], "over");
    let t: Tournament = serde_json::from_value(v["tournament"].clone()).unwrap();
    assert!(t.over(), "its record is played and can be rated: {v}");
    assert_eq!(db.service.tick().unwrap(), 0, "an arena over is not moved on");
}

fn an_arena_has_a_start_a_length_and_no_rounds(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    let with = |extra: Value| {
        let mut b = arena_body(&db, &c);
        b.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        db.call(&c.anna, "POST", "/v1/tournaments", b).0
    };
    assert_eq!(with(json!({ "arena_minutes": 20 })), 400, "at least 30 minutes");
    assert_eq!(with(json!({ "arena_minutes": 181 })), 400, "at most 3 hours");
    assert_eq!(with(json!({ "starts_at": Value::Null })), 400);
    assert_eq!(with(json!({ "starts_at": epoch(&db, -3600) })), 400, "not in the past");
    assert_eq!(with(json!({ "in_loop": true })), 400, "nothing waits for the director");
    let id = arena(&db, &c);
    for what in ["pause", "approve", "pairing", "playoff"] {
        assert_eq!(act(&db, &c.anna, &id, what, json!({})), (409, json!({ "error": "not_now" })), "{what}");
    }
    assert_eq!(view(&db, &c.anna, &id)["blocked"], Value::Null);
    let list = db.call(&c.bo, "GET", "/v1/tournaments", json!({})).1;
    assert_eq!(list["tournaments"][0]["arena"], true);
    // The director may start it at once.
    assert_eq!(act(&db, &c.bo, &id, "start", json!({})).0, 403);
    let (s, v) = act(&db, &c.anna, &id, "start", json!({}));
    assert_eq!((s, v["status"].as_str(), games(&v).len()), (200, Some("running"), 2), "{v}");
    assert!(v["arena"]["ends_in"].as_i64().is_some_and(|s| s > 3590), "{v}");
}

fn berserk(db: &Db, u: &User, game: &Value) -> (u16, Value) {
    db.call(u, "POST", &format!("/v1/games/{}/berserk", game["id"].as_str().unwrap()), json!({}))
}

fn mv(db: &Db, u: &User, game: &Value, ply: u64, entry: &str) {
    let (s, v) = db.call(u, "POST", &format!("/v1/games/{}/move", game["id"].as_str().unwrap()), json!({ "ply": ply, "entry": entry }));
    assert_eq!(s, 200, "{v}");
}

fn berserk_halves_a_clock_before_the_first_move_and_drops_its_increment(pg: &Pg) {
    let db = pg.fresh();
    let c = club(&db);
    // A large increment, so the real time between the requests cannot blur what is proved.
    let id = arena_with(&db, &c, json!({ "increment": 60 }));
    wait(&db, &id, 601);
    tick(&db);
    // Bo has White against Carl.
    let g = my_game(&db, &c.bo);
    assert_eq!((&g["berserk"]["may"], &g["berserk"]["sides"]), (&json!(true), &json!([false, false])), "{g}");
    assert_eq!(berserk(&db, &c.bo, &g).0, 200);
    let g = my_game(&db, &c.bo);
    let left = g["clock"]["left"][0].as_i64().unwrap();
    assert!((80000..=90000).contains(&left), "half of 3 minutes, running: {g}");
    assert_eq!(g["clock"]["left"][1], 180000, "Carl's clock is his own: {g}");
    assert_eq!((&g["berserk"]["may"], &g["berserk"]["sides"]), (&json!(false), &json!([true, false])), "{g}");
    assert_eq!(berserk(&db, &c.bo, &g), (409, json!({ "error": "not_now" })), "once only");
    // Bo moves: no increment for him. Carl moves: his 60 s come.
    mv(&db, &c.bo, &g, 0, "e2e4");
    assert!(my_game(&db, &c.bo)["clock"]["left"][0].as_i64().unwrap() <= 90000, "no increment once berserk");
    assert_eq!(my_game(&db, &c.carl)["berserk"]["may"], true, "Carl has not moved yet");
    mv(&db, &c.carl, &g, 1, "e7e5");
    let g = my_game(&db, &c.carl);
    assert!(g["clock"]["left"][1].as_i64().unwrap() > 180000, "Carl's increment: {g}");
    assert_eq!(g["berserk"]["may"], false, "Carl has moved");
    assert_eq!(berserk(&db, &c.carl, &g), (409, json!({ "error": "not_now" })));
    // Bo wins berserk: 3 points, where Eve's plain win over Dan is 2.
    resign(&db, &c.carl);
    resign(&db, &c.dan);
    tick(&db);
    let v = view(&db, &c.anna, &id);
    let t: Tournament = serde_json::from_value(v["tournament"].clone()).unwrap();
    assert_eq!(t.played[0].games[0].berserk, [true, false], "{v}");
    assert_eq!(t.points(), [6, 0, 0, 4], "in halves");
}

fn berserk_is_refused_outside_an_arena(pg: &Pg) {
    let db = pg.fresh();
    let (anna, bo) = (db.user("Anna"), db.user("Bo"));
    let (s, v) = db.call(&anna, "POST", "/v1/games", json!({ "opponent": "Bo", "variant": "chess", "side": "first", "minutes": 3 }));
    assert_eq!(s, 200, "{v}");
    assert_eq!(db.call(&bo, "POST", &format!("/v1/games/{}/accept", v["id"].as_str().unwrap()), json!({})).0, 200);
    let g = my_game(&db, &anna);
    assert_eq!(g["berserk"]["may"], false, "{g}");
    assert_eq!(berserk(&db, &anna, &g), (409, json!({ "error": "not_now" })));
    assert!(my_game(&db, &anna)["clock"]["left"][0].as_i64().unwrap() > 90000, "the clock is whole");
}
