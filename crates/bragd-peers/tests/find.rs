//! Finding a Helper by mDNS over this machine's own network interfaces.

use std::time::Duration;

use bragd_peers::find::{advertise, interfaces, look, refused};

/// The announcing and the looking each have their own mDNS daemon, as two Helpers do, so the
/// packets go through the system's multicast sockets. Where macOS keeps this test off the local
/// network, nothing is found, and that is what it must say; ci.yml runs it there as root too,
/// which macOS always lets on.
#[test]
fn looking_around_finds_an_announced_helper_or_says_macos_refused() {
    // Keys of this run's own: other Helpers on the network may answer too.
    let key = |who: &str| format!("{:08x}{who}", std::process::id());
    let addrs: Vec<_> = interfaces().into_iter().flat_map(|i| i.addrs).map(|ip| (ip, 47247).into()).collect();
    assert!(!addrs.is_empty(), "this test needs a network interface besides loopback");
    let _advert = advertise("bragd-test", &key("a"), &addrs).unwrap();

    let seen = |me: &str| look(Duration::from_secs(1), me).unwrap().into_iter().find(|f| f.key == key("a"));
    if refused() {
        assert_eq!(seen(&key("b")), None, "found a Helper although refused");
        eprintln!("macOS refused the local network");
        return;
    }
    // Tries only guard against a hang: the first announcement may come after the first look.
    let found = (0..20).find_map(|_| seen(&key("b"))).expect("the announced Helper was not found");
    assert_eq!(found.name, "bragd-test");
    assert!(addrs.contains(&found.addr.parse().unwrap()), "{found:?} is not one of {addrs:?}");
    // A Helper does not find itself.
    assert_eq!(seen(&key("a")), None);
}
