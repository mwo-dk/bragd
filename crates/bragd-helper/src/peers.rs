//! Peers in the Helper (`bragd-peers`): it listens for the user's other machines only while
//! `[peers] on` is set, on the interface picked or the home network's addresses, and announces
//! itself there by mDNS. Settings → Peers asks it to show a code, pair, unpair, look around and
//! say hello. Its key and Peers are in `peers/` in the Helper's folder. While Peers are on, it
//! shares the Position store and the queue with them (`crate::share`).

use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use bragd_core::t;
use bragd_peers::find::{self, Advert, Found, Interface};
use bragd_peers::{Failed, Listening, Node, Peer};

/// How long Look around listens for other Helpers.
const LOOK: Duration = Duration::from_secs(3);

/// Peers as Settings → Peers shows them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct View {
    pub on: bool,
    /// This machine's name and key.
    pub name: String,
    pub id: String,
    /// The addresses listened on; empty while off.
    pub listening: Vec<String>,
    /// Why it does not listen although on.
    pub error: Option<String>,
    /// The code shown: its digits, seconds and tries left.
    pub code: Option<(String, u64, u32)>,
    pub peers: Vec<PeerView>,
    pub interfaces: Vec<Interface>,
    /// The shared queue as this machine sees it: its analysis and model jobs still to do or
    /// running (lent to a Peer, or here), and those it does for a Peer.
    #[serde(default)]
    pub queue: Vec<crate::jobs::Job>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PeerView {
    #[serde(flatten)]
    pub peer: Peer,
    /// Whether it answered just now; `None` when not asked.
    pub online: Option<bool>,
    /// How the Position store's sync with it stands, and what it works on; None before the first.
    #[serde(default)]
    pub sync: Option<crate::share::Synced>,
}

#[derive(Default)]
struct Live {
    node: Option<Arc<Node>>,
    listening: Option<Listening>,
    advert: Option<Advert>,
    error: Option<String>,
}

static LIVE: LazyLock<Mutex<Live>> = LazyLock::new(Mutex::default);
/// Held while `apply` runs, so one `apply` at a time; `LIVE` only while it reads or sets it.
static APPLYING: Mutex<()> = Mutex::new(());
/// The Helper's jobs, shared with Peers once this machine is one (`start`).
static JOBS: OnceLock<Arc<crate::jobs::Jobs>> = OnceLock::new();
static SHARE: OnceLock<Arc<crate::share::Share>> = OnceLock::new();

/// The Helper's jobs, to share with Peers: before `apply`.
pub fn start(jobs: &Arc<crate::jobs::Jobs>) {
    let _ = JOBS.set(jobs.clone());
}

/// What this machine shares with its Peers, once it is one and the Helper has started.
pub fn share() -> Option<&'static Arc<crate::share::Share>> {
    SHARE.get()
}

fn live() -> MutexGuard<'static, Live> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// This machine as a Peer, its key made the first time.
fn node(l: &mut Live) -> Result<Arc<Node>, String> {
    if let Some(n) = &l.node {
        return Ok(n.clone());
    }
    let dir = crate::folder().ok_or("no data folder")?.join("peers");
    let n = Node::open(&dir, &bragd_peers::machine_name(), crate::VERSION).map_err(|e| e.to_string())?;
    if let Some(jobs) = JOBS.get()
        && SHARE.get().is_none()
    {
        let share = crate::share::Share::new(n.clone(), jobs.clone());
        let _ = SHARE.set(share.clone());
        let _ = jobs.peers.set(share.clone() as Arc<dyn crate::jobs::Peers>);
        // The Position store's sync, from when this machine first is a Peer; it leaves with
        // the Helper, not waited for.
        let jobs = jobs.clone();
        std::thread::spawn(move || share.run(&|| jobs.quitting()));
    }
    l.node = Some(n.clone());
    Ok(n)
}

/// Listens, or stops, as config.toml's `[peers]` says now.
pub fn apply() {
    let _one = APPLYING.lock().unwrap_or_else(|e| e.into_inner());
    let cfg = bragd_core::config::Config::load().unwrap_or_default().peers;
    // Stopped outside `LIVE`: a listener's threads are joined.
    let stopped = {
        let mut l = live();
        l.error = None;
        (l.advert.take(), l.listening.take())
    };
    drop(stopped);
    if let Some(s) = SHARE.get() {
        s.on.store(false, Ordering::Relaxed);
    }
    if !cfg.on {
        return;
    }
    let n = match node(&mut live()) {
        Ok(n) => n,
        Err(e) => return live().error = Some(e),
    };
    let addrs = find::listen_addrs(&cfg.interface, bragd_peers::PORT);
    if addrs.is_empty() {
        live().error = Some(t!("peers.error.no_network"));
        return;
    }
    match n.listen(&addrs) {
        Ok(listening) => {
            // Without mDNS a Peer is still reached by its address.
            let advert = find::advertise(n.name(), &n.id(), &listening.addrs).map_err(|e| crate::note(format_args!("mDNS: {e}"))).ok();
            let mut l = live();
            (l.advert, l.listening) = (advert, Some(listening));
            if let Some(s) = SHARE.get() {
                s.on.store(true, Ordering::Relaxed);
            }
        }
        Err(e) => live().error = Some(t!("peers.error.listen", "why" => e)),
    }
}

/// Peers, with whether each answered when `hello` asks them.
pub fn view(hello: bool) -> Result<View, String> {
    // Not locked while the hellos wait.
    let (n, listening, error) = {
        let mut l = live();
        let at = l.listening.as_ref().map(|x| x.addrs.iter().map(ToString::to_string).collect()).unwrap_or_default();
        (node(&mut l)?, at, l.error.clone())
    };
    let peers = n.peers();
    let online: Vec<Option<bool>> = if hello {
        let asked: Vec<_> = peers
            .iter()
            .map(|p| {
                let (n, id) = (n.clone(), p.key.clone());
                std::thread::spawn(move || n.hello(&id).is_ok())
            })
            .collect();
        asked.into_iter().map(|h| Some(h.join().unwrap_or(false))).collect()
    } else {
        vec![None; peers.len()]
    };
    Ok(View {
        on: bragd_core::config::Config::load().unwrap_or_default().peers.on,
        name: n.name().into(),
        id: n.id(),
        listening,
        error,
        code: n.code(),
        // Fresh names and versions after the hellos.
        peers: n.peers().into_iter().zip(online).map(|(peer, online)| PeerView { sync: SHARE.get().and_then(|s| s.synced(&peer.key)), peer, online }).collect(),
        interfaces: find::interfaces(),
        queue: JOBS.get().map(|j| shared_queue(&j.list())).unwrap_or_default(),
    })
}

/// The jobs of the shared queue among `jobs`: analysis and model jobs to do or running, and
/// those done for a Peer that run now.
fn shared_queue(jobs: &[crate::jobs::Job]) -> Vec<crate::jobs::Job> {
    use crate::jobs::{Lane, Status};
    jobs.iter().filter(|j| matches!(Lane::of(&j.work), Lane::Analysis | Lane::Model) && matches!(j.status, Status::Queued | Status::Running)).cloned().collect()
}

fn listening() -> Result<Arc<Node>, String> {
    let mut l = live();
    if l.listening.is_none() {
        return Err(t!("peers.error.off"));
    }
    node(&mut l)
}

/// A code for the other machine to type; it listens only while Peers are on.
pub fn show_code() -> Result<View, String> {
    listening()?.show_code(bragd_peers::CODE_TTL).map_err(|e| e.to_string())?;
    view(false)
}

pub fn hide_code() -> Result<View, String> {
    listening()?.hide_code();
    view(false)
}

pub(crate) fn why(f: Failed, addr: &str) -> String {
    match f {
        Failed::Refused(w) => t!(&format!("peers.error.{}", w.id())),
        Failed::Line(e) => t!("peers.error.unreachable", "addr" => addr, "why" => e),
    }
}

/// Pairs with the machine at `addr` showing `code`.
pub fn pair(addr: &str, code: &str) -> Result<View, String> {
    let n = listening()?;
    n.pair_with(addr, code).map_err(|f| why(f, addr))?;
    view(false)
}

pub fn unpair(id: &str) -> Result<View, String> {
    let n = node(&mut live())?;
    n.unpair(id).map_err(|e| e.to_string())?;
    if let Some(s) = SHARE.get() {
        s.forget(id);
    }
    view(false)
}

/// Other Helpers announcing themselves on the home network, and Peers found at a new address:
/// a Peer's address moves only once it has answered there with its pinned key.
pub fn look() -> Result<Vec<Found>, String> {
    let n = node(&mut live())?;
    let found = answer(find::look(LOOK, &n.id())?, find::refused)?;
    for f in &found {
        if n.peers().iter().any(|p| p.key == f.key && p.addr != f.addr) {
            let _ = n.moved(&f.key, &f.addr);
        }
    }
    Ok(found)
}

/// What Look around says: the Helpers found, or with none, that macOS refused the search. Asked
/// after the search, so a user who allows Bragd while it runs is not told otherwise.
fn answer(found: Vec<Found>, refused: impl FnOnce() -> bool) -> Result<Vec<Found>, String> {
    if found.is_empty() && refused() { Err(t!("peers.error.refused")) } else { Ok(found) }
}

/// Whether the Helper stays when no window is open: it does while Peers are on.
pub fn keeps_helper() -> bool {
    live().listening.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_around_says_when_macos_refused_the_search_instead_of_showing_nothing() {
        let said = answer(vec![], || true).unwrap_err();
        assert!(said.contains("System Settings → Privacy & Security → Local Network"), "{said}");
        assert_eq!(answer(vec![], || false), Ok(vec![]));
        let found = vec![Found { name: "laptop".into(), key: "5e".into(), addr: "192.168.1.20:47247".into() }];
        assert_eq!(answer(found.clone(), || true), Ok(found));
    }
}
