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
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
binary="$stage/gauss-keyboard"
cp "${GAUSS_BINARY:-target/release/gauss-keyboard}" "$binary"
help=$("$binary" --help)
gui=0
if grep -Fxq 'gui: enabled' <<< "$help"; then gui=1; fi
if [[ "${GAUSS_REQUIRE_GUI:-0}" == 1 && "$gui" != 1 ]]; then
    echo "Release requires a GUI-enabled binary" >&2
    exit 1
fi
desktop=io.github.hwiorn.GaussKeyboard.desktop
version=$("$binary" --version)
version=${version#gauss-keyboard }
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected numeric executable version" >&2; exit 1; }
mkdir -p "$out"
name=gauss-keyboard-linux-$arch
mkdir "$stage/portable"
cp "$binary" "$stage/portable/gauss-keyboard"
cp LICENSE vendor/gpui_platform_linux/{LICENSE-APACHE,NOTICE-GAUSS} packaging/THIRD_PARTY_NOTICES scripts/install.sh scripts/uninstall.sh packaging/gauss-kde packaging/gauss-update "packaging/$desktop" "$stage/portable/"
python3 -I packaging/lexicon-notices.py > "$stage/portable/LEXICON_NOTICES"
if [[ "${GAUSS_REQUIRE_GUI:-0}" == 1 ]]; then
    for tool in gauss-asr gauss-vad; do
        source="tools/$tool/target/release/$tool"
        if [[ "$tool" == gauss-asr ]]; then source="${GAUSS_ASR_BINARY:-$source}"
        else source="${GAUSS_VAD_BINARY:-$source}"; fi
        [[ -x "$source" && -s "tools/$tool/THIRD_PARTY_NOTICES" ]]
        install -m 755 "$source" "$stage/portable/$tool"
        install -m 644 "tools/$tool/THIRD_PARTY_NOTICES" "$stage/portable/$tool.NOTICES"
    done
fi
tar -czf "$out/$name.tar.gz" -C "$stage/portable" .
(( $(stat -c %s "$out/$name.tar.gz") <= 200 * 1024 * 1024 ))
(( $(du -sb "$stage/portable" | cut -f1) <= 512 * 1024 * 1024 ))
deb="$stage/deb"
install -Dm755 "$binary" "$deb/usr/bin/gauss-keyboard"
install -Dm644 LICENSE "$deb/usr/share/doc/gauss-keyboard/copyright"
install -m644 "$stage/portable/LEXICON_NOTICES" "$deb/usr/share/doc/gauss-keyboard/"
echo "Embedded data: see LEXICON_NOTICES for licenses, credits and source hashes." >> "$deb/usr/share/doc/gauss-keyboard/copyright"
cat packaging/THIRD_PARTY_NOTICES >> "$deb/usr/share/doc/gauss-keyboard/copyright"
install -m644 vendor/gpui_platform_linux/{LICENSE-APACHE,NOTICE-GAUSS} "$deb/usr/share/doc/gauss-keyboard/"
mkdir -p "$deb/DEBIAN" "$stage/debian"
touch "$stage/debian/control"
depends=$(cd "$stage" && dpkg-shlibdeps -O -e"$deb/usr/bin/gauss-keyboard" | sed -n 's/^shlibs:Depends=//p')
[[ -n "$depends" ]] || { echo "Missing ELF dependencies" >&2; exit 1; }
if [[ "$gui" == 1 ]]; then
    install -Dm644 "packaging/$desktop" "$deb/usr/share/applications/$desktop"
    install -Dm755 packaging/gauss-kde "$deb/usr/bin/gauss-kde"
    depends+=", libwayland-client0, libvulkan1, libegl1"
fi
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
    cp "$binary" "$stage/SOURCES/gauss-keyboard"
    cp "$stage/portable/LEXICON_NOTICES" packaging/gauss-kde "$stage/SOURCES/"
    cp LICENSE vendor/gpui_platform_linux/{LICENSE-APACHE,NOTICE-GAUSS} packaging/THIRD_PARTY_NOTICES "packaging/$desktop" "$stage/SOURCES/"
    rpmbuild -bb --define "gauss_gui $gui" --define "_topdir $stage" --define "gauss_version $version" packaging/gauss.spec
    cp "$stage/RPMS/$arch/gauss-keyboard-$version-1.$arch.rpm" "$out/$name.rpm"
    artifacts+=("$name.rpm")
fi
cd "$out"
for artifact in "${artifacts[@]}"; do
    sha256sum "$artifact" > "$artifact.sha256"
    sha256sum -c "$artifact.sha256"
done
