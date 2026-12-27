#!/bin/bash
# Unsigned staging only. No trust configuration, repository registration or upload.
set -euo pipefail
src=$(realpath "${1:?directory containing deb and rpm artifacts}")
out=${2:?new staging directory}
mkdir "$out"
mkdir "$out"/{apt,dnf}
for ext in deb rpm; do
    repo=apt
    if [[ $ext == rpm ]]; then repo=dnf; fi
    for asset in "$src"/gauss-keyboard-linux-*."$ext"; do
        file=$(basename "$asset")
        (cd "$src" && sha256sum "$file" | cmp - "$file.sha256")
        cp "$asset" "$out/$repo/"
    done
done
(
    cd "$out/apt"
    apt-ftparchive packages . > Packages
    gzip -kn Packages
    apt-ftparchive release . > ../Release
    mv ../Release Release
    grep -Fx 'Package: gauss-keyboard' Packages
    grep -Fx 'SHA256:' Release
)
createrepo_c --workers 1 "$out/dnf"
grep -F 'type="primary"' "$out/dnf/repodata/repomd.xml"
