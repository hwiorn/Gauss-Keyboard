"""Generate Linux release recipes from actual assets, without publishing."""
import hashlib
from pathlib import Path
import re
import sys


def render(tag, root):
    if not re.fullmatch(r"v[1-9][0-9]*\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", tag):
        raise ValueError("Stable v1+ tags only")
    version = tag[1:]
    homepage = "https://github.com/hwiorn/Gauss-Keyboard"
    base = f"{homepage}/releases/download/{tag}"
    source = f"gauss-keyboard-{version}-source.tar.gz"

    def digest(name):
        with (root / name).open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest()

    common = f"""pkgver={version}
pkgrel=1
pkgdesc='Gauss Keyboard for Linux'
arch=('x86_64' 'aarch64')
url='{homepage}'
license=('MIT' 'Apache-2.0' 'BSD-2-Clause' 'Unicode-3.0' 'CC0-1.0' 'CC-BY-2.0-FR' 'LicenseRef-IPADIC')
depends=('libxkbcommon-x11' 'wayland' 'fontconfig' 'libx11' 'libxcb' 'vulkan-icd-loader' 'libglvnd')
"""
    src = "pkgname=gauss-keyboard\n" + common + f"""makedepends=('python' 'cargo' 'clang' 'pkgconf')
source=('{base}/{source}')
sha256sums=('{digest(source)}')
build() {{
    cd "gauss-keyboard-$pkgver"
    cargo build --locked --release --features gui --bin gauss-keyboard
}}
package() {{
    cd "gauss-keyboard-$pkgver"
    install -Dm644 packaging/io.github.hwiorn.GaussKeyboard.desktop "$pkgdir/usr/share/applications/io.github.hwiorn.GaussKeyboard.desktop"
    install -Dm755 packaging/gauss-kde "$pkgdir/usr/bin/gauss-kde"
    install -Dm755 target/release/gauss-keyboard "$pkgdir/usr/bin/gauss-keyboard"
    install -Dm644 vendor/gpui_platform_linux/LICENSE-APACHE "$pkgdir/usr/share/licenses/$pkgname/LICENSE-APACHE"
    install -Dm644 vendor/gpui_platform_linux/NOTICE-GAUSS "$pkgdir/usr/share/licenses/$pkgname/NOTICE-GAUSS"
    python3 -I packaging/lexicon-notices.py > "$pkgdir/usr/share/licenses/$pkgname/LEXICON_NOTICES"
    install -Dm644 packaging/THIRD_PARTY_NOTICES "$pkgdir/usr/share/licenses/$pkgname/THIRD_PARTY_NOTICES"
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}}
"""
    binary = "pkgname=gauss-keyboard-bin\n" + common + """provides=('gauss-keyboard')
conflicts=('gauss-keyboard')
"""
    formula = f"""class GaussKeyboard < Formula
  desc "Gauss Keyboard for Linux"
  homepage "{homepage}"
  version "{version}"
  license all_of: ["MIT", "Apache-2.0", "BSD-2-Clause", "Unicode-3.0", "CC0-1.0", "CC-BY-2.0-FR", "LicenseRef-IPADIC"]
  depends_on :linux
"""
    for arch, cpu in (("x86_64", "intel"), ("aarch64", "arm")):
        filename = f"gauss-keyboard-linux-{arch}.tar.gz"
        sha = digest(filename)
        binary += f"source_{arch}=('{base}/{filename}')\nsha256sums_{arch}=('{sha}')\n"
        formula += f"""
  on_{cpu} do
    url "{base}/{filename}"
    sha256 "{sha}"
  end
"""
    binary += """package() {
    install -Dm644 io.github.hwiorn.GaussKeyboard.desktop "$pkgdir/usr/share/applications/io.github.hwiorn.GaussKeyboard.desktop"
    install -Dm644 LICENSE-APACHE "$pkgdir/usr/share/licenses/$pkgname/LICENSE-APACHE"
    install -Dm644 NOTICE-GAUSS "$pkgdir/usr/share/licenses/$pkgname/NOTICE-GAUSS"
    install -Dm644 LEXICON_NOTICES "$pkgdir/usr/share/licenses/$pkgname/LEXICON_NOTICES"
    install -Dm644 THIRD_PARTY_NOTICES "$pkgdir/usr/share/licenses/$pkgname/THIRD_PARTY_NOTICES"
    install -Dm755 gauss-kde "$pkgdir/usr/bin/gauss-kde"
    install -Dm755 gauss-keyboard "$pkgdir/usr/bin/gauss-keyboard"
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
"""
    formula += """
  def install
    bin.install "gauss-keyboard"
    doc.install "LEXICON_NOTICES", "THIRD_PARTY_NOTICES", "LICENSE", "LICENSE-APACHE", "NOTICE-GAUSS"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/gauss-keyboard --version")
  end
end
"""
    for name, data in (("PKGBUILD", src), ("PKGBUILD-bin", binary), ("gauss-keyboard.rb", formula)):
        (root / name).write_text(data)


if __name__ == "__main__":
    render(sys.argv[1], Path(sys.argv[2]))
