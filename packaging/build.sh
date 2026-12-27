#!/bin/bash
# Native Linux only. Build in an isolated tree; do not register or install packages.
set -euo pipefail
out=$(realpath -m "${1:?output directory required}")
formats=${2:-all}
case "$formats" in deb|all) ;; *) echo "Expected deb or all" >&2; exit 2;; esac
arch=$(uname -m)
case "$arch" in
    x86_64) debarch=amd64 ;;
    aarch64) debarch=arm64 ;;
    *) echo "Unsupported architecture: $arch" >&2; exit 1 ;;
esac
binary=target/release/gauss-keyboard
version=$("$binary" --version)
version=${version#gauss-keyboard }
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected numeric executable version" >&2; exit 1; }
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$out"
name=gauss-keyboard-linux-$arch
tar -czf "$out/$name.tar.gz" LICENSE -C scripts install.sh uninstall.sh -C ../target/release gauss-keyboard
deb="$stage/deb"
install -Dm755 "$binary" "$deb/usr/bin/gauss-keyboard"
install -Dm644 LICENSE "$deb/usr/share/doc/gauss-keyboard/copyright"
mkdir -p "$deb/DEBIAN" "$stage/debian"
touch "$stage/debian/control"
depends=$(cd "$stage" && dpkg-shlibdeps -O -e"$deb/usr/bin/gauss-keyboard" | sed -n 's/^shlibs:Depends=//p')
[[ -n "$depends" ]] || { echo "Missing ELF dependencies" >&2; exit 1; }
cat > "$deb/DEBIAN/control" <<EOF
Package: gauss-keyboard
Version: $version
Section: utils
Priority: optional
Architecture: $debarch
Maintainer: Gauss Keyboard contributors <hwiorn@users.noreply.github.com>
Depends: $depends
Description: Gauss Keyboard for Linux
EOF
dpkg-deb --root-owner-group --build "$deb" "$out/$name.deb"
artifacts=("$name.tar.gz" "$name.deb")
if [[ "$formats" == all ]]; then
    mkdir -p "$stage/SOURCES"
    cp "$binary" LICENSE "$stage/SOURCES/"
    rpmbuild -bb --define "_topdir $stage" --define "gauss_version $version" packaging/gauss.spec
    cp "$stage/RPMS/$arch/gauss-keyboard-$version-1.$arch.rpm" "$out/$name.rpm"
    artifacts+=("$name.rpm")
fi
cd "$out"
for artifact in "${artifacts[@]}"; do
    sha256sum "$artifact" > "$artifact.sha256"
    sha256sum -c "$artifact.sha256"
done
