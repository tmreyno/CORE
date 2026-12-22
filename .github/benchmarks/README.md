# CORE benchmark history

[Dashboard](https://tmreyno.github.io/CORE/) · [Published data](https://github.com/tmreyno/CORE/blob/gh-pages/history.json) · [Workflow](../workflows/performance-regression.yml)

The performance workflow measures five hash algorithms at five input sizes on Ubuntu and macOS. Each result is elapsed nanoseconds per iteration. A value **above 1.5 times** the previous value on the same runner produces an advisory warning. Check repeated measurements before attributing a change to code, since hosted runner hardware and load can vary.

Pull requests, nightly runs and manual runs only compare. The job summary and `regression-results` artifact show the baseline commit and all 50 deltas. To compare against an older baseline, run **Performance Regression Testing** manually with a full SHA from the history.

Only pushes to `main` update the history. The workflow compares first, then uses those exact results for the 90-day baseline artifact and one commit on `gh-pages`. Rerunning a push replaces its latest point. Missing or invalid data fails the job. The Pages source must be **GitHub Actions**. The deployment serves only `index.html` and `history.json`.

Run the regression tests with Python 3.11 or later from the repository root.

```sh
python3 -B -m unittest discover -s .github/benchmarks -v
```

## Recovery

If publication fails, check the failing step and rerun the workflow. A deployment failure after a successful branch update only requires rerunning the deploy job. Restore lost history from the last good `performance-baseline-<sha>` artifact using `site/index.html`, `site/history.json` and `README.md` at the branch root.

For a new history only, place verified main measurements under `results/benchmark-results-{ubuntu,macos}-latest/benchmark-results.txt` in a clean directory. Set `GITHUB_SHA` and `GITHUB_RUN_ID` to the source commit and run. Run `report.py --bootstrap YYYY-MM-DDTHH:MM:SSZ` with the original UTC timestamp. Review the generated `baseline/` files and commit only the three files above to an orphan `gh-pages` branch. The original seed uses the Ubuntu baseline and macOS results from [main run 51097359731](https://github.com/tmreyno/CORE/actions/runs/51097359731).
