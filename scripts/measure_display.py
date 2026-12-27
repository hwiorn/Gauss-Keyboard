"""Score externally observed optical events, not a render callback or CPU latency."""

import argparse
import csv
import json


def score(stream, device):
    reader = csv.reader(stream, strict=True)
    if next(reader, []) != ["device", "fps", "contact", "app", "candidates"]:
        raise ValueError("expected device,fps,contact,app,candidates")
    samples = {"app": [], "candidates": []}
    fps = None
    last = -1
    for row in reader:
        if len(row) != 5 or row[0] != device or not all(s.isdecimal() for s in row[1:]):
            raise ValueError(f"{device}: invalid observation at row {reader.line_num}")
        rate, start, app, candidates = map(int, row[1:])
        if not 240 <= rate <= 100000 or fps not in (None, rate):
            raise ValueError("use one constant capture rate >= 240 fps")
        fps = rate
        if not last < start <= min(app, candidates):
            raise ValueError("overlapping trials or response before contact")
        last = max(app, candidates)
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
    return result


def evaluate(bazzite, surface):
    first = score(bazzite, "bazzite")
    second = score(surface, "surface")
    return {"bazzite": first, "surface": second, "pass": first["pass"] and second["pass"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bazzite")
    parser.add_argument("surface")
    args = parser.parse_args()
    try:
        with open(args.bazzite, newline="", encoding="utf-8") as first, open(
            args.surface, newline="", encoding="utf-8"
        ) as second:
            result = evaluate(first, second)
    except (ValueError, csv.Error, OSError) as exc:
        parser.error(str(exc))
    print(json.dumps(result, indent=2))
    raise SystemExit(0 if result["pass"] else 1)
