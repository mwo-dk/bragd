# AUR packages

Not on the AUR yet: publishing needs an AUR account and its SSH key, which only the owner can
set up. Until then, on Arch, clone the repository and run `makepkg -si` in one of these folders,
once the release `pkgver` names is published.

| Package | What |
|---|---|
| [`bragd`](bragd/PKGBUILD) | Builds the window and the Helper from the tagged source, with npm and cargo |
| [`bragd-bin`](bragd-bin/PKGBUILD) | The release's `.deb` for x64 or arm64, unpacked |

`pkgver` is the release the PKGBUILDs build, and the checksums are `SKIP` until a release is
published: at a release the owner sets `pkgver` and runs `updpkgsums`
([the steps](../README.md#aur-bragd-and-bragd-bin)).

Arch's `webkit2gtk-4.1` is built without WebRTC, so Calls are off with these packages: Bragd
says so once.
