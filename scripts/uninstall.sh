#!/bin/bash
set -euo pipefail
[[ $# == 0 || ( $# == 1 && $1 == --verify ) ]] || exit 2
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
helper="$prefix/bin/gauss-kde"
if [[ -f "$dir/channel" ]]; then
    [[ -L "$helper" && "$(readlink "$helper")" == "$dir/gauss-kde" ]] || exit 1
    files+=(channel gauss-kde)
fi
if [[ -f "$dir/LEXICON_NOTICES" ]]; then files+=(LEXICON_NOTICES); fi
if [[ -f "$dir/gauss-update" ]]; then
    [[ -L "$prefix/bin/gauss-update" && "$(readlink "$prefix/bin/gauss-update")" == "$dir/gauss-update" ]] || exit 1
    files+=(gauss-update)
    if [[ -f "$dir/gauss-asr" ]]; then files+=(gauss-asr gauss-asr.NOTICES gauss-vad gauss-vad.NOTICES); fi
fi
for file in "${files[@]}"; do [[ -f "$dir/$file" && ! -L "$dir/$file" ]] || exit 1; done
(cd "$dir" && sha256sum "${files[@]}" | cmp - sha256)
if [[ -e "$dir/desktop.sha256" ]]; then
    desktop="$prefix/share/applications/io.github.hwiorn.GaussKeyboard.desktop"
    [[ -L "$desktop" && "$(readlink "$desktop")" == "$dir/desktop" ]] ||
        { echo "Desktop entry changed" >&2; exit 1; }
    (cd "$dir" && sha256sum desktop | cmp - desktop.sha256)
fi
expected=("${files[@]}" sha256)
if [[ -f "$dir/desktop.sha256" ]]; then expected+=(desktop desktop.sha256); fi
diff <(printf '%s\0' "${expected[@]}" | sort -z) <(find "$dir" -maxdepth 1 -mindepth 1 -printf '%f\0' | sort -z) ||
    { echo "Unexpected installation contents; refusing removal" >&2; exit 1; }
if [[ $# == 1 ]]; then exit 0; fi
if [[ -e "${XDG_STATE_HOME:-$HOME/.local/state}/gauss-keyboard/kwin.previous" ]]; then
    echo "Restore the previous KWin setting before removal" >&2
    exit 1
fi
if [[ -f "$dir/channel" ]]; then rm -- "$helper"; fi
if [[ -e "$dir/desktop.sha256" ]]; then
    rm -- "$desktop" "$dir/desktop" "$dir/desktop.sha256"
fi
if [[ -f "$dir/gauss-update" ]]; then rm -- "$prefix/bin/gauss-update"; fi
rm -- "$link" "$dir/sha256"
(cd "$dir" && rm -- "${files[@]}")
rmdir "$dir"
