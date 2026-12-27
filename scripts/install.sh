#!/bin/bash
set -euo pipefail
umask 077
here=$(cd -- "$(dirname -- "$0")" && pwd)
source_dir="$here"
if [[ ! -x "$here/gauss-keyboard" ]]; then
    source_dir="$here/../target/release"
fi
binary="$source_dir/gauss-keyboard"
[[ -f "$binary" && -x "$binary" ]] || { echo "Missing release binary" >&2; exit 1; }
prefix="${HOME:?}/.local"
link="$prefix/bin/gauss-keyboard"
dir="$prefix/share/gauss-keyboard/standalone"
mkdir -p "$prefix/bin" "$prefix/share/gauss-keyboard"
if [[ -e "$link" || -L "$link" || -e "$dir" || -L "$dir" ]]; then
    echo "Refusing to overwrite an existing installation" >&2
    exit 1
fi
mkdir "$dir"
rollback() {
    rm -f "$dir/gauss-keyboard" "$dir/sha256"
    rmdir "$dir"
}
trap rollback EXIT
install -m 755 "$binary" "$dir/gauss-keyboard"
(cd "$dir" && sha256sum gauss-keyboard > sha256)
ln -sT "$dir/gauss-keyboard" "$link"
trap - EXIT
