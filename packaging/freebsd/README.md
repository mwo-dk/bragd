# FreeBSD port

`games/bragd` builds the window and the Helper with `USES=cargo` from the GitHub tag, and installs
`bin/bragd-gui`, `bin/bragd-helper`, the menu entry and its icon. The built frontend comes from
the release's `bragd-frontend-vX.Y.Z.tar.gz`: npm cannot fetch during a ports build.

| File | What |
|---|---|
| `games/bragd/Makefile` | The port |
| `games/bragd/pkg-descr` | Its description |
| `update-port.sh` | Brings the port to a release in a FreeBSD machine: `distinfo`, `Makefile.crates`, a built and checked package, and `out/port.diff` |

`Makefile.crates` and `distinfo` are written by `update-port.sh` for a release; until Bragd's
first release there is nothing to sum, so they are not here yet.

The desktop archive for FreeBSD (`bragd-desktop-vX.Y.Z-x86_64-unknown-freebsd.tar.gz`) is built by
`.github/workflows/bsd.yml`; this port is for the ports tree.

## Updating and submitting

By hand, by the owner, once Bragd has a release: [the steps](../README.md#freebsd-gamesbragd), which also
say what the release must carry.
