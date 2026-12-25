//! What a killed run leaves of its containers, and how a later run removes it. `--rm` removes
//! an engine's container when it ends, but only while Bragd's `podman run` lives to see that.
//! When Bragd is killed or crashes, podman can keep the container in its storage (`ps -a
//! --external`, state `storage`), holding its image, so the image cannot be removed. So every
//! container gets a name that says which run made it (`name`), and once a run, before its first
//! container, the leftovers of runs that are gone are removed (`sweep`).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

use crate::tools;

/// The name of a container of Bragd's that runs `tool` (lower-case letters and digits; others
/// are left out): `bragd-<tool>-<pid>-<start>-<n>`, `<start>` when this process started
/// (`started`), so a later run can tell whether the run that made it is gone (`sweep`).
/// `<start>` is 0 where it cannot be read (in a Flatpak, whose process ids the host does not
/// see, and on systems `started` does not know): such a container is never swept.
pub fn name(tool: &str) -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tool: String = tool.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect();
    if tool.is_empty() {
        tool = "engine".into();
    }
    format!("bragd-{tool}-{}-{}-{n}", std::process::id(), own_start().unwrap_or(0))
}

fn own_start() -> Option<u64> {
    static START: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *START.get_or_init(|| if bragd_core::update::flatpak().is_some() { None } else { started(std::process::id()).flatten() })
}

/// Stops the container `name`: killed at once (`rm -f` alone would wait the stop timeout, as
/// an engine that is PID 1 ignores SIGTERM), then removed (`rm -f`), not left to `--rm` alone,
/// which a `run` that is killed never gets to.
pub fn stop(rt: &Path, name: &str) {
    for verb in [&["kill", name][..], &["rm", "-f", name]] {
        let _ = tools::command(rt).args(verb).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

/// The process id and start of a container's name `name`, when it is one `name` gives.
fn parse_name(name: &str) -> Option<(u32, u64)> {
    let mut parts = name.strip_prefix("bragd-")?.split('-');
    let tool = parts.next()?;
    let nums: Vec<&str> = parts.collect();
    let number = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit());
    if tool.is_empty() || !tool.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) || nums.len() != 3 || !nums.iter().all(|n| number(n)) {
        return None;
    }
    Some((nums[0].parse().ok()?, nums[1].parse().ok()?))
}

/// Whether the container `name`, in `state` as `ps` says it, is what a run of Bragd's that is
/// gone left behind: the name is Bragd's own, it does not run (in storage only, created,
/// exited: never a running one), and its process is gone or is another program under the same
/// id (it started at another time). A process whose start cannot be read is taken as alive.
/// `started` as the function of that name.
fn leftover(name: &str, state: &str, started: &dyn Fn(u32) -> Option<Option<u64>>) -> bool {
    let idle = ["storage", "created", "configured", "exited", "stopped", "dead"].iter().any(|s| state.eq_ignore_ascii_case(s));
    match parse_name(name) {
        _ if !idle => false,
        None | Some((_, 0)) => false,
        Some((pid, start)) => match started(pid) {
            None => true,
            Some(t) => t.is_some_and(|t| t != start),
        },
    }
}

/// The containers to remove in `ps`'s lines (`<id> <name> <state>`, the state's first word:
/// podman can say `Exited (0) 2 hours ago`, `Up 3 minutes`): their ids, and whether each is in
/// storage only (podman's `rm --storage`).
fn leftovers<'a>(ps: &'a str, started: &dyn Fn(u32) -> Option<Option<u64>>) -> Vec<(&'a str, bool)> {
    ps.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let (id, name, state) = (w.next()?, w.next()?, w.next()?);
            let id_ok = !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit());
            (id_ok && leftover(name, state, started)).then(|| (id, state.eq_ignore_ascii_case("storage")))
        })
        .collect()
}

/// Once a run and runtime, before its first container starts: removes the containers that runs
/// of Bragd's that are gone left behind (`leftover`). Only names Bragd gives, never another
/// container, image or anything else.
pub fn sweep(rt: &Path) {
    static DONE: Mutex<std::collections::BTreeSet<PathBuf>> = Mutex::new(std::collections::BTreeSet::new());
    // Never in this crate's unit tests: it would act on the runtime of the machine they run on.
    if cfg!(test) || own_start().is_none() || !DONE.lock().unwrap_or_else(|e| e.into_inner()).insert(rt.to_path_buf()) {
        return;
    }
    let docker = rt.file_stem().is_some_and(|s| s.to_string_lossy().starts_with("docker"));
    let mut c = tools::command(rt);
    c.args(["ps", "-a", "--format", "{{.ID}} {{.Names}} {{.State}}"]).stdin(Stdio::null());
    if !docker {
        c.arg("--external");
    }
    let Ok(out) = tools::capture(c, std::time::Duration::from_secs(30), 4 << 20) else {
        return;
    };
    if !out.status.success() {
        return;
    }
    for (id, storage) in leftovers(&String::from_utf8_lossy(&out.stdout), &started) {
        let mut c = tools::command(rt);
        c.arg("rm").args(storage.then_some("--storage")).arg(id).stdin(Stdio::null());
        let _ = tools::capture(c, std::time::Duration::from_secs(30), 4096);
    }
}

/// When the process `pid` started, in the system's own unit: `None` when there is no such
/// process, `Some(None)` when there is one but its start cannot be read.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn started(pid: u32) -> Option<Option<u64>> {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        // Hidden (`hidepid`) is not gone: another user's process answers kill(0) with EPERM.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => unlisted(pid),
        Err(_) => Some(None),
        // Field 22, `starttime`, in clock ticks since boot; counted after the `(name)`.
        Ok(s) => Some(s.rfind(')').and_then(|i| s[i + 1..].split_whitespace().nth(19)?.parse().ok())),
    }
}

#[cfg(target_os = "macos")]
fn started(pid: u32) -> Option<Option<u64>> {
    let mut i: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let n = unsafe { libc::proc_pidinfo(pid as libc::c_int, libc::PROC_PIDTBSDINFO, 0, (&raw mut i).cast(), size) };
    if n == size {
        return Some(Some(i.pbi_start_tvsec * 1_000_000 + i.pbi_start_tvusec));
    }
    (std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)).then_some(None)
}

#[cfg(windows)]
fn started(pid: u32) -> Option<Option<u64>> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, GetLastError, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            // No such process; any other refusal (access denied) is one that lives.
            return (GetLastError() != ERROR_INVALID_PARAMETER).then_some(None);
        }
        let mut code = 0u32;
        let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut made, mut e, mut k, mut u) = (z, z, z, z);
        let ended = GetExitCodeProcess(h, &mut code) != 0 && code != STILL_ACTIVE as u32;
        let ok = GetProcessTimes(h, &mut made, &mut e, &mut k, &mut u) != 0;
        CloseHandle(h);
        if ended {
            return None;
        }
        Some(ok.then_some(((made.dwHighDateTime as u64) << 32) | made.dwLowDateTime as u64))
    }
}

/// `started` for a process the system does not list: gone only when kill(0) says there is no
/// such process. Hidden (Linux's `hidepid`, FreeBSD's `see_other_uids`) is not gone: another
/// user's process answers with EPERM.
#[cfg(any(target_os = "linux", target_os = "android", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
fn unlisted(pid: u32) -> Option<Option<u64>> {
    // Above i32::MAX kill() would ask for a process group: no process has such an id.
    if pid > i32::MAX as u32 {
        return None;
    }
    let gone = unsafe { libc::kill(pid as libc::pid_t, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
    (!gone).then_some(None)
}

/// The BSDs: the process's `kinfo_proc` (NetBSD's `kinfo_proc2`) by sysctl. NetBSD keeps the
/// start as the clock said at fork: microseconds since 1970, as on macOS. FreeBSD and OpenBSD
/// add the boot time when asked, which moves whenever the clock is set (ntpd, `date`), so a live
/// run would read another start than its name has: there it is counted from boot instead
/// (FreeBSD in microseconds, OpenBSD in milliseconds).
#[cfg(any(target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
fn started(pid: u32) -> Option<Option<u64>> {
    #[cfg(any(target_os = "freebsd", target_os = "openbsd"))]
    type Info = libc::kinfo_proc;
    #[cfg(target_os = "netbsd")]
    type Info = libc::kinfo_proc2;
    let size = std::mem::size_of::<Info>();
    let Ok(p) = libc::c_int::try_from(pid) else {
        return None;
    };
    #[cfg(target_os = "freebsd")]
    let (mib, end) = ([libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, p], std::mem::offset_of!(Info, ki_start) + std::mem::size_of::<libc::timeval>());
    #[cfg(target_os = "netbsd")]
    let (mib, end) = ([libc::CTL_KERN, libc::KERN_PROC2, libc::KERN_PROC_PID, p, size as libc::c_int, 1], std::mem::offset_of!(Info, p_ustart_usec) + 4);
    #[cfg(target_os = "openbsd")]
    let (mib, end) = ([libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, p, size as libc::c_int, 1], std::mem::offset_of!(Info, p_ustart_usec) + 4);
    #[cfg(any(target_os = "freebsd", target_os = "openbsd"))]
    let boot = || {
        let mut t: libc::timeval = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::timeval>();
        let mib = [libc::CTL_KERN, libc::KERN_BOOTTIME];
        let rc = unsafe { libc::sysctl(mib.as_ptr(), 2, (&raw mut t).cast(), &mut len, std::ptr::null_mut(), 0) };
        (rc == 0 && len == std::mem::size_of::<libc::timeval>()).then(|| t.tv_sec as i64 * 1_000_000 + t.tv_usec as i64)
    };
    #[cfg(any(target_os = "freebsd", target_os = "openbsd"))]
    let before = boot();
    let mut i: Info = unsafe { std::mem::zeroed() };
    let mut len = size;
    let rc = unsafe { libc::sysctl(mib.as_ptr(), mib.len() as libc::c_uint, (&raw mut i).cast(), &mut len, std::ptr::null_mut(), 0) };
    if rc != 0 {
        // FreeBSD says ESRCH for no such process; NetBSD and OpenBSD answer with nothing.
        return if std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) { unlisted(pid) } else { Some(None) };
    }
    if len == 0 {
        return unlisted(pid);
    }
    // FreeBSD's kernel may fill a kinfo_proc of another size than libc's: only the start counts.
    if len < end {
        return Some(None);
    }
    // A record of another process (FreeBSD looks a large number up as a thread id), or one
    // without its start (exiting, or NetBSD's lock taken), tells nothing.
    #[cfg(target_os = "freebsd")]
    let (own, sec, usec) = (i.ki_pid, i.ki_start.tv_sec as i64, i.ki_start.tv_usec as i64);
    #[cfg(not(target_os = "freebsd"))]
    let (own, sec, usec) = (i.p_pid, i.p_ustart_sec as i64, i.p_ustart_usec as i64);
    #[cfg(target_os = "freebsd")]
    let valid = sec != 0;
    #[cfg(not(target_os = "freebsd"))]
    let valid = i.p_uvalid != 0;
    if own != p || !valid {
        return Some(None);
    }
    let start = sec * 1_000_000 + usec;
    // The clock set between the two reads: the boot time is not the one the start was made with.
    #[cfg(any(target_os = "freebsd", target_os = "openbsd"))]
    let start = match before {
        Some(b) if before == boot() => start - b,
        _ => return Some(None),
    };
    // shortcut: OpenBSD rounds start+boot to microseconds after adding, so the difference can
    // flip by 1 µs after a clock step; milliseconds make that rare, not impossible.
    #[cfg(target_os = "openbsd")]
    let start = start / 1000;
    Some(u64::try_from(start).ok())
}

/// shortcut: other systems are not read, so every process is taken as alive and
/// nothing is swept there; read their process start to sweep.
#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos", windows, target_os = "freebsd", target_os = "netbsd", target_os = "openbsd")))]
fn started(_pid: u32) -> Option<Option<u64>> {
    Some(None)
}

#[cfg(test)]
mod tests {
    /// Every tool's name parses back to this process; names Bragd never gives do not.
    #[test]
    fn container_names_are_bragds_own_and_parse_back() {
        use super::{name, parse_name};
        for tool in ["stockfish", "lc0", "bragd-pikafish", "bounds", ""] {
            let n = name(tool);
            assert!(n.starts_with("bragd-") && n.contains(&format!("-{}-", std::process::id())), "{n}");
            let (pid, _) = parse_name(&n).unwrap_or_else(|| panic!("{n}"));
            assert_eq!(pid, std::process::id());
        }
        assert_eq!(name("bragd-pikafish").split('-').nth(1), Some("bragdpikafish"));
        assert_eq!(parse_name("bragd-stockfish-4242-77-3"), Some((4242, 77)));
        for other in [
            "bragd-stockfish-4242-0",
            "bragd-stockfish-4242",
            "bragd-stockfish-4242-1-2-3",
            "bragd-Stockfish-4242-0-1",
            "bragd-stock-fish-4242-0-1",
            "bragd--4242-0-1",
            "bragd-stockfish-42a-0-1",
            "bragd-stockfish--0-1",
            "mybragd-stockfish-4242-0-1",
            "stockfish-4242-0",
            "nginx",
            "",
        ] {
            assert_eq!(parse_name(other), None, "{other}");
        }
    }

    /// Only an idle container of Bragd's whose run is gone is a leftover: never a running one,
    /// another name, a live run's, or one whose start (0) was not known.
    #[test]
    fn only_idle_containers_of_runs_that_are_gone_are_leftovers() {
        use super::{leftover, leftovers};
        // pid 10 lives, started at 500; 11 lives, start unreadable; every other pid is gone.
        let started = |pid: u32| match pid {
            10 => Some(Some(500)),
            11 => Some(None),
            _ => None,
        };
        let is = |n: &str, s: &str| leftover(n, s, &started);
        assert!(is("bragd-stockfish-20-500-0", "storage"));
        assert!(is("bragd-stockfish-20-500-0", "Exited"));
        assert!(is("bragd-lc0-20-500-3", "created"));
        // The pid is another program's now: it started at another time.
        assert!(is("bragd-stockfish-10-400-0", "storage"));
        // The live run's own, idle or not.
        assert!(!is("bragd-stockfish-10-500-0", "storage"));
        assert!(!is("bragd-stockfish-10-500-0", "created"));
        // Its start cannot be read: taken as alive.
        assert!(!is("bragd-stockfish-11-400-0", "storage"));
        // Running, paused or on its way: never, whoever made it.
        for s in ["running", "paused", "stopping", "removing", "restarting", "unknown", ""] {
            assert!(!is("bragd-stockfish-20-500-0", s), "{s}");
        }
        // Start 0: made where it could not be read (a Flatpak): never.
        assert!(!is("bragd-stockfish-20-0-0", "storage"));
        // Not Bragd's.
        assert!(!is("my-stockfish-20-500-0", "storage"));
        assert!(!is("stockfish-20-0", "exited"));

        let ps = "\
abc123 bragd-stockfish-20-500-0 storage
def456 bragd-lc0-20-500-1 exited
0a0a0a bragd-stockfish-10-500-0 storage
111111 bragd-stockfish-20-500-2 running
222222 someone-else storage
--rm bragd-stockfish-20-500-9 storage
444444 bragd-stockfish-20-500-8 storage extra
666666 bragd-lc0-20-500-4 Exited (0) 2 hours ago
777777 bragd-lc0-20-500-5 Up 3 minutes
888888 bragd-bounds-20-500-6 Created
";
        assert_eq!(leftovers(ps, &started), vec![("abc123", true), ("def456", false), ("444444", true), ("666666", false), ("888888", false)]);
    }

    /// This process is alive by `started`, with a start, and one that cannot exist is gone.
    #[cfg(any(target_os = "linux", target_os = "android", target_os = "macos", windows, target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
    #[test]
    fn this_process_has_a_start_and_a_missing_one_is_gone() {
        let me = super::started(std::process::id());
        assert!(matches!(me, Some(Some(t)) if t > 0), "{me:?}");
        assert_eq!(me, super::started(std::process::id()));
        assert_eq!(super::started(u32::MAX - 1), None);
    }

    /// A child started after this process has a start no earlier than this one's; once it has
    /// ended and been waited for, it is gone.
    #[cfg(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
    #[test]
    fn a_child_starts_later_and_is_gone_once_ended() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        // A just-forked process may not have its start yet (NetBSD's `p_uvalid` is 0 until the
        // fork is done): wait by state until it is known; the limit only guards against a hang.
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut it = super::started(child.id());
        while matches!(it, Some(None)) && std::time::Instant::now() < limit {
            std::thread::sleep(std::time::Duration::from_millis(1));
            it = super::started(child.id());
        }
        let me = super::started(std::process::id()).flatten().unwrap();
        assert!(matches!(it, Some(Some(t)) if t >= me), "{it:?} against {me}");
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(super::started(child.id()), None);
    }
}
