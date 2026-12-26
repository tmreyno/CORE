"""Start a disposable copy of a locally built CORE-FFX app on macOS."""

import argparse
import os
import plistlib
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
from contextlib import closing
from pathlib import Path


def verify_database(database):
    with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as db:
        if db.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
            raise RuntimeError("The portable database failed its integrity check")
        tables = {row[0] for row in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        missing = {"sessions", "open_tabs", "settings", "hashes", "files", "verifications"} - tables
        if missing:
            raise RuntimeError(f"Missing tables {sorted(missing)}")


def check_startup(source, scratch, portable):
    info = plistlib.loads((source / "Contents/Info.plist").read_bytes())
    if info.get("CFBundleIdentifier") != "com.core-ffx.desktop":
        raise ValueError("Expected the CORE-FFX desktop app")
    bundle = scratch / source.name
    shutil.copytree(source, bundle, symlinks=True)
    binary = bundle / "Contents/MacOS" / info["CFBundleExecutable"]

    # CORE resolves this marker beside the app bundle. Set the home and temp
    # paths as well, because logging runs before portable mode detection.
    if portable:
        (scratch / "portable.marker").touch()
    home = scratch / "home"
    temp = scratch / "tmp"
    home.mkdir()
    temp.mkdir()
    env = {
        "HOME": str(home),
        "CFFIXED_USER_HOME": str(home),
        "TMPDIR": str(temp) + os.sep,
        "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
        "RUST_LOG": "info",
        "LANG": "en_US.UTF-8",
    }
    marked = scratch / "CoreAcquireData/config/ffx.db"
    installed = home / "Library/Application Support/com.core-ffx.desktop/ffx.db"
    database, unexpected = (marked, installed) if portable else (installed, marked)
    mode = "portable" if portable else "installed"
    log = scratch / "startup.log"
    with log.open("wb") as output:
        process = subprocess.Popen(
            [str(binary)], cwd=scratch, env=env, stdout=output,
            stderr=subprocess.STDOUT, start_new_session=True,
        )
        try:
            deadline = time.monotonic() + 60
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    raise RuntimeError(f"CORE exited during startup with code {process.returncode}")
                messages = log.read_text(errors="replace")
                if "panicked at" in messages:
                    raise RuntimeError("Panic during startup")
                if unexpected.exists():
                    raise RuntimeError(f"Database opened in the wrong location for {mode} mode")
                if database.exists() and "Deferred init complete" in messages:
                    verify_database(database)
                    print(f"PASS {mode} startup, database location, schema and integrity")
                    return
                time.sleep(0.25)
            raise TimeoutError("Timed out waiting for deferred initialization")
        except Exception:
            print(log.read_text(errors="replace")[-2500:], file=sys.stderr)
            raise
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path, help="Path to the trusted local CORE-FFX.app")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("This test requires macOS")
    for use_marker in (True, False):
        with tempfile.TemporaryDirectory(prefix="core-startup-") as directory:
            check_startup(args.app.resolve(strict=True), Path(directory).resolve(), use_marker)
