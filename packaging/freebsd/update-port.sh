#!/bin/sh
# Bring games/bragd to the release $1 (vX.Y.Z), in a FreeBSD machine with git and portlint:
# regenerate distinfo and Makefile.crates, build and check the package, install it and start it,
# copy the port back here, and write out/port.diff against the port as it is in the ports tree
# (all new until it is there).
#
#   sh packaging/freebsd/update-port.sh v1.0.0
#
# Before a tag exists, test it with a folder holding bragd-X.Y.Z.tar.gz (`git archive
# --prefix=bragd-X.Y.Z/`) and bragd-frontend-vX.Y.Z.tar.gz as $2: they stand in for the downloads.
set -eu
v="${1#v}"
local_dist="${2:-}"
here=$(cd "$(dirname "$0")" && pwd)
out="$here/out"
mkdir -p "$out"

# The quarterly ports tree: with main, USES=cargo can want a newer lang/rust than the packages
# have for days after each Rust release, and builds Rust from source. The diff is made against
# main, where a port is submitted.
if [ ! -d /usr/ports/Mk ]; then
  branch="$(date +%Y)Q$(( ($(date +%m | sed 's/^0//') - 1) / 3 + 1 ))"
  git clone -q --depth 1 -b "$branch" https://git.FreeBSD.org/ports.git /usr/ports ||
    git clone -q --depth 1 https://git.FreeBSD.org/ports.git /usr/ports
fi
git -C /usr/ports fetch -q --depth 1 origin +main:refs/remotes/origin/main
port=/usr/ports/games/bragd
rm -rf "$port"
cp -R "$here/games/bragd" "$port"
cd "$port"
sed -i '' "s/^DISTVERSION=.*/DISTVERSION=	$v/" Makefile
rm -f Makefile.crates distinfo
if [ -n "$local_dist" ]; then
  d=$(make -V DISTDIR)
  mkdir -p "$d"
  cp "$local_dist/bragd-$v.tar.gz" "$d/mwo-dk-bragd-v${v}_GH0.tar.gz"
  cp "$local_dist/bragd-frontend-v$v.tar.gz" "$d/"
fi
make makesum BATCH=yes
make cargo-crates BATCH=yes | sed -n '/^CARGO_CRATES=/,$p' >Makefile.crates
make makesum BATCH=yes
make install-missing-packages BATCH=yes
make clean BATCH=yes
make stage check-plist package BATCH=yes
pkgfile=$(make -V WRKDIR)/pkg/$(make -V PKGNAME).pkg
cp "$pkgfile" "$out/"
make clean BATCH=yes
# The package installs and starts.
pkg add -f "$out/${pkgfile##*/}"
/usr/local/bin/bragd-gui --version
pkg delete -y bragd
git -C /usr/ports add games/bragd
portlint -AC

cp Makefile Makefile.crates distinfo "$here/games/bragd/"
git -C /usr/ports diff --staged origin/main -- games/bragd >"$out/port.diff"
# A new port is also listed in its category, in order, against main's list.
git -C /usr/ports show origin/main:games/Makefile >"$out/Makefile.main"
if ! grep -q '^    SUBDIR += bragd$' "$out/Makefile.main"; then
  awk '!done && /^    SUBDIR \+= / && $3 > "bragd" { print "    SUBDIR += bragd"; done = 1 } 1' \
    "$out/Makefile.main" >"$out/Makefile.new"
  diff -u --label a/games/Makefile --label b/games/Makefile "$out/Makefile.main" "$out/Makefile.new" \
    >>"$out/port.diff" || true
fi
rm -f "$out/Makefile.main" "$out/Makefile.new"
echo "games/bragd $v: built and checked; the diff is in $out/port.diff"
