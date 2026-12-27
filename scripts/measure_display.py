"""Score externally observed optical events, not a render callback or CPU latency."""

import argparse
import csv
import json
import re


def score(stream, device, evidence=None):
    reader = csv.reader(stream, strict=True)
    if next(reader, []) != ["device", "fps", "contact", "app", "candidates"]:
        raise ValueError("expected device,fps,contact,app,candidates")
    samples = {"app": [], "candidates": []}
    fps = None
    last = -1
    observed = []
    for row in reader:
        if len(row) != 5 or row[0] != device or not all(s.isascii() and s.isdecimal() and len(s) <= 12 for s in row[1:]):
            raise ValueError(f"{device}: invalid observation at row {reader.line_num}")
        rate, start, app, candidates = map(int, row[1:])
        if not 240 <= rate <= 100000 or fps not in (None, rate):
            raise ValueError("use one constant capture rate >= 240 fps")
        fps = rate
        if not last < start <= min(app, candidates):
            raise ValueError("overlapping trials or response before contact")
        last = max(app, candidates)
        observed.append(start)
        samples["app"].append(app - start)
        samples["candidates"].append(candidates - start)
    count = len(samples["app"])
    if count < 100:
        raise ValueError(f"{device}: require at least 100 complete touches")

    result = {"count": count, "fps": fps, "pass": True}
    for metric, limit in [("app", 30), ("candidates", 60)]:
        # Same global shutter clock: add one frame for sampling uncertainty.
        frames = sorted(samples[metric])[(count * 95 - 1) // 100]
        result[metric + "_p95_upper_ms"] = round((frames + 1) * 1000 / fps, 4)
        result["pass"] &= (frames + 1) * 1000 <= limit * fps
    if evidence is not None:
        if not isinstance(evidence, dict):
            raise ValueError("missing device evidence")
        contacts = evidence.get("contacts")
        hardware = evidence.get("hardware")
        if (type(evidence.get("frames")) is not int or last >= evidence["frames"]
                or type(evidence.get("fps")) is not int or fps != evidence["fps"]
                or contacts != observed or any(type(n) is not int for n in contacts)):
            raise ValueError(f"{device}: frame or touch ledger mismatch")
        if (not isinstance(hardware, str) or not hardware.strip()
                or re.search(r"(?i)fake|mock|synthetic|emulat|virtual|unknown", hardware)
                or ("surface" in hardware.casefold()) != (device == "surface")):
            raise ValueError(f"{device}: invalid hardware label")
        digest = evidence.get("camera_sha256")
        if not isinstance(digest, str) or not re.fullmatch("[0-9a-f]{64}", digest):
            raise ValueError("invalid recording digest")
        result.update(hardware=hardware, camera_sha256=digest)
    return result


def evaluate(bazzite, surface, manifest=None):
    """Without a manifest, calculate statistics only (legacy unit tests)."""
    if manifest is not None:
        if not isinstance(manifest, dict) or not all(
            isinstance(manifest.get(k), dict) for k in ("bazzite", "surface")
        ):
            raise ValueError("both devices required")
        for field in ("build", "condition"):
            tag = manifest["bazzite"].get(field)
            if not isinstance(tag, str) or not tag.strip() or tag != manifest["surface"].get(field):
                raise ValueError(f"missing or different {field}")
        for field in ("contacts", "camera_sha256"):
            if manifest["bazzite"].get(field) == manifest["surface"].get(field):
                raise ValueError("duplicate capture, verify original recordings")
    first = score(bazzite, "bazzite", (manifest or {}).get("bazzite"))
    second = score(surface, "surface", (manifest or {}).get("surface"))
    return {"bazzite": first, "surface": second, "pass": first["pass"] and second["pass"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bazzite")
    parser.add_argument("surface")
    parser.add_argument("--manifest", required=True, help=(
        "JSON object: bazzite and surface each contain hardware, build, condition, "
        "camera_sha256, fps, frames and contacts (independent zero-based LED frame list). "
        "Audit source footage separately; metadata cannot prove authenticity."
    ))
    args = parser.parse_args()
    try:
        with open(args.manifest, encoding="utf-8") as stream:
            manifest = json.load(stream)
            if not isinstance(manifest, dict):
                raise ValueError("capture manifest required")
        with open(args.bazzite, newline="", encoding="utf-8") as first, open(
            args.surface, newline="", encoding="utf-8"
        ) as second:
            result = evaluate(first, second, manifest)
    except (ValueError, csv.Error, OSError) as exc:
        parser.error(str(exc))
    print(json.dumps(result, indent=2))
    raise SystemExit(0 if result["pass"] else 1)
