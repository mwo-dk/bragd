# Engine images

Each folder here, `packaging/images/<engine>`, is one of Bragd's sealed engine images.
`.github/workflows/images.yml` builds it for amd64 and arm64, with no token that can write, and a
separate job that builds nothing pushes it to `ghcr.io/mwo-dk/bragd-<engine>`, tagged `latest`
and its version, from master, and again every Saturday. `python3 tools/images-pin.py` then sets Bragd's pins (`PIN_*` in
`crates/bragd-engines/src/known.rs`) and download sizes to what the version tags hold.

A folder holds:

| File | What |
|---|---|
| `Dockerfile` | The engine built from its released source, checked by its digest, with any evaluation network it needs downloaded and checked by its full digest before the build, which runs as `RUN --network=none` so a network a newer version names fails the build instead of being fetched unchecked (`tools/workflow-shell-check.py` fails a Stockfish-style `make build` without either), alone in an otherwise empty image: no shell, no package manager. Every `FROM` is pinned as `name:tag@sha256:…` (`tools/images-pin.py` moves the pins on). Its `org.opencontainers.image.version` label is the engine's `tag` in `known.rs` (a test checks), and the image is pushed under it. |
| `check.sh` (optional, executable) | Given the image's name, talks the engine's protocol to it (UCI, UCCI, USI, GTP or Hub) the way Bragd runs it: `--network=none --read-only --tmpfs /tmp --cap-drop=ALL --security-opt no-new-privileges`. Fails when the engine does not answer. |

The image's licence, and the source it was built from, go into `org.opencontainers.image.*` labels
and into `tools/bom/README.md`.

After a master build, the same workflow deletes old untagged versions on ghcr.io with
`tools/ghcr-prune.py`. It keeps every tagged version, every digest pinned in
`crates/bragd-engines/src/known.rs` on master and in the newest 3 release tags, the newest 5
untagged images, and the per-platform manifests of each image it keeps: GHCR lists those as
untagged versions of their own. `python3 tools/ghcr-prune.py --self-test` checks the plan against
`tools/fixtures/ghcr-prune/`.
