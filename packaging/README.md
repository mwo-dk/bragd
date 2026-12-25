# Releases and channels

A release is every installer, each with its `.sha256`, one `SHA256SUMS` over all of them, and
every channel, or it does not go out (CLAUDE.md, Shipping).

| Channel | What | Made by | Secret |
|---|---|---|---|
| GitHub release | `.deb`, `.rpm`, AppImage (x64, arm64); `.dmg` (Apple Silicon, x64); NSIS `.exe` and `.msi` (x64, arm64); the Flatpak bundle; the FreeBSD, NetBSD and OpenBSD desktop archives (x64, [bsd/](#the-bsds)); the built frontend for the ports; SBOM, CBOM, notices | `release.yml` | none |
| Homebrew | the `bragd` cask in [mwo-dk/homebrew-bragd](https://github.com/mwo-dk/homebrew-bragd): the `.dmg` on macOS, the AppImage on Linux (`taps/generate.sh`) | `release.yml`, job `taps` | `TAP_TOKEN` |
| WinGet | `mwo-dk.Bragd` in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs), the NSIS installers, by Komac; the first version by hand from [winget/](winget/README.md) | `winget.yml`, Mondays | `WINGET_TOKEN` |
| Flatpak | `io.github.mwo_dk.Bragd` (`flatpak/`), built, linted and started by `flatpak.yml`; its bundle is a release file. Not on Flathub. | `flatpak.yml` in `release.yml` | none |
| Nix | the flake at the root (`flake.nix`, `nix/package.nix`): `nix run github:mwo-dk/bragd` | `nix.yml` in `release.yml` | none |
| BSD ports and pkgsrc | `games/bragd` for FreeBSD ([freebsd/](freebsd/README.md)) and OpenBSD ([openbsd/](openbsd/README.md)), `wip/bragd` for pkgsrc ([pkgsrc/](pkgsrc/README.md)); built from the tag and `bragd-frontend-vX.Y.Z.tar.gz`. Submitted by hand | by hand | none |
| AUR | `bragd` and `bragd-bin` ([aur/](aur/README.md)). Published by hand | by hand | none |
| Scripts | `install/install.sh` (Linux, macOS) and `install/install.ps1` (Windows) build from source | by hand | none |

Without its secret a channel's job fails. Before it makes a draft, a release run (and a
rehearsal) checks in its `channels` job that `TAP_TOKEN` and `WINGET_TOKEN` are set and still sign
in, so an expired token stops the release before anything is published.

## Releasing by hand, until the triggers are on

`release.yml` and `release-pr.yml` have no `push` or `schedule` trigger yet ([#512](https://github.com/mwo-dk/bragd/issues/512)): nothing is released
before 1.0.0 (CLAUDE.md), and a push trigger would turn every push red while `Cargo.toml` holds an
unreleased 0.x version. Until they are on, a release is:

1. `gh workflow run release.yml --ref master -f rehearsal=true`, on the Saturday: tomorrow's
   release built and checked, nothing published.
2. `gh workflow run release-pr.yml --ref master`: the release pull request, with auto-merge on.
3. Once it has merged: `gh workflow run release.yml --ref master`. Merging it releases nothing
   by itself.

## The week

| When (UTC) | What |
|---|---|
| Every night, 02:17 | `nightly.yml`: Flatpak, Nix and the BSDs on master when it changed; red when the version in `Cargo.toml` has no published release (`unreleased.sh`) |
| Saturday, 03:47 | `images.yml`: the engine images built again ([images/](images/README.md)) |
| Saturday, 06:17 | `release.yml`, rehearsal: tomorrow's release built and checked, nothing published. Only by hand until 1.0.0 |
| Sunday, 06:17 | `release-pr.yml`: the release pull request, with auto-merge on; its merge releases. Only by hand until 1.0.0 |
| Monday, 05:23 | `coxswain-sync.yml`: the upstream sync issue |
| Monday, 06:00 | `winget.yml`: the newest release to WinGet |
| Monday, 06:17 | `deps.yml`: advisories, licences, bills of materials |

## The release pull request

`release-pr.py` makes it from the `changelog.d/` rows: minor when a row is marked
`<!-- feature -->`, patch otherwise; from a 0.x version it makes 1.0.0, since nothing is released
before it. It refuses, changing nothing:

| Exit | Why | Do |
|---|---|---|
| 2 | `changelog.d/` has no rows | nothing: no release this week |
| 3 | the version in `Cargo.toml` has no published release (it does not hold before the first release) | finish that release: fix what failed, then `gh workflow run release.yml` on master; or `--unreleased-ok`, the owner's decision only |
| 4 | the new version's milestone `X.Y.Z` has open issues (not those labelled `post-release` or titled "After the release…"); a version with no milestone of its own is held by every open milestone above the current version up to the next minor | close them or move them on; or `--open-issues-ok`, the owner's decision only (a rehearsal by hand: the *open-issues-ok* input of `release.yml`) |
| 5 | a feature row has no tour card | add the card to `crates/bragd-core/src/tour.rs` |

### Tour cards

Every user-facing feature ships a tour card (CLAUDE.md, Every feature). A feature's
`changelog.d/` row names its card after the feature marker:

```markdown
| **What a user gets.** In plain words. | [Page](area/page.md#anchor) | <!-- feature --> <!-- tour: card-id -->
```

`card-id` must appear in quotes (`"card-id"`) in `crates/bragd-core/src/tour.rs`, where the cards
live, keyed by the version they arrive in. A feature row with no marker, or a marker whose card
is not there, stops the release pull request with exit 5 and names the file.

## The BSDs

`bsd.yml` builds the window and the Helper for FreeBSD 14.5, NetBSD 10.1 and OpenBSD 7.9, each in
a virtual machine of that system (vmactions), with the system's own Rust, WebKitGTK and GTK
packages, starts `bragd-gui --version` there, and packs the result with `bsd/pack.sh`. In a
release, the `upload` job packs those binaries again with the release's tag and notices as
`bragd-desktop-vX.Y.Z-x86_64-unknown-<system>.tar.gz`, each with its `.sha256`. Pull requests
run `bsd.yml` only when `bsd/` or the workflow changes; every pull request runs
`tools/msrv-check.py`, which fails when a locked dependency needs a newer Rust than one of the
three systems packages.

| File | What |
|---|---|
| `bsd/pack.sh` | The archive: `bragd-gui`, `bragd-helper`, `bragd.desktop`, `bragd.png`, licence, README, notices |
| `bsd/bragd.desktop` | The menu entry in the archive |

On the BSDs, Calls are off (their WebKitGTK has no WebRTC; the app checks at start) and Engine container images are not
used (they are Linux images); the app says so where it applies
([install page](../docs/getting-started/install.md#freebsd-netbsd-and-openbsd)).

## Submitting the ports and the AUR

FreeBSD's `games/bragd`, pkgsrc's `wip/bragd`, OpenBSD's `games/bragd` and the AUR's `bragd` and
`bragd-bin` are submitted by hand, by the owner, once a release is published ([#393](https://github.com/mwo-dk/bragd/issues/393),
[#394](https://github.com/mwo-dk/bragd/issues/394), [#395](https://github.com/mwo-dk/bragd/issues/395),
[#396](https://github.com/mwo-dk/bragd/issues/396)). Submitting publishes in the owner's name, so
nothing does it by itself. Each one is built and tested from a source tarball of master in that
system. At a release only the version and the checksums change, and the crate lists are written
again from the tag's `Cargo.lock`, all by the commands below.

They need these files from the release, all made by `release.yml` and listed in
`release-assets.sh`:

| File | Used by |
|---|---|
| The tag's source archive, which GitHub makes from `vX.Y.Z` | FreeBSD, pkgsrc, OpenBSD, `bragd` |
| `bragd-frontend-vX.Y.Z.tar.gz`, the built `gui/dist` (job `boms`) | FreeBSD, pkgsrc, OpenBSD |
| `Bragd_X.Y.Z_amd64.deb`, `Bragd_X.Y.Z_arm64.deb` | `bragd-bin` |
| `LICENSE` at the tag | `bragd-bin` |

### FreeBSD: games/bragd

1. In a FreeBSD 15 machine, as root, with a clone of this repository:
   `pkg install git portlint rust`, then `sh packaging/freebsd/update-port.sh vX.Y.Z`. It writes
   the version, `distinfo` and `Makefile.crates`, installs what the build needs as packages,
   builds, checks the plist and the package, runs `portlint`, and writes `out/port.diff`
   (the port and its `SUBDIR` line in `games/Makefile`, against the ports tree's main).
2. Commit `games/bragd/Makefile`, `Makefile.crates` and `distinfo` back here in a pull request.
3. File the diff at <https://bugs.freebsd.org/bugzilla/enter_bug.cgi?product=Ports%20%26%20Packages>,
   component *Individual Port(s)*, summary `[NEW PORT] games/bragd: Play, study and keep board
   games`, with `out/port.diff` attached.
4. Answer the committer's review. Once it is in the tree, a new version is a
   `games/bragd: Update to X.Y.Z` report with the diff and *maintainer-approval* `+`.

### pkgsrc: wip/bragd

1. Get wip access as <https://pkgsrc.org/wip/> says: mail your public SSH key, the user name you
   would like and a word about the package. Then `git clone` wip into `/usr/pkgsrc/wip`.
2. On NetBSD, as root, with the pkgsrc tree of the quarter `pkgin` installs from in
   `/usr/pkgsrc` (so the dependencies come as packages, not built): set `DISTNAME` in
   `packaging/pkgsrc/bragd/Makefile` to `bragd-X.Y.Z`, then

   ```sh
   pkgin -y install rust pkgconf digest pkglint gcc12 webkit-gtk41 librsvg libsoup3 gtk3+
   cp -R packaging/pkgsrc/bragd /usr/pkgsrc/wip/
   cd /usr/pkgsrc/wip/bragd
   rm -f cargo-depends.mk distinfo && touch cargo-depends.mk
   make makesum && make extract
   make print-cargo-depends > cargo-depends.mk && make makesum && make clean
   make package install && bragd-gui --version
   pkglint -Wall
   ```

3. Commit `Makefile`, `cargo-depends.mk` and `distinfo` back here in a pull request.
4. In wip: add `SUBDIR+=	bragd` to `wip/Makefile`, in order, write `COMMIT_MSG` in the package
   (`bragd: add version X.Y.Z`, then the first line of `DESCR`; pkglint asks for it), and commit
   and push.
5. Later a pkgsrc developer may move it to `games/bragd`; ask on pkgsrc-users@NetBSD.org.

### OpenBSD: games/bragd

1. On OpenBSD 7.9 or -current, as root, with the ports tree in `/usr/ports`: set `GH_TAGNAME` in
   `packaging/openbsd/games/bragd/Makefile` to `vX.Y.Z`, then

   ```sh
   pkg_add rust cargo-generate-vendor
   mkdir -p /usr/ports/mystuff/games && cp -R packaging/openbsd/games/bragd /usr/ports/mystuff/games/
   cd /usr/ports/mystuff/games/bragd
   rm -f distinfo && : > crates.inc
   make makesum
   make modcargo-gen-crates | grep '^MODCARGO' > crates.inc && make makesum && make clean
   make modcargo-gen-crates-licenses | grep '^MODCARGO' > crates.inc.new && mv crates.inc.new crates.inc
   make makesum && make clean
   make package && make port-lib-depends-check     # add what it names to WANTLIB
   make update-plist && /usr/ports/infrastructure/bin/portcheck
   pkg_add -D unsigned /usr/ports/packages/amd64/all/bragd-X.Y.Z.tgz && bragd-gui --version
   ```

2. Commit `Makefile`, `crates.inc`, `distinfo` and `pkg/` back here in a pull request.
3. Fork <https://github.com/jasperla/openbsd-wip>, add `games/bragd`, and open a pull request with
   what it is, how you tested it, and that you are upstream. Keep `GH_TAGNAME`: the update check
   reads it. Say why the port keeps the SQLite of `libsqlite3-sys` (its `post-patch`): Bragd's
   Libraries use FTS5, and the crate's bindings are for that copy.
4. Once it builds cleanly there, mail ports@openbsd.org with the subject `NEW: games/bragd`, the
   `DESCR`, the homepage and how you tested it, with the port as a tarball
   (`tar czf bragd.tgz games/bragd` in openbsd-wip). A developer who gives an OK imports it.

### AUR: bragd and bragd-bin

1. Have an account at <https://aur.archlinux.org>, with an SSH key made for it
   (`ssh-keygen -t ed25519 -f ~/.ssh/aur -C bragd-aur`) under *My Account → SSH Public Key*.
2. On Arch, in a clone of this repository:

   ```sh
   for p in bragd bragd-bin; do
     git clone "ssh://aur@aur.archlinux.org/$p.git" "../aur-$p"
     cp "packaging/aur/$p/PKGBUILD" "../aur-$p/"
     (cd "../aur-$p" &&
       sed -i 's/^pkgver=.*/pkgver=X.Y.Z/' PKGBUILD &&
       updpkgsums && makepkg -sf && namcap PKGBUILD ./*.pkg.tar.zst &&
       makepkg --printsrcinfo > .SRCINFO &&
       git add PKGBUILD .SRCINFO && git commit -m "Bragd X.Y.Z" && git push)
   done
   ```

3. Commit the PKGBUILDs with their version and sums back here in a pull request.

Each was drafted with an AI assistant. Read every line until you could have written it, build it
yourself, and say so where the project's rules on the day ask for it (NetBSD presumes such code
tainted unless its rules say otherwise).

## Checking a release

`release-assets.sh` lists every file a release carries, from `release.yml`'s matrices. A new build
target goes into both; the `verify` job refuses to publish a draft that does not match the list
exactly. When a Release run ends, `release-check.yml` checks the published release: the files
against the list and `SHA256SUMS`, the `.deb` installed with apt and started on x64 and arm64, the
`.dmg` mounted on both Macs, the NSIS installer run silently on both Windows machines, the
cask's version, and the WinGet pull request within its week.

No job that builds holds a token that can write: a dependency's build script or install script
runs on the same machine as every later step of its job. `boms` and `desktop` build read-only and
hand their files on as artifacts; `upload`, which builds nothing, is the one job that writes them
to the draft. `tools/workflow-shell-check.py` fails any workflow job that builds with a write
permission or any secret but the read-only `GITHUB_TOKEN`. A job that builds a container image (docker, podman, buildah)
may not even reach a read-only token: no secret, no `github.token` and no registry login. The
engine images (`images.yml`) build into an OCI archive, and a `push` job copies it to ghcr.io with
skopeo.

A job that failed on GitHub's side (a runner lost, an upload refused) is run again with
`gh run rerun <run id> --failed`. When it failed before `upload` finished, `discard` deleted the
run's draft, and `upload` makes it again (`release-draft.sh`, which leaves another run's draft
alone). When `verify`, `publish` or `rehearse` failed, `discard` keeps the draft, unpublished, so
the rerun checks it again; a cancelled run's draft is always deleted. A draft kept and never
rerun is replaced by the next run started by hand. A failed rehearsal keeps its
`rehearsal/vX.Y.Z` branch for the same reason; the next rehearsal replaces it, and publishing that
version deletes it.

`retry.sh` runs a command again on a passing fault on the far side (an HTTP 5xx or 429, a reset
connection): five tries, a longer wait each time. `pkg-retry.sh` does the same for Flathub's
downloads, on any failure.

## Secrets

**RELEASE_PR_TOKEN:** a fine-grained token for `mwo-dk/bragd` with *Contents* and *Pull requests*
read and write: `gh secret set RELEASE_PR_TOKEN -R mwo-dk/bragd`. A pull request made with
`GITHUB_TOKEN` starts no checks, so it could never merge.

**TAP_TOKEN:** a fine-grained token limited to `mwo-dk/homebrew-bragd`, with *Contents* read and
write: `gh secret set TAP_TOKEN -R mwo-dk/bragd`.

**WINGET_TOKEN:** a classic token with `public_repo`, from the account that owns the fork
`mwo-dk/winget-pkgs`: `gh secret set WINGET_TOKEN -R mwo-dk/bragd`. Komac, a downloaded program
(pinned by its SHA-256), holds it while it runs, and `public_repo` writes to every public
repository of that account, this one included. Make it on a bot account of its own that owns only
the fork, so a leak cannot reach `mwo-dk/bragd`.

**APPLE_CERTIFICATE**, **APPLE_CERTIFICATE_PASSWORD**, **APPLE_ID**, **APPLE_PASSWORD**,
**APPLE_TEAM_ID** (optional): Developer ID signing and notarisation of the `.dmg`, in the `sign-macos` job,
which builds nothing: `desktop` builds unsigned and never sees them. Without them the app is
ad-hoc signed.

## Not yet

- **nixpkgs `bragd`**: the flake is ready; a nixpkgs package is submitted by hand once the app
  has a release.
