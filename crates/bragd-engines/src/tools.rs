//! Programs on the machine that Bragd can run as engines: found the way `which` finds them
//! (plus `/usr/games` and, on Windows, downloads that kept their long names), the container
//! runtime (podman or docker), and the command that starts a program outside Bragd's own
//! environment (an AppImage's libraries, a Flatpak's sandbox).

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bragd_core::update::flatpak;

/// A program on PATH, like `which`. In a Flatpak, the host's `/usr/bin` too.
pub fn which(program: &str) -> Option<PathBuf> {
    let names = if cfg!(windows) { vec![format!("{program}.exe"), format!("{program}.cmd"), format!("{program}.bat")] } else { vec![program.to_string()] };
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        // An empty or relative entry would find the program in the working folder.
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .chain(flatpak().into_iter().flat_map(|_| ["usr/bin", "usr/local/bin"]).map(|d| Path::new(HOST).join(d).join(program)))
        .find(|p| p.is_file())
}

/// An engine program called `name`: on PATH, on Debian and its kin in `/usr/games` (where
/// their engines go), and on Windows a download that kept its long name
/// (`stockfish-windows-x86-64-avx2.exe`) in a PATH folder, WinGet's Links or its package folders. Only
/// looked for, never run.
pub fn find(name: &str) -> Option<PathBuf> {
    #[cfg(any(test, feature = "fake-program"))]
    if let Some(dir) = ONLY_IN.with_borrow(Clone::clone) {
        return Some(dir.join(name)).filter(|p| p.is_file());
    }
    which(name)
        .or_else(|| {
            let p = Path::new("/usr/games").join(name);
            (cfg!(unix) && p.is_file()).then_some(p)
        })
        .or_else(|| if cfg!(windows) { long_named(name, ".exe", windows_dirs(std::env::var_os("PATH"), std::env::var_os("LOCALAPPDATA"))) } else { None })
}

#[cfg(any(test, feature = "fake-program"))]
thread_local! {
    static ONLY_IN: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with engine programs looked for in `dir` only, on this thread: for a test that
/// must not see the engines this machine has installed.
#[cfg(any(test, feature = "fake-program"))]
pub fn only_in<R>(dir: &Path, f: impl FnOnce() -> R) -> R {
    let before = ONLY_IN.replace(Some(dir.to_path_buf()));
    let r = f();
    ONLY_IN.set(before);
    r
}

/// PATH's folders, then WinGet's `Links` folder (its command aliases: on PATH only for programs
/// started after the install), then its package folders and the one level inside each (its zips
/// unpack into a folder of their own). Never the Downloads folder: whatever lands there would
/// run as the engine.
fn windows_dirs(path: Option<OsString>, local: Option<OsString>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = path.map(|p| std::env::split_paths(&p).filter(|d| d.is_absolute()).collect()).unwrap_or_default();
    if let Some(local) = local {
        let winget = Path::new(&local).join("Microsoft").join("WinGet");
        dirs.push(winget.join("Links"));
        let packages = winget.join("Packages");
        for pkg in std::fs::read_dir(packages).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            dirs.extend(std::fs::read_dir(&pkg).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()));
            dirs.push(pkg);
        }
    }
    dirs
}

/// The first file (by name) in the first of `dirs` that is named `<name>-…`, `<name>_…` or
/// exactly `<name><ext>` (WinGet's command alias), ending in `ext`, letter case aside: an engine
/// downloaded under its long name.
pub(crate) fn long_named(name: &str, ext: &str, dirs: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let name = name.to_ascii_lowercase();
    dirs.into_iter().filter_map(|d| std::fs::read_dir(d).ok()).find_map(|rd| {
        let mut hits: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let f = p.file_name().and_then(|f| f.to_str()).unwrap_or_default().to_ascii_lowercase();
                let long = f.strip_prefix(&name).is_some_and(|r| r.starts_with(['-', '_'])) && f.ends_with(ext);
                (long || f == format!("{name}{ext}")) && p.is_file()
            })
            .collect();
        hits.sort();
        hits.into_iter().next()
    })
}

/// The container runtime: its name (`podman` or `docker`) and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    pub name: &'static str,
    pub path: PathBuf,
}

pub use bragd_core::settings::images_run_on;

/// podman or docker, as the setting `choice` allows: `auto` (podman first), `podman`,
/// `docker` or `off`. None where the images cannot run ([`images_run_on`]).
pub fn container_runtime(choice: &str) -> Option<Runtime> {
    if !images_run_on(std::env::consts::OS) {
        return None;
    }
    // A test names a fake runtime by its full path; Settings only ever stores a name.
    #[cfg(all(unix, any(test, feature = "fake-program")))]
    if Path::new(choice).is_absolute() {
        return Some(Runtime { name: "podman", path: choice.into() });
    }
    let order: &[&'static str] = match choice {
        "off" => &[],
        "podman" => &["podman"],
        "docker" => &["docker"],
        _ => &["podman", "docker"],
    };
    order.iter().find_map(|&name| which(name).map(|path| Runtime { name, path }))
}

/// Where a Flatpak sees the host's `/usr`.
const HOST: &str = "/run/host";

/// In a Flatpak, a program `which` found on the host: its path there.
fn host_path(program: &Path) -> Option<PathBuf> {
    flatpak()?;
    Some(Path::new("/").join(program.strip_prefix(HOST).ok()?))
}

/// A command for a program other than Bragd. In a Flatpak a host program runs on the host,
/// ending when Bragd's side of it ends. In an AppImage, every setting that names the
/// AppImage's folder loses those entries, so the program never loads Bragd's packed libraries.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    if let Some(host) = host_path(Path::new(program.as_ref())) {
        let mut c = Command::new("flatpak-spawn");
        c.args(["--host", "--watch-bus"]).arg(host);
        return c;
    }
    let mut c = Command::new(program);
    if let Some(appdir) = std::env::var_os("APPDIR") {
        outside(&mut c, Path::new(&appdir), std::env::vars_os());
    }
    no_window(&mut c);
    c
}

/// A command for one of Bragd's own programs (the Helper, started by a window): the program
/// as it is, environment and all, with no console window on Windows. Every process Bragd
/// starts goes through this or `command`.
pub fn own(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    no_window(&mut c);
    c
}

/// Windows gives a console program its own window when its parent has none: not this one.
fn no_window(c: &mut Command) {
    #[cfg(windows)]
    if unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() }.is_null() {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(c, CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = c;
}

/// `c` without what an AppImage unpacked at `appdir` put in the environment `vars`.
fn outside(c: &mut Command, appdir: &Path, vars: impl Iterator<Item = (OsString, OsString)>) {
    for (key, value) in vars {
        if !value.to_string_lossy().contains(&*appdir.to_string_lossy()) {
            continue;
        }
        let kept: Vec<PathBuf> = std::env::split_paths(&value).filter(|p| !p.starts_with(appdir) && !p.as_os_str().is_empty()).collect();
        match std::env::join_paths(&kept) {
            Ok(v) if !kept.is_empty() => c.env(&key, v),
            _ => c.env_remove(&key),
        };
    }
    for key in ["APPDIR", "APPIMAGE", "ARGV0", "GDK_BACKEND", "GTK_THEME"] {
        c.env_remove(key);
    }
}

/// What `c` prints, with no input, given `timeout`: its output up to `max` bytes and up to
/// 64 KB of its complaints, read while it runs so a full pipe never holds it up. Killed when it
/// runs past `timeout`.
pub fn capture(mut c: Command, timeout: Duration, max: u64) -> std::io::Result<std::process::Output> {
    fn drain(pipe: Option<impl Read + Send + 'static>, max: u64) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut v = vec![];
            if let Some(mut p) = pipe {
                let _ = (&mut p).take(max).read_to_end(&mut v);
                let _ = std::io::copy(&mut p, &mut std::io::sink());
            }
            v
        })
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn()?;
    let (out, err) = (drain(child.stdout.take(), max), drain(child.stderr.take(), 64 << 10));
    let start = Instant::now();
    // Short at first: most programs here end in a few milliseconds.
    let mut nap = Duration::from_millis(1);
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "took too long"));
        }
        std::thread::sleep(nap);
        nap = (nap * 2).min(Duration::from_millis(20));
    };
    Ok(std::process::Output { status, stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default() })
}

/// This machine's memory in whole gigabytes; 0 when it cannot be told.
pub fn ram_gb() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|m| m.lines().find_map(|l| l.strip_prefix("MemTotal:").and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())))
        .map_or(0, |kb| kb / (1024 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue 768: a test can look for engines in a folder of its own, whatever this machine has
    /// on PATH or in `/usr/games`.
    #[cfg(unix)]
    #[test]
    fn a_test_finds_engines_only_in_its_own_folder() {
        let d = std::env::temp_dir().join(format!("bragd-engines-only-in-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let fake = crate::fake_program(&d, "stockfish", "exit 0");
        assert_eq!(only_in(&d, || find("stockfish")), Some(fake));
        assert!(find("sh").is_some() && only_in(&d, || find("sh")).is_none(), "PATH is not searched");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn long_named_downloads_are_found() {
        let root = crate::test_dir("engine-names");
        let (d, e) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::create_dir_all(&e).unwrap();
        for f in ["stockfishbook.exe", "fairy-stockfish-largeboard.exe", "stockfish-notes.txt"] {
            std::fs::write(d.join(f), b"").unwrap();
        }
        std::fs::write(e.join("Stockfish-windows-x86-64-avx2.exe"), b"").unwrap();
        std::fs::write(e.join("stockfish_17_x64.exe"), b"").unwrap();
        let dirs = || vec![d.clone(), e.clone()];
        assert_eq!(long_named("stockfish", ".exe", dirs()), Some(e.join("Stockfish-windows-x86-64-avx2.exe")));
        assert_eq!(long_named("pikafish", ".exe", dirs()), None);
        assert_eq!(long_named("fairy-stockfish", ".exe", dirs()), Some(d.join("fairy-stockfish-largeboard.exe")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// WinGet's layout: a portable package unpacks into a folder of its own under Packages, and
    /// its command alias lands in Links, which is on PATH only for programs started after the
    /// install. Both are searched; PATH comes first.
    #[test]
    fn winget_installs_are_found() {
        let root = crate::test_dir("winget");
        let winget = root.join("Microsoft").join("WinGet");
        let pkg = winget.join("Packages").join("Stockfish.Stockfish_Microsoft.Winget.Source_8wekyb3d8bbwe").join("stockfish");
        let (links, on_path) = (winget.join("Links"), root.join("bin"));
        for d in [&pkg, &links, &on_path] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(pkg.join("stockfish-windows-x86-64-avx2.exe"), b"").unwrap();
        std::fs::write(links.join("stockfish.exe"), b"").unwrap();
        let dirs = || windows_dirs(Some(std::env::join_paths([&on_path]).unwrap()), Some(root.clone().into_os_string()));
        assert_eq!(long_named("stockfish", ".exe", dirs()), Some(links.join("stockfish.exe")));
        std::fs::remove_file(links.join("stockfish.exe")).unwrap();
        assert_eq!(long_named("stockfish", ".exe", dirs()), Some(pkg.join("stockfish-windows-x86-64-avx2.exe")));
        std::fs::write(on_path.join("stockfish_17.exe"), b"").unwrap();
        assert_eq!(long_named("stockfish", ".exe", dirs()), Some(on_path.join("stockfish_17.exe")), "PATH first");
        assert!(windows_dirs(None, None).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    // AppImages exist only on Linux, and the test's search paths use its `:` separator.
    #[cfg(unix)]
    #[test]
    fn an_appimage_environment_is_left_behind() {
        let mut c = Command::new("x");
        let vars = [("LD_LIBRARY_PATH", "/tmp/.mount_x/usr/lib:/usr/lib"), ("PATH", "/usr/bin"), ("GTK_PATH", "/tmp/.mount_x/gtk")].map(|(k, v)| (OsString::from(k), OsString::from(v)));
        outside(&mut c, Path::new("/tmp/.mount_x"), vars.into_iter());
        let envs: Vec<(String, Option<String>)> = c.get_envs().map(|(k, v)| (k.to_string_lossy().into(), v.map(|v| v.to_string_lossy().into()))).collect();
        assert!(envs.contains(&("LD_LIBRARY_PATH".into(), Some("/usr/lib".into()))), "{envs:?}");
        assert!(envs.contains(&("GTK_PATH".into(), None)), "{envs:?}");
        assert!(!envs.iter().any(|(k, _)| k == "PATH"));
    }

    #[test]
    fn no_runtime_when_containers_are_off() {
        assert_eq!(container_runtime("off"), None);
    }

    #[test]
    fn the_bsds_run_no_engine_images() {
        for os in ["freebsd", "netbsd", "openbsd"] {
            assert!(!images_run_on(os), "{os}");
        }
        for os in ["linux", "macos", "windows"] {
            assert!(images_run_on(os), "{os}");
        }
    }

    /// The Rust files of `dir` and below, test folders left out.
    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() && !matches!(p.file_name().and_then(|n| n.to_str()), Some("tests" | "target" | "node_modules")) {
                sources(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// The code of a Rust file before its test module.
    fn shipped(text: &str) -> &str {
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.windows(2).position(|w| w[0].trim() == "#[cfg(test)]" && w[1].contains("mod "));
        at.map_or(text, |i| {
            let cut: usize = lines[..i].iter().map(|l| l.len() + 1).sum();
            &text[..cut.min(text.len())]
        })
    }

    /// Every process Bragd starts goes through `command` or `own`, so none opens a console
    /// window on Windows: no other shipped code makes a `Command` itself.
    #[test]
    fn every_process_is_started_without_a_console_window() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = vec![];
        sources(&root.join("crates"), &mut files);
        sources(&root.join("gui/src-tauri/src"), &mut files);
        let helper = Path::new(file!()).file_name().unwrap();
        let mut seen_here = 0;
        let mut bypass = vec![];
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap();
            let n = shipped(&text).matches("Command::new(").count();
            if f.ends_with(Path::new("bragd-engines/src").join(helper)) {
                seen_here = n;
            } else if n > 0 {
                bypass.push(f.display().to_string());
            }
        }
        assert!(files.len() > 50, "the scan found the sources: {}", files.len());
        assert_eq!(seen_here, 3, "the helpers' own Command::new calls are found");
        assert!(bypass.is_empty(), "these start a process without tools::command or tools::own: {bypass:?}");
        // The test module is what is left out, and only it.
        assert_eq!(shipped("a\n#[cfg(test)]\nmod tests {\nCommand::new(x)\n}\n"), "a\n");
        assert_eq!(shipped("#[cfg(test)]\nfn f() {}\nCommand::new(x)\n").matches("Command::new(").count(), 1);
    }
}
