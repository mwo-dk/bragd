//! The options an engine offers, read from the lines it writes when it starts. Where the
//! values the user sets are kept, and checking them against this machine, is the host's.

/// One of the options an engine offers.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EngineOption {
    pub name: String,
    /// `spin` (a whole number from `min` to `max`), `check` (true or false), `combo` (one of
    /// `vars`), `string` or `button`.
    pub kind: String,
    pub default: String,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub vars: Vec<String>,
}

/// Options a host sets itself for each position or engine (the lines, the Variant, the
/// tablebases): not the user's to set.
const MANAGED: &[&str] = &["MultiPV", "USI_MultiPV", "UCI_Chess960", "UCI_Variant", "Ponder", "USI_Ponder", "SyzygyPath", "usemillisec", "variant"];

impl EngineOption {
    /// One the user can set: not one the host sets, and no button (each analysis starts the
    /// engine afresh, so a button pressed would do nothing).
    pub fn settable(&self) -> bool {
        self.kind != "button" && !MANAGED.iter().any(|m| m.eq_ignore_ascii_case(&self.name))
    }
}

/// A UCI or USI `option name … type … [default …] [min …] [max …] [var …]*` line.
pub fn parse_option(line: &str) -> Option<EngineOption> {
    let mut o = EngineOption::default();
    let mut field = "";
    for w in line.split_whitespace().skip(1) {
        // A name may hold any word but `type`.
        if matches!(w, "name" | "type" | "default" | "min" | "max" | "var") && (field != "name" || w == "type") {
            field = w;
            if w == "var" {
                o.vars.push(String::new());
            }
            continue;
        }
        let join = |s: &mut String| {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(w);
        };
        match field {
            "name" => join(&mut o.name),
            "type" => o.kind = w.to_string(),
            "default" => join(&mut o.default),
            "min" => o.min = w.parse().ok(),
            "max" => o.max = w.parse().ok(),
            "var" => join(o.vars.last_mut().expect("pushed at var")),
            _ => {}
        }
    }
    if o.default == "<empty>" {
        o.default.clear();
    }
    (!o.name.is_empty() && !o.kind.is_empty()).then_some(o)
}

/// A UCCI `option <name> type … [min …] [max …] [var …]* [default …]` line: its name is the
/// one word after `option`.
pub fn parse_ucci_option(line: &str) -> Option<EngineOption> {
    let mut w = line.split_whitespace().skip(1);
    let name = w.next()?;
    let rest: Vec<&str> = w.collect();
    let mut o = parse_option(&format!("option name {name} {}", rest.join(" ")))?;
    if o.default == "<empty>" {
        o.default.clear();
    }
    o.name = name.into();
    Some(o)
}

/// The engine's name without its version (`Stockfish 17.1` → `Stockfish`, `Lc0 v0.31.2` →
/// `Lc0`): its options' key, kept when it is upgraded.
pub fn engine_key(name: &str) -> String {
    let mut w: Vec<&str> = name.split_whitespace().collect();
    let version = |s: &str| {
        let s = s.trim_start_matches(['v', 'V']);
        s.starts_with(|c: char| c.is_ascii_digit()) || s.starts_with("dev")
    };
    while w.len() > 1 && w.last().is_some_and(|l| version(l)) {
        w.pop();
    }
    if w.is_empty() { "engine".into() } else { w.join(" ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_read() {
        let o = parse_option("option name Skill Level type spin default 20 min 0 max 20").unwrap();
        assert_eq!((o.name.as_str(), o.kind.as_str(), o.default.as_str(), o.min, o.max), ("Skill Level", "spin", "20", Some(0), Some(20)));
        let c = parse_option("option name Backend type combo default cuda var cuda var opencl blas var eigen").unwrap();
        assert_eq!(c.vars, ["cuda", "opencl blas", "eigen"]);
        let w = parse_option("option name EvalFile type string default <empty>").unwrap();
        assert_eq!(w.default, "");
        assert!(parse_option("option name Clear Hash type button").is_some_and(|b| !b.settable()));
        for managed in ["MultiPV", "UCI_Variant", "SyzygyPath", "UCI_Chess960"] {
            assert!(!parse_option(&format!("option name {managed} type string default x")).unwrap().settable(), "{managed}");
        }
        assert!(parse_option("option type spin").is_none(), "no name");
        assert_eq!(engine_key("Stockfish 17.1"), "Stockfish");
        assert_eq!(engine_key("Lc0 v0.31.2"), "Lc0");
        assert_eq!(engine_key("Stockfish dev-20250101-abc"), "Stockfish");
        assert_eq!(engine_key("YaneuraOu NNUE 8.30 64AVX2"), "YaneuraOu NNUE");
        assert_eq!(engine_key("Fairy-Stockfish 14.0.1 LB"), "Fairy-Stockfish 14.0.1 LB");
        let u = parse_ucci_option("option hashsize type spin min 0 max 1024 default 0").unwrap();
        assert_eq!((u.name.as_str(), u.kind.as_str(), u.max, u.default.as_str()), ("hashsize", "spin", Some(1024), "0"));
    }
}
