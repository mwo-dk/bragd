# OpenBSD port

[`games/bragd/`](games/bragd/) is laid out as in [openbsd-wip](https://github.com/jasperla/openbsd-wip)
and the ports tree. It builds the window and the Helper with `MODULES = devel/cargo` from the
GitHub tag, with the system's WebKitGTK 4.1 (`www/webkitgtk4`, whose default flavour is 4.1),
GTK 3, libsoup 3 and librsvg. The built frontend comes from the release's
`bragd-frontend-vX.Y.Z.tar.gz`: npm cannot fetch during the build.

| File | What |
|---|---|
| `games/bragd/Makefile` | The port |
| `games/bragd/pkg/DESCR`, `games/bragd/pkg/PLIST` | Description and the installed files |
| `games/bragd/crates.inc`, `games/bragd/distinfo` | The crates of the release's `Cargo.lock` with their licences, and every file's checksums. Written for a release (below); not here before Bragd's first release |

The OpenBSD desktop archive (`bragd-desktop-vX.Y.Z-x86_64-unknown-openbsd.tar.gz`) is built by
`.github/workflows/bsd.yml`; this port is for the ports tree.

## Updating and submitting

By hand, by the owner, once Bragd has a release: [the steps](../README.md#openbsd-gamesbragd), which also
say what the release must carry.
