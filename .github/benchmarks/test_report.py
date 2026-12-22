"""Exercise benchmark validation and publication without touching a live history."""

from contextlib import chdir, redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import report


def bencher(values):
    return "".join(f"test {name} ... bench: {ns:>11,} ns/iter (+/- 3)\n"
                   for name, ns in values.items())


def point(sha, run_id):
    return {
        "sha": sha * 40, "run_id": run_id, "timestamp": "2026-07-01T00:00:00Z",
        "results": {
            "ubuntu-latest": dict.fromkeys(report.NAMES, 100),
            "macos-latest": dict.fromkeys(report.NAMES, 2000),
        },
    }


class BenchmarkTests(unittest.TestCase):
    def test_requires_all_25_unique_positive_measurements(self):
        values = point("a", 10)["results"]["macos-latest"]
        self.assertEqual(len(values), 25)
        text = bencher(values)
        self.assertEqual(report.parse(text), values)
        first, rest = text.split("\n", 1)
        for invalid in (rest, text + first, text.replace("2,000", "0", 1),
                        text.replace("ns/iter", "ms/iter", 1)):
            with self.subTest(first=invalid.splitlines()[0]), self.assertRaises(ValueError):
                report.parse(invalid)

    def test_compares_by_runner_and_name_and_warns_only_above_150_percent(self):
        previous, current = point("a", 10), point("b", 11)
        names = report.NAMES
        ubuntu = current["results"]["ubuntu-latest"]
        previous["results"]["ubuntu-latest"][names[2]] = 200
        ubuntu.update(zip(names[:3], (149, 150, 302)))
        current["results"]["ubuntu-latest"] = dict(reversed(ubuntu.items()))
        with redirect_stdout(StringIO()) as log:
            summary = report.compare(current, previous)
        self.assertEqual(log.getvalue().count("::warning::"), 1)
        self.assertIn(f"::warning::ubuntu-latest {names[2]} ", log.getvalue())
        self.assertIn(f"| {names[1]} | 100 | 150 | +50.0% |", summary)
        self.assertIn(f"| {names[2]} | 200 | 302 | +51.0%", summary)
        self.assertIn(f"| {names[1]} | 2000 | 2000 | +0.0% |", summary)
        self.assertEqual(summary.count("25 measurements compared"), 2)


class PublicationTests(unittest.TestCase):
    def setUp(self):
        root = self.enterContext(tempfile.TemporaryDirectory())
        self.enterContext(chdir(root))
        self.enterContext(patch("sys.argv", ["report.py"]))
        self.enterContext(redirect_stdout(StringIO()))
        self.enterContext(patch.dict(os.environ, {
            "GITHUB_SHA": "b" * 40, "GITHUB_RUN_ID": "11", "BASELINE": "main",
            "GITHUB_EVENT_NAME": "push", "GITHUB_REF": "refs/heads/main",
        }))
        self.history = Path("history/history.json")
        self.history.parent.mkdir()
        self.history.write_text(json.dumps([point("a", 10)]))
        for runner, values in point("b", 11)["results"].items():
            folder = Path("results") / f"benchmark-results-{runner}"
            folder.mkdir(parents=True)
            (folder / "benchmark-results.txt").write_text(bencher(values))

    def test_pull_request_compares_without_publishing(self):
        os.environ.update(GITHUB_EVENT_NAME="pull_request", GITHUB_REF="refs/pull/26/merge")
        report.main()
        self.assertIn("a" * 40, Path("regression-output.txt").read_text())
        self.assertEqual(json.loads(self.history.read_text()), [point("a", 10)])
        self.assertFalse(Path("baseline").exists())

    def test_manual_comparison_requires_a_known_full_sha(self):
        self.history.write_text(json.dumps([point("c", 9), point("a", 10)]))
        os.environ.update(GITHUB_EVENT_NAME="workflow_dispatch", BASELINE="c" * 40)
        report.main()
        self.assertIn("c" * 40, Path("regression-output.txt").read_text())
        self.assertFalse(Path("baseline").exists())
        os.environ["BASELINE"] = "c" * 7
        with self.assertRaises(ValueError):
            report.main()

    def test_main_appends_and_rerun_replaces_only_its_own_point(self):
        output = Path("baseline/site/history.json")
        report.main()
        history = json.loads(output.read_text())
        self.assertEqual([row["sha"] for row in history], ["a" * 40, "b" * 40])
        self.history.write_text(json.dumps(history))
        updated = history[-1]["results"]
        updated["ubuntu-latest"][report.NAMES[0]] = 999
        Path("results/benchmark-results-ubuntu-latest/benchmark-results.txt").write_text(
            bencher(updated["ubuntu-latest"]))
        report.main()
        rerun = json.loads(output.read_text())
        self.assertEqual(len(rerun), 2)
        self.assertEqual(rerun[0], point("a", 10))
        self.assertEqual(rerun[1]["results"], updated)
        self.assertIn("Main baseline `" + "a" * 40 + "`", Path("regression-output.txt").read_text())

    def test_rejects_stale_push_and_corrupt_history_before_publication(self):
        invalid = point("a", 10)
        del invalid["results"]["macos-latest"][report.NAMES[0]]
        for history in ([point("c", 12)], [invalid], []):
            self.history.write_text(json.dumps(history))
            with self.assertRaises(ValueError):
                report.main()
            self.assertFalse(Path("baseline").exists())
