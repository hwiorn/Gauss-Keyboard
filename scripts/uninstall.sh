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
(cd "$dir" && sha256sum gauss-keyboard | cmp - sha256)
rm -- "$link" "$dir/gauss-keyboard" "$dir/sha256"
rmdir "$dir"
