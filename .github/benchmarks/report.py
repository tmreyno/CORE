"""Validate both Criterion artifacts and compare each runner to its own main history."""

import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import shutil


RUNNERS = ("ubuntu-latest", "macos-latest")
NAMES = [
    f"hash_{label}/{algorithm}/{size}"
    for label, size in [("1KB", 1024), ("10KB", 10240), ("100KB", 102400),
                        ("1MB", 1048576), ("10MB", 10485760)]
    for algorithm in ("md5", "sha1", "sha256", "blake3", "xxh3")
]
MEASUREMENT = re.compile(
    r"test (\S+) \.\.\. bench:\s+([0-9]+|[0-9]{1,3}(?:,[0-9]{3})+) ns/iter \(\+/- [0-9,]+\)"
)


def validate(values):
    if values.keys() != set(NAMES):
        raise ValueError(f"Unexpected or missing benchmarks: {values.keys() ^ set(NAMES)}")
    if any(type(n) is not int or n <= 0 for n in values.values()):
        raise ValueError("All timings must be positive integers in ns/iter")


def parse(text):
    values = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        match = MEASUREMENT.fullmatch(line.strip())
        if not match or match[1] in values:
            raise ValueError(f"Malformed or duplicate measurement: {line!r}")
        values[match[1]] = int(match[2].replace(",", ""))
    validate(values)
    return values


def validate_entry(entry):
    if not re.fullmatch("[0-9a-f]{40}", entry["sha"]) or entry["results"].keys() != set(RUNNERS):
        raise ValueError("Invalid commit or runner set in benchmark history")
    if type(entry["run_id"]) is not int or entry["run_id"] <= 0:
        raise ValueError("Invalid run ID in benchmark history")
    datetime.strptime(entry["timestamp"], "%Y-%m-%dT%H:%M:%SZ")
    for values in entry["results"].values():
        validate(values)


def read_history(path):
    history = json.loads(path.read_text())
    if not isinstance(history, list) or not history:
        raise ValueError("Expected a nonempty main benchmark history")
    for entry in history:
        validate_entry(entry)
    return history


def compare(current, previous):
    lines = ["# CORE hash benchmarks", "", f"Measured commit `{current['sha']}`",
             f"[Run {current['run_id']}](https://github.com/tmreyno/CORE/actions/runs/{current['run_id']})",
             "· [Main history](https://tmreyno.github.io/CORE/)", ""]
    if previous is None:
        lines += ["Initial main baseline. No previous measurements to compare.", ""]
    else:
        lines += [f"Main baseline `{previous['sha']}` from run {previous['run_id']}.",
                  "Lower times are faster. Slowdowns above 50% trigger a warning.", ""]
    for runner, timings in current["results"].items():
        rows = []
        alerts = 0
        for name in NAMES:
            value = timings[name]
            old = previous["results"][runner][name] if previous else None
            change = f"{value / old - 1:+.1%}" if old else "—"
            if old and 2 * value > 3 * old:
                alerts += 1
                print(f"::warning::{runner} {name} slowed by {change} ({old} → {value} ns/iter)")
                change += " ⚠️"
            rows.append(f"| {name} | {old or '—'} | {value} | {change} |")
        title = f"{runner} — {len(rows)} measurements"
        if previous:
            title += f" compared, {alerts} warnings"
        print(title)
        lines += [f"## {title}", "", "| Benchmark | Baseline ns/iter | Current ns/iter | Change |",
                  "| --- | ---: | ---: | ---: |", *rows, ""]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bootstrap", metavar="UTC_TIMESTAMP", help="Seed from verified main artifacts")
    args = parser.parse_args()
    sha = os.environ["GITHUB_SHA"]
    run_id = int(os.environ["GITHUB_RUN_ID"])
    publish = (os.environ.get("GITHUB_EVENT_NAME") == "push"
               and os.environ.get("GITHUB_REF") == "refs/heads/main")
    path = Path("history/history.json")
    if args.bootstrap and path.exists():
        raise ValueError("Refusing to reinitialize existing history")
    history = [] if args.bootstrap else read_history(path)
    if publish and history:
        if run_id < history[-1]["run_id"]:
            raise ValueError("Refusing to overwrite newer main measurements")
        if history[-1]["sha"] == sha:
            history.pop()  # A rerun replaces its own point, never its predecessor.
    baseline = os.environ.get("BASELINE", "main") or "main"
    if baseline == "main":
        previous = history[-1] if history else None
    else:
        previous = next((row for row in history if row["sha"] == baseline), None)
        if not previous or publish:
            raise ValueError("Specify a full main SHA from history for a manual comparison")
    sources = {runner: Path(f"results/benchmark-results-{runner}/benchmark-results.txt")
               for runner in RUNNERS}
    current = {
        "sha": sha,
        "run_id": run_id,
        "timestamp": args.bootstrap or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "results": {runner: parse(path.read_text()) for runner, path in sources.items()},
    }
    validate_entry(current)
    report = compare(current, previous)
    Path("regression-output.txt").write_text(report)
    if publish or args.bootstrap:
        site = Path("baseline/site")
        site.mkdir(parents=True, exist_ok=True)
        (site / "history.json").write_text(json.dumps([*history, current], indent=2) + "\n")
        (site.parent / "README.md").write_text(report)
        shutil.copyfile(Path(__file__).with_name("index.html"), site / "index.html")
        shutil.copyfile(sources["ubuntu-latest"], f"baseline/baseline-{sha}.txt")
        shutil.copyfile(sources["macos-latest"], f"baseline/baseline-macos-{sha}.txt")


if __name__ == "__main__":
    main()
