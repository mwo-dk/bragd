#!/usr/bin/env bash
# The files every release carries: what release.yml's build jobs make, matrix entry by matrix
# entry. Before publishing, release.yml's `verify` job checks the draft against this list, and
# release-check.yml checks the published release: a file missing or one too many fails both, so
# a new matrix entry needs its line here.
#
#   packaging/release-assets.sh v1.2.0          the list
#   packaging/release-assets.sh v1.2.0 <dir>    check the downloads in <dir>: exactly the list
#                                               (and SHA256SUMS, when there), each .sha256 and
#                                               SHA256SUMS matching, SHA256SUMS naming every file
set -euo pipefail
export LC_ALL=C
tag="$1" v="${1#v}"
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "::error::Not a release tag: $tag"; exit 1; }
# The BSD systems: bsd.yml's matrix is the one list, read here before the cd below.
bsd=$(sed -n 's/.*target: \(x86_64-unknown-[a-z]*\).*/\1/p' "$(dirname "$0")/../.github/workflows/bsd.yml")
[ -n "$bsd" ] || { echo "::error::No BSD systems in .github/workflows/bsd.yml's matrix"; exit 1; }

with_sum() { for f in "$@"; do echo "$f" "$f.sha256"; done; }

expected() {
  # desktop: `tauri build`, one line per matrix entry, each installer with its .sha256 (verify
  # writes those). The .msi carries WiX culture en-US: Tauri's
  # WiX bundler knows no en-GB. Bragd itself still speaks British English.
  with_sum "Bragd_${v}_amd64.deb" "Bragd_${v}_amd64.AppImage" "Bragd-${v}-1.x86_64.rpm"      # ubuntu-22.04
  with_sum "Bragd_${v}_arm64.deb" "Bragd_${v}_aarch64.AppImage" "Bragd-${v}-1.aarch64.rpm"   # ubuntu-22.04-arm
  with_sum "Bragd_${v}_aarch64.dmg" "Bragd_${v}_aarch64.app.tar.gz"                          # macOS, aarch64
  with_sum "Bragd_${v}_x64.dmg" "Bragd_${v}_x64.app.tar.gz"                                  # macOS, x86_64
  with_sum "Bragd_${v}_x64-setup.exe" "Bragd_${v}_x64_en-US.msi"                             # windows-latest
  with_sum "Bragd_${v}_arm64-setup.exe" "Bragd_${v}_arm64_en-US.msi"                         # windows-11-arm
  # flatpak: the bundle the Flatpak workflow built in the same run
  with_sum "Bragd_${v}_x86_64.flatpak"
  # bsd: packaging/bsd/pack.sh, one archive per system in bsd.yml's matrix, each with its .sha256
  for t in $bsd; do
    with_sum "bragd-desktop-$tag-$t.tar.gz"
  done
  # boms: the bills of materials, the notices, and the built frontend the ports build from
  echo "bragd-$v.sbom.cdx.json" "bragd-$v.cbom.cdx.json" THIRD-PARTY-NOTICES.md
  with_sum "bragd-frontend-$tag.tar.gz"
}
list() { expected | tr ' ' '\n' | sort; }

if [ $# -lt 2 ]; then list; exit 0; fi

cd "$2"
bad=0
fail() { echo "::error title=$tag is not complete::$*"; bad=1; }
# shellcheck disable=SC2010 # release file names are plain: no spaces, no newlines
have=$(ls -A | grep -vx SHA256SUMS | sort)
missing=$(comm -23 <(list) <(printf '%s\n' "$have") | xargs)
extra=$(comm -13 <(list) <(printf '%s\n' "$have") | xargs)
[ -z "$missing" ] || fail "missing: $missing"
[ -z "$extra" ] || fail "not expected: $extra"
for s in *.sha256; do
  [ -f "$s" ] || continue
  f="${s%.sha256}"
  [ -f "$f" ] || continue
  [ "$(awk '{print $1; exit}' "$s")" = "$(sha256sum "$f" | awk '{print $1}')" ] || fail "$s does not match $f"
done
for f in $have; do [ -s "$f" ] || fail "$f is empty"; done
if [ -f SHA256SUMS ]; then
  sha256sum --quiet -c SHA256SUMS || fail "SHA256SUMS does not match the files"
  unlisted=$(comm -23 <(printf '%s\n' "$have") <(awk '{sub(/^\*/, "", $2); print $2}' SHA256SUMS | sort) | xargs)
  [ -z "$unlisted" ] || fail "not in SHA256SUMS: $unlisted"
fi
[ "$bad" = 0 ] && echo "$tag: all $(list | wc -l) files, their checksums match."
exit "$bad"
