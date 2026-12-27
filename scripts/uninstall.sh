#!/bin/bash
set -euo pipefail
prefix="${HOME:?}/.local"
link="$prefix/bin/gauss-keyboard"
dir="$prefix/share/gauss-keyboard/standalone"
if [[ ! -L "$link" || "$(readlink "$link")" != "$dir/gauss-keyboard" ||
      -L "$dir" || -L "$dir/gauss-keyboard" || -L "$dir/sha256" ]]; then
    echo "Not a managed standalone install" >&2
    exit 1
fi
files=(gauss-keyboard)
if [[ -f "$dir/LICENSE" || -f "$dir/THIRD_PARTY_NOTICES" ]]; then
    files+=(LICENSE THIRD_PARTY_NOTICES)
fi
if [[ -f "$dir/LICENSE-APACHE" || -f "$dir/NOTICE-GAUSS" ]]; then
    files+=(LICENSE-APACHE NOTICE-GAUSS)
fi
(cd "$dir" && sha256sum "${files[@]}" | cmp - sha256)
if [[ -e "$dir/desktop.sha256" ]]; then
    desktop="$prefix/share/applications/io.github.hwiorn.GaussKeyboard.desktop"
    [[ -L "$desktop" && "$(readlink "$desktop")" == "$dir/desktop" ]] ||
        { echo "Desktop entry changed" >&2; exit 1; }
    (cd "$dir" && sha256sum desktop | cmp - desktop.sha256)
    rm -- "$desktop" "$dir/desktop" "$dir/desktop.sha256"
fi
rm -- "$link" "$dir/sha256"
(cd "$dir" && rm -- "${files[@]}")
rmdir "$dir"
