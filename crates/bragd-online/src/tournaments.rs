//! Online Tournaments on the Bragd server: the director hands a Club's Tournament over, members
//! and invited guests join after reading its rules, and everyone in the Club watches. The server
//! runs it (`crates/bragd-server/src/tournaments.rs`); this asks and passes its answers on.

use serde_json::{Value, json};

use crate::bragd_server::BragdServer;

/// What a player or the director may ask of a Tournament.
const ACTIONS: [&str; 16] = ["join", "ready", "withdraw", "say", "start", "pause", "resume", "approve", "pairing", "result", "playoff", "status", "link", "unlink", "watch", "remove"];

/// A Tournament id as the server writes it: nothing else goes into a path.
fn id_ok(id: &str) -> Result<(), String> {
    if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { Ok(()) } else { Err(crate::bragd_server::error_text("no_tournament")) }
}

impl BragdServer {
    /// The Tournaments of the user's Clubs on the server, and those they play in.
    pub fn tournaments(&self) -> Result<Vec<Value>, String> {
        Ok(self.call("GET", "/v1/tournaments", &json!({}))?["tournaments"].as_array().cloned().unwrap_or_default())
    }

    /// A Tournament as the user sees it, moved on to now.
    pub fn tournament(&self, id: &str) -> Result<Value, String> {
        id_ok(id)?;
        self.call("GET", &format!("/v1/tournaments/{id}"), &json!({}))
    }

    /// The Tournament an invite code is for, and its rules.
    pub fn tournament_invite(&self, code: &str) -> Result<Value, String> {
        let code = code.trim();
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(crate::bragd_server::error_text("no_tournament"));
        }
        self.call("GET", &format!("/v1/tournaments/invite/{code}"), &json!({}))
    }

    /// A Tournament through its public watch link's code, read without signing in.
    pub fn tournament_watch(&self, code: &str) -> Result<Value, String> {
        let code = code.trim();
        if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(crate::bragd_server::error_text("no_tournament"));
        }
        let base = self.base()?;
        crate::bragd_server::read(crate::board::agent().get(&format!("{base}/v1/watch/{code}")).call())
    }

    /// Hands a Tournament to the server: its id and the guests' invite code.
    pub fn tournament_create(&self, body: &Value) -> Result<Value, String> {
        self.call("POST", "/v1/tournaments", body)
    }

    /// An action on Tournament `id`; the Tournament after it.
    pub fn tournament_act(&self, id: &str, what: &str, body: &Value) -> Result<Value, String> {
        id_ok(id)?;
        if !ACTIONS.contains(&what) {
            return Err(crate::bragd_server::error_text("not_found"));
        }
        self.call("POST", &format!("/v1/tournaments/{id}/{what}"), body)
    }
}
