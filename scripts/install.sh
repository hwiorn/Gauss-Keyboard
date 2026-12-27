#!/bin/bash
set -euo pipefail
umask 077
here=$(cd -- "$(dirname -- "$0")" && pwd)
source_dir="$here"
if [[ ! -x "$here/gauss-keyboard" ]]; then
    source_dir="$here/../target/release"
fi
binary="${GAUSS_BINARY:-$source_dir/gauss-keyboard}"
[[ -f "$binary" && -x "$binary" ]] || { echo "Missing release binary" >&2; exit 1; }
prefix="${HOME:?}/.local"
link="$prefix/bin/gauss-keyboard"
dir="$prefix/share/gauss-keyboard/standalone"
apps="$prefix/share/applications"
desktop="$apps/io.github.hwiorn.GaussKeyboard.desktop"
help=$("$binary" --help)
gui=false
if grep -Fxq 'gui: enabled' <<< "$help"; then
    gui=true
    [[ "$link" =~ ^/[-a-zA-Z0-9_./[:blank:]]+$ ]] || { echo "Unsafe desktop path" >&2; exit 1; }
    mkdir -p "$apps"
    [[ ! -e "$desktop" && ! -L "$desktop" ]] || { echo "Desktop entry already exists" >&2; exit 1; }
fi
mkdir -p "$prefix/bin" "$prefix/share/gauss-keyboard"
if [[ -e "$link" || -L "$link" || -e "$dir" || -L "$dir" ]]; then
    echo "Refusing to overwrite an existing installation" >&2
    exit 1
fi
mkdir "$dir"
rollback() {
    if [[ -L "$link" && "$(readlink "$link")" == "$dir/gauss-keyboard" ]]; then rm "$link"; fi
    rm -f "$dir/LICENSE-APACHE" "$dir/NOTICE-GAUSS" "$dir/LICENSE" "$dir/THIRD_PARTY_NOTICES" "$dir/desktop" "$dir/desktop.sha256" "$dir/gauss-keyboard" "$dir/sha256"
    rmdir "$dir"
}
trap rollback EXIT
install -m 755 "$binary" "$dir/gauss-keyboard"
if [[ -f "$here/THIRD_PARTY_NOTICES" ]]; then
    cp "$here/LICENSE-APACHE" "$here/NOTICE-GAUSS" "$here/LICENSE" "$here/THIRD_PARTY_NOTICES" "$dir/"
else
    cp "$here/../vendor/gpui_platform_linux/"{LICENSE-APACHE,NOTICE-GAUSS} "$here/../LICENSE" "$here/../packaging/THIRD_PARTY_NOTICES" "$dir/"
fi
(cd "$dir" && sha256sum gauss-keyboard LICENSE THIRD_PARTY_NOTICES LICENSE-APACHE NOTICE-GAUSS > sha256)
ln -sT "$dir/gauss-keyboard" "$link"
if "$gui"; then
    if [[ -f "$here/io.github.hwiorn.GaussKeyboard.desktop" ]]; then
        template="$here/io.github.hwiorn.GaussKeyboard.desktop"
    else
        template="$here/../packaging/io.github.hwiorn.GaussKeyboard.desktop"
    fi
    sed "s|^Exec=.*|Exec=\"$link\" --keyboard|" "$template" > "$dir/desktop"
    (cd "$dir" && sha256sum desktop > desktop.sha256)
    ln -sT "$dir/desktop" "$desktop"
fi
trap - EXIT
