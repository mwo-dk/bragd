# pkgsrc package

[`bragd/`](bragd/) is a package for `wip/bragd` in [pkgsrc-wip](https://pkgsrc.org/wip/). pkgsrc
builds on NetBSD and other systems; this package builds the window and the Helper with
`lang/rust/cargo.mk` from the GitHub tag, with pkgsrc's WebKitGTK 4.1, GTK 3, libsoup 3 and
librsvg. The built frontend comes from the release's `bragd-frontend-vX.Y.Z.tar.gz`: npm cannot
fetch during the build.

| File | What |
|---|---|
| `bragd/Makefile` | The recipe |
| `bragd/DESCR`, `bragd/PLIST` | Description and the installed files |
| `bragd/cargo-depends.mk`, `bragd/distinfo` | The crates of the release's `Cargo.lock` and every file's checksums. Written for a release (below); not here before Bragd's first release |

The NetBSD desktop archive (`bragd-desktop-vX.Y.Z-x86_64-unknown-netbsd.tar.gz`) is built by
`.github/workflows/bsd.yml`; this package is for pkgsrc.

## Updating and submitting

By hand, by the owner, once Bragd has a release: [the steps](../README.md#pkgsrc-wipbragd), which also
say what the release must carry.
