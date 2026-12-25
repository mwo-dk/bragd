//! Open arenas: an arena of no Club, made by a moderator the operator named in
//! `public.moderators`, which anyone signed in joins within its rating limits.

use bragd_clubs::tournament::{System, Tournament};
use serde_json::{Value, json};

use crate::support::{Db, Pg, User};
use crate::tournaments::{act, view};

pub const CASES: &[crate::Case] = &[
    ("only_a_moderator_the_operator_named_makes_an_open_arena", only_a_moderator_the_operator_named_makes_an_open_arena),
    ("anyone_signed_in_joins_an_open_arena_within_its_limits", anyone_signed_in_joins_an_open_arena_within_its_limits),
    ("a_moderator_removes_a_player_and_voids_their_results", a_moderator_removes_a_player_and_voids_their_results),
    ("a_report_from_an_arena_goes_with_the_chat_reports_to_the_moderators", a_report_from_an_arena_goes_with_the_chat_reports_to_the_moderators),
];

/// Mia, a moderator, and five players of no Club.
struct World {
    mia: User,
    bo: User,
    carl: User,
    dan: User,
    eve: User,
    finn: User,
}

fn world(db: &Db) -> World {
    let mia = db.user("Mia");
    db.owner().execute("insert into public.moderators (player) values ($1)", &[&mia.id]).unwrap();
    World { mia, bo: db.user("Bo"), carl: db.user("Carl"), dan: db.user("Dan"), eve: db.user("Eve"), finn: db.user("Finn") }
}

/// `u`'s server rating in chess, and how many rated Games they played.
fn rated(db: &Db, u: &User, rating: f64, games: i32) {
    db.owner().execute("insert into public.ratings (player, family, rating, games) values ($1, 'chess', $2, $3)", &[&u.id, &rating, &games]).unwrap();
}

fn body(db: &Db, extra: Value) -> Value {
    let t = Tournament::new("Open arena", System::Arena, 0, "2026-12-25").unwrap();
    let starts: i64 = db.owner().query_one("select extract(epoch from now())::bigint + 600", &[]).unwrap().get(0);
    let mut b = json!({ "open": true, "tournament": serde_json::to_value(&t).unwrap(), "minutes": 3, "starts_at": starts, "arena_minutes": 60 });
    b.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    b
}

fn open(db: &Db, w: &World, extra: Value) -> String {
    let (s, v) = db.call(&w.mia, "POST", "/v1/tournaments", body(db, extra));
    assert_eq!(s, 200, "{v}");
    v["id"].as_str().unwrap().to_string()
}

fn join(db: &Db, u: &User, id: &str) -> (u16, Value) {
    act(db, u, id, "join", json!({ "accept": true }))
}

fn only_a_moderator_the_operator_named_makes_an_open_arena(pg: &Pg) {
    let db = pg.fresh();
    let w = world(&db);
    assert_eq!(db.call(&w.bo, "POST", "/v1/tournaments", body(&db, json!({}))), (403, json!({ "error": "not_moderator" })));
    // Nobody appoints themselves, nor reads who the moderators are.
    assert!(db.sql_as(&w.bo, &format!("insert into public.moderators (player) values ('{}')", w.bo.id)).is_err());
    assert!(db.sql_as(&w.bo, "select * from public.moderators").is_err());
    let state = |u: &User| db.call(u, "GET", "/v1/state", json!({})).1["moderator"].clone();
    assert_eq!((state(&w.mia), state(&w.bo)), (json!(true), json!(false)));
    // An open Tournament of Rounds is not there: only arenas are open.
    let swiss = Tournament::new("Open Swiss", System::Dutch { baku: false }, 5, "2026-12-25").unwrap();
    assert_eq!(db.call(&w.mia, "POST", "/v1/tournaments", body(&db, json!({ "tournament": swiss, "starts_at": Value::Null }))).0, 400);
    assert_eq!(db.call(&w.mia, "POST", "/v1/tournaments", body(&db, json!({ "min_rating": 1900, "max_rating": 1800 }))).0, 400);
    let id = open(&db, &w, json!({}));
    let v = view(&db, &w.mia, &id);
    assert_eq!((&v["director"], &v["moderator"]), (&json!(true), &json!(true)), "{v}");
    // A moderator who did not make it runs it as well.
    let zoe = db.user("Zoe");
    db.owner().execute("insert into public.moderators (player) values ($1)", &[&zoe.id]).unwrap();
    assert_eq!(act(&db, &zoe, &id, "start", json!({})).0, 200);
}

fn anyone_signed_in_joins_an_open_arena_within_its_limits(pg: &Pg) {
    let db = pg.fresh();
    let w = world(&db);
    rated(&db, &w.bo, 1612.4, 5);
    rated(&db, &w.carl, 2050.0, 30);
    rated(&db, &w.dan, 1500.0, 1);
    let id = open(&db, &w, json!({ "min_rating": 1400, "max_rating": 1900, "min_games": 2 }));
    // Listed for anyone signed in, with no Club.
    let list = db.call(&w.finn, "GET", "/v1/tournaments", json!({})).1;
    let row = &list["tournaments"][0];
    assert_eq!((&row["id"], &row["open"], &row["club"]), (&json!(id), &json!(true), &Value::Null), "{list}");
    // The limits are read before joining.
    let v = view(&db, &w.finn, &id);
    assert_eq!((&v["rules"]["min_rating"], &v["rules"]["max_rating"], &v["rules"]["min_games"], &v["rules"]["open"]), (&json!(1400), &json!(1900), &json!(2), &json!(true)), "{v}");
    assert_eq!(join(&db, &w.carl, &id), (403, json!({ "error": "rating_above" })));
    assert_eq!(join(&db, &w.dan, &id), (403, json!({ "error": "few_games" })));
    assert_eq!(join(&db, &w.eve, &id), (403, json!({ "error": "few_games" })), "no rated Game yet");
    let (s, v) = join(&db, &w.bo, &id);
    assert_eq!(s, 200, "{v}");
    let p = &v["tournament"]["players"][0];
    assert_eq!((&p["name"], &p["rating"]), (&json!("Bo"), &json!(1612)), "their server rating: {v}");
    rated(&db, &w.finn, 1300.0, 50);
    assert_eq!(join(&db, &w.finn, &id), (403, json!({ "error": "rating_below" })));
}

/// An open arena of Bo, Carl, Dan and Eve, rated 1800 to 1500, started: Bo plays Carl, Dan Eve.
fn four(db: &Db, w: &World) -> String {
    let id = open(db, w, json!({}));
    for (u, r) in [(&w.bo, 1800.0), (&w.carl, 1700.0), (&w.dan, 1600.0), (&w.eve, 1500.0)] {
        rated(db, u, r, 10);
        assert_eq!(join(db, u, &id).0, 200);
        assert_eq!(act(db, u, &id, "ready", json!({})).0, 200);
    }
    assert_eq!(act(db, &w.mia, &id, "start", json!({})).0, 200);
    id
}

fn players(v: &Value) -> Vec<String> {
    v["tournament"]["players"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect()
}

fn a_moderator_removes_a_player_and_voids_their_results(pg: &Pg) {
    let db = pg.fresh();
    let w = world(&db);
    let id = four(&db, &w);
    let v = view(&db, &w.mia, &id);
    assert_eq!(players(&v), ["Bo", "Carl", "Dan", "Eve"]);
    let state = db.call(&w.bo, "GET", "/v1/state", json!({})).1;
    let game = state["games"].as_array().unwrap().iter().find(|g| g["status"] == "playing").unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(db.call(&w.bo, "POST", &format!("/v1/games/{game}/resign"), json!({})).0, 200);
    db.service.tick().unwrap();
    let t: Tournament = serde_json::from_value(view(&db, &w.mia, &id)["tournament"].clone()).unwrap();
    assert_eq!(t.points(), [0, 4, 0, 0], "Carl beat Bo");
    // Only a moderator removes, and says why.
    assert_eq!(act(&db, &w.bo, &id, "remove", json!({ "seat": 1, "why": "engine" })), (403, json!({ "error": "not_moderator" })));
    assert_eq!(act(&db, &w.mia, &id, "remove", json!({ "seat": 1 })), (400, json!({ "error": "why" })));
    let (s, v) = act(&db, &w.mia, &id, "remove", json!({ "seat": 1, "why": "Engine use, reported twice" }));
    assert_eq!(s, 200, "{v}");
    let t: Tournament = serde_json::from_value(v["tournament"].clone()).unwrap();
    assert_eq!(t.points(), [4, 0, 0, 0], "Carl's win is void: Bo wins it by forfeit");
    assert_eq!(v["tournament"]["players"][1]["status"], "withdrawn", "{v}");
    // Removed during a Game: it ends, and the other player wins it by forfeit.
    let (s, v) = act(&db, &w.mia, &id, "remove", json!({ "seat": 3, "why": "Abuse in the Chat" }));
    assert_eq!(s, 200, "{v}");
    let t: Tournament = serde_json::from_value(v["tournament"].clone()).unwrap();
    assert_eq!(t.points(), [4, 0, 4, 0], "{v}");
    let eve = db.call(&w.eve, "GET", "/v1/state", json!({})).1;
    assert!(eve["games"].as_array().unwrap().iter().all(|g| g["status"] != "playing"), "{eve}");
    // A removed player does not come back.
    assert_eq!(join(&db, &w.carl, &id), (409, json!({ "error": "joined" })));
    assert_eq!(act(&db, &w.carl, &id, "ready", json!({})), (409, json!({ "error": "withdrawn" })));
}

fn a_report_from_an_arena_goes_with_the_chat_reports_to_the_moderators(pg: &Pg) {
    let db = pg.fresh();
    let w = world(&db);
    let id = four(&db, &w);
    assert_eq!(db.call(&w.bo, "POST", "/v1/reports", json!({ "name": "Carl", "reason": "Moves like an engine", "tournament": id })).0, 200);
    // A Chat report has no arena, and is not shown on one.
    assert_eq!(db.call(&w.dan, "POST", "/v1/reports", json!({ "name": "Eve", "reason": "Rude in the Chat" })).0, 200);
    let n: i64 = db.owner().query_one("select count(*) from public.reports where tournament_id is not null", &[]).unwrap().get(0);
    assert_eq!(n, 1);
    let v = view(&db, &w.mia, &id);
    assert_eq!(v["reports"], json!([{ "name": "Carl", "seat": 1, "reason": "Moves like an engine" }]), "{v}");
    assert_eq!(view(&db, &w.bo, &id)["reports"], Value::Null, "the players do not read them");
}
