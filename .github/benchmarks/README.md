# CORE benchmark history

[Dashboard](https://tmreyno.github.io/CORE/) · [Published data](https://github.com/tmreyno/CORE/blob/gh-pages/history.json) · [Workflow](../workflows/performance-regression.yml)

The performance workflow measures five hash algorithms at five input sizes on Ubuntu and macOS. Each result is elapsed nanoseconds per iteration. A value **above 1.5 times** the previous value on the same runner produces an advisory warning. Check repeated measurements before attributing a change to code, since hosted runner hardware and load can vary.

The workflow also runs `cargo bench --locked -p ffx-common --bench blake3_dispatch` from `src-tauri` on Linux, macOS and Windows. Its log compares the previous serial BLAKE3 path with the current implementation in the same process. It verifies digest equality, alternates measurement order and reports median time and speedup. These paired results help distinguish runner variation from code changes. The historical series and its warning threshold remain independent.

Pull requests targeting `main` and manual runs only compare. A new push to a pull request cancels its previous comparison. The job summary and `regression-results` artifact show the baseline commit and all 50 deltas. To compare against an older baseline, run **Performance Regression Testing** manually with a full SHA from the history.

Only pushes to `main` update the history. Each run compares first, then publishes those same measurements in one commit on `gh-pages`. Rerunning the latest push replaces its point. Missing or invalid data fails the job. The Pages source must be **GitHub Actions**. The deployment serves only `index.html` and `history.json`.

Workflow artifacts expire after one day. Comparisons read `history.json` from `gh-pages`, so the published chart and historical baselines remain available after the artifacts expire.

Run the regression tests with Python 3.11 or later from the repository root.

```sh
python3 -B -m unittest discover -s .github/benchmarks -v
```

## Recovery

If deployment fails after the branch update, rerun the deploy job while the Pages artifact is available. After it expires, rerun all jobs for the latest `main` push to regenerate the inputs. Restore damaged history from the last good commit on `gh-pages` or from a recent `performance-baseline-<sha>` artifact using `site/index.html`, `site/history.json` and `README.md` at the branch root.

For a new history only, place verified main measurements under `results/benchmark-results-{ubuntu,macos}-latest/benchmark-results.txt` in a clean directory. Set `GITHUB_SHA` and `GITHUB_RUN_ID` to the source commit and run. Run `report.py --bootstrap YYYY-MM-DDTHH:MM:SSZ` with the original UTC timestamp. Review the generated `baseline/` files and commit only the three files above to an orphan `gh-pages` branch. The original seed uses the Ubuntu baseline and macOS results from [main run 51097359731](https://github.com/tmreyno/CORE/actions/runs/51097359731).
