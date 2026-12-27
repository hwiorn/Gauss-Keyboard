#!/bin/bash
set -euo pipefail
umask 077
[[ $# == 0 || ( $# == 1 && $1 == --upgrade ) ]] || exit 2
here=$(cd -- "$(dirname -- "$0")" && pwd)
if [[ -f "$here/THIRD_PARTY_NOTICES" ]]; then
    data=$here
    channel=standalone
    binary="$here/gauss-keyboard"
else
    data=$here/../packaging
    channel=source
    binary="${GAUSS_BINARY:-$here/../target/release/gauss-keyboard}"
fi
[[ -f "$binary" && -x "$binary" ]] || { echo "Missing release binary" >&2; exit 1; }
prefix="${HOME:?}/.local"
link="$prefix/bin/gauss-keyboard"
dir="$prefix/share/gauss-keyboard/standalone"
apps="$prefix/share/applications"
desktop="$apps/io.github.hwiorn.GaussKeyboard.desktop"
help=$("$binary" --help)
helper="$prefix/bin/gauss-kde"
if [[ $# == 1 ]]; then
    "$here/uninstall.sh" --verify
    [[ -f "$dir/channel" && "$(cat "$dir/channel")" == "$channel" ]] ||
        { echo "Reinstall to change installation channel" >&2; exit 1; }
    if [[ -e "$dir/desktop" ]]; then
        grep -Fxq 'gui: enabled' <<< "$help" || exit 1
    elif grep -Fxq 'gui: enabled' <<< "$help"; then
        echo "Reinstall to change GUI capabilities" >&2; exit 1
    fi
else
    for path in "$link" "$helper" "$dir"; do
        [[ ! -e "$path" && ! -L "$path" ]] || { echo "Refusing to overwrite $path" >&2; exit 1; }
    done
fi
mkdir -p "$prefix/bin" "$prefix/share/gauss-keyboard"
stage=$(mktemp -d "$dir.new.XXXXXXXX")
backup="$stage.old"
links=()
cleanup() {
    for path in "${links[@]}"; do rm -- "$path"; done
    if [[ -d "$backup" && ! -d "$dir" ]]; then mv -T "$backup" "$dir"; fi
    rm -rf -- "$stage"
}
trap cleanup EXIT
install -m 755 "$binary" "$stage/gauss-keyboard"
install -m 755 "$data/gauss-kde" "$stage/gauss-kde"
printf '%s\n' "$channel" > "$stage/channel"
cp "$data/THIRD_PARTY_NOTICES" "$stage/"
if [[ "$channel" == standalone ]]; then
    install -m 755 "$data/gauss-update" "$stage/gauss-update"
    cp "$here/"{LICENSE-APACHE,NOTICE-GAUSS,LICENSE} "$stage/"
else
    cp "$here/../vendor/gpui_platform_linux/"{LICENSE-APACHE,NOTICE-GAUSS} "$here/../LICENSE" "$stage/"
fi
(cd "$stage" && sha256sum gauss-keyboard LICENSE THIRD_PARTY_NOTICES LICENSE-APACHE NOTICE-GAUSS channel gauss-kde > sha256)
if [[ "$channel" == standalone ]]; then
    (cd "$stage" && sha256sum gauss-update >> sha256)
    if [[ $# == 0 || ! -f "$dir/gauss-update" ]]; then
        ln -sT "$dir/gauss-update" "$prefix/bin/gauss-update"
        links+=("$prefix/bin/gauss-update")
    fi
fi
if grep -Fxq 'gui: enabled' <<< "$help"; then
    [[ "$link" =~ ^/[-a-zA-Z0-9_./[:blank:]]+$ ]] || { echo "Unsafe desktop path" >&2; exit 1; }
    mkdir -p "$apps"
    sed "s|^Exec=.*|Exec=\"$link\" --keyboard|" "$data/io.github.hwiorn.GaussKeyboard.desktop" > "$stage/desktop"
    (cd "$stage" && sha256sum desktop > desktop.sha256)
    if [[ $# == 0 ]]; then
        ln -sT "$dir/desktop" "$desktop"
        links+=("$desktop")
    fi
fi
if [[ $# == 0 ]]; then
    ln -sT "$dir/gauss-keyboard" "$link"
    links+=("$link")
    ln -sT "$dir/gauss-kde" "$helper"
    links+=("$helper")
else
    mv -T "$dir" "$backup"
fi
mv -T "$stage" "$dir"
trap - EXIT
if [[ -d "$backup" ]]; then rm -rf -- "$backup"; fi
