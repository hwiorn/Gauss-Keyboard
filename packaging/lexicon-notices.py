"""Assemble offline redistribution notices without recoding the IPADIC original."""
from hashlib import sha256
from pathlib import Path
import sys


ROOT = Path(__file__).resolve().parents[1] / "data/lexicons"
# Review provenance and credits before accepting any new snapshot.
PINNED = {
    "aosp-latinime/NOTICE": "d04394c729fc9fda050d5733d8ee11663fb54fe54d94532de968cf85c1cc42fb",
    "aosp-latinime/SOURCES.json": "6d00a16a516df3d319465134aaa5aa2a08f3ae80e0edb43caff6c40fe543a034",
    "common/NOTICE.md": "e153fe15157e6d8ab62401afd8a4b7de060592425aa49604b51b091b091667c7",
    "common/sources.json": "c31213203e763580e379298d088e8b148362521d87bba7e344dca448f3595500",
    "cldr/SOURCES.json": "51ac66ef29e08d20691fd2e4a3dbbe71eb4f55f93ee395001ecffe84b711ff48",
    "cldr/LICENSE.txt": "b4c0ae8ef04f7059f96ce5bbe0467f9fe6f6d81bbe13517701dfeb961fb4d0b6",
    "zh/README.md": "2e6eb5aac5892b09ac0aed41f121c1551e5464e3583e7a8a3cdbf2830a440500",
    "zh/LICENSE.txt": "e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96",
    "ja/README.md": "964a337c4ff70b50669d853b0d4e3a168dade1165f1b6a7be4e14515291de121",
    "ja/LICENSE": "fca02d9adb601d101eccdf3131119abfff2d9c825ef5c759d7a89ebbaa972099",
    "ja/MOZC_LICENSE": "44cdd923b91ea9199293abecc2762c70c87dbf1e581c027a94c416368d1a648c",
    "ja/MOZC_README.txt": "6b1de66bc6fa30e0b45dc45b8c8f6c57bd78aff923c261a3efffac8eb86f7bac",
}


def verify_snapshot():
    tables = sha256()
    for path in sorted(ROOT.rglob("*")):
        name = path.relative_to(ROOT).as_posix()
        if path.is_symlink():
            raise ValueError(f"Unexpected lexicon link: {name}")
        if path.is_dir() or name in PINNED:
            continue
        if path.suffix != ".tsv" or not path.is_file():
            raise ValueError(f"Unexpected lexicon file: {name}")
        tables.update(f"{sha256(path.read_bytes()).hexdigest()}  {name}\n".encode())
    if tables.hexdigest() != "bbacaa2232dd15df46ace4b0355a44cf7c0f189124e135ddcb6f6ae278d1c1e3":
        raise ValueError("Unreviewed lexicon table snapshot")


def notices():
    verify_snapshot()
    output = bytearray(b"Gauss Keyboard code: MIT. Embedded data: separate terms below.\n")
    for name, digest in PINNED.items():
        raw = (ROOT / name).read_bytes()
        if sha256(raw).hexdigest() != digest:
            raise ValueError(f"Unreviewed attribution changes: {name}")
        output.extend(f"\n=== data/lexicons/{name} ===\n".encode())
        output.extend(raw)
    return output


if __name__ == "__main__":
    sys.stdout.buffer.write(notices())
