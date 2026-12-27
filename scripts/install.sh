#!/bin/bash
set -euo pipefail
umask 077
[[ $# == 0 || ( $# == 1 && $1 == --upgrade ) ]] || exit 2
here=$(cd -- "$(dirname -- "$0")" && pwd)
if [[ -f "$here/THIRD_PARTY_NOTICES" ]]; then
    data=$here
    channel=standalone
    binary="$here/gauss-keyboard"
    # This digest is passed by the trusted external bootstrap after attestation.
    [[ "${GAUSS_VERIFIED_SHA256:-}" =~ ^[a-f0-9]{64}$ &&
       "$(sha256sum < "$binary")" == "$GAUSS_VERIFIED_SHA256  -" ]] ||
        { echo "Use a trusted checkout: packaging/gauss-update bootstrap vX.Y.Z --confirm" >&2; exit 1; }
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
links=()
cleanup() {
    for path in "${links[@]}"; do rm -- "$path"; done
    rm -rf -- "$stage"
}
trap cleanup EXIT
install -m 755 "$binary" "$stage/gauss-keyboard"
install -m 755 "$data/gauss-kde" "$stage/gauss-kde"
printf '%s\n' "$channel" > "$stage/channel"
cp "$data/THIRD_PARTY_NOTICES" "$stage/"
if [[ "$channel" == standalone ]]; then
    install -m 755 "$data/gauss-update" "$stage/gauss-update"
    for tool in gauss-asr gauss-vad; do
        install -m 755 "$data/$tool" "$stage/$tool"
        install -m 644 "$data/$tool.NOTICES" "$stage/$tool.NOTICES"
    done
    cp "$here/LEXICON_NOTICES" "$stage/"
    cp "$here/"{LICENSE-APACHE,NOTICE-GAUSS,LICENSE} "$stage/"
else
    python3 -I "$data/lexicon-notices.py" > "$stage/LEXICON_NOTICES"
    cp "$here/../vendor/gpui_platform_linux/"{LICENSE-APACHE,NOTICE-GAUSS} "$here/../LICENSE" "$stage/"
fi
(cd "$stage" && sha256sum gauss-keyboard LICENSE THIRD_PARTY_NOTICES LICENSE-APACHE NOTICE-GAUSS channel gauss-kde LEXICON_NOTICES > sha256)
if [[ "$channel" == standalone ]]; then
    (cd "$stage" && sha256sum gauss-update gauss-asr gauss-asr.NOTICES gauss-vad gauss-vad.NOTICES >> sha256)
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
    mv -T "$stage" "$dir"
else
    # Linux RENAME_EXCHANGE: no interval without a live target. If interrupted
    # immediately after activation the old tree remains at standalone.new.*.
    python3 -I - "$stage" "$dir" <<'PY'
import ctypes
import os
import sys
libc = ctypes.CDLL(None, use_errno=True)
if libc.renameat2(-100, os.fsencode(sys.argv[1]), -100, os.fsencode(sys.argv[2]), 2):
    error = ctypes.get_errno()
    raise OSError(error, os.strerror(error))
PY
fi
trap - EXIT
if [[ $# == 1 ]]; then rm -rf -- "$stage"; fi
