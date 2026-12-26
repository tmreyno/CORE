#!/usr/bin/env python3
"""Run synthetic reporting regressions with Python 3.10+ on Unix.

    python3 scripts/check_evidence_reports.py target/debug/core-ffx

All mutations are confined to a new temporary directory. Short byte fixtures
exercise manifest binding and publication without attempting EWF decoding.
"""

from pathlib import Path
import copy
import hashlib
import json
import os
import resource
import shutil
import signal
import subprocess
import sys
import tempfile
import time

if not __debug__:
    raise RuntimeError("Run with assertions enabled")
results = []


def sha(b):
    return hashlib.sha256(b).hexdigest()


def h(p):
    return sha(p.read_bytes())


def save(p, v):
    p.write_text(json.dumps(v, indent=2, sort_keys=True, allow_nan=False) + "\n")


def record(label, code, ok, **other):
    results.append(dict(test=label, exit=code, passed=bool(ok), **other))
    if not ok:
        print("FAIL", label, "exit", code, flush=True)


def run(*args, cap=None):
    def ceiling():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (cap, cap))

    return subprocess.run(
        [binary, "--evidence-report", *args],
        cwd=D,
        env=env,
        timeout=45,
        capture_output=True,
        preexec_fn=ceiling if cap else None,
    )


def rejected(label, *args, cap=None):
    p = run(*args, cap=cap)
    success = (
        b'"status":"created"' in p.stdout
        or b"referenced acquisition segments match" in p.stdout
    )
    ok = p.returncode > 0 and not success and b"panicked at" not in p.stderr
    record(
        label,
        p.returncode,
        ok,
        command=args[0],
        success_receipt=success,
        **({"max_file_bytes": cap} if cap else {}),
    )
    return ok


def positive(*args):
    r = run(*args)
    if r.returncode:
        print(
            "Synthetic baseline failed",
            r.returncode,
            r.stderr[-750:].decode("utf-8", "replace"),
        )
        raise RuntimeError("Positive control required")
    return r


def tree(p):
    return {
        x.name: h(x) if x.is_file() and not x.is_symlink() else "other"
        for x in p.iterdir()
    }


def no_publish(target):
    results[-1]["no_publication"] = not target.exists()
    results[-1]["passed"] &= not target.exists()


def fixture():
    global \
        manifest, \
        controller, \
        source, \
        held, \
        segments, \
        report, \
        media_hash, \
        backing, \
        files, \
        doc
    A.mkdir()
    segments = []
    raw = b""
    for k in range(1, 4):
        path = A / f"unit.E{k:02d}"
        block = bytes([k]) * 4096
        raw += block
        path.write_bytes(block)
        segments.append(dict(name=path.name, bytes=len(block), sha256=sha(block)))
    media_hash = sha(raw)
    t = "2025-02-01T09:31:01.1234567Z"
    c = "CASE-01"
    id = "EV-1"
    acq = "fixture-a"
    manifest = A / "unit.core-manifest.json"
    held = A / "unit.core-manifest.sha256"
    source = D / "sources.json"
    controller = D / "fixture.json"
    doc = dict(
        schema=1,
        acquisitionId=acq,
        format="E01",
        toolVersion="fixture",
        startedUtc=t,
        closedUtc=t,
        recordedUtc=t,
        settings=dict(caseNumber=c),
        streamBytes=len(raw),
        acquisitionStreamSha256=media_hash,
        reopenedMediaSha256=media_hash,
        writeProtection="unconfirmed",
        readback="verified",
        segments=segments,
        media=None,
        sectorLog=None,
    )
    save(manifest, doc)
    held.write_text(h(manifest) + "\n")
    backing = [dict(evidence_id=id, manifest=str(manifest), sha256=h(manifest))]
    save(source, backing)

    def digest(item, value):
        return dict(
            item=item,
            algorithm="SHA256",
            value=value,
            verified=True,
            computed_at=t,
            source_id=acq,
            source_ref=dict(evidence_id=id),
        )

    img = dict(
        format="E01",
        total_size=len(raw),
        file_names=[s["name"] for s in segments],
        segments=3,
        acquisition_date=t,
    )
    ev = dict(
        evidence_id=id,
        description="Synthetic input",
        evidence_type="ForensicImage",
        image_info=img,
        acquisition_hashes=[digest("Logical media", media_hash)],
        verification_hashes=[digest("Reopened media", media_hash)],
    )
    finding = dict(
        finding_id="F1",
        title="Test",
        description="Test",
        category="FileSystem",
        severity="Info",
        supporting_evidence=[id],
        related_files=[],
        timestamps=[t],
        exhibits=[],
    )
    event = dict(timestamp=t, description="Fixture", source="fixture", evidence_id=id)
    activity = dict(
        evidence_id=id,
        timestamp=t,
        released_by="Role A",
        received_by="Role B",
        purpose="Synthetic",
    )
    coc = dict(
        id="C1",
        case_number=c,
        coc_number="TAG-1",
        evidence_id=id,
        description="Synthetic",
        intake_hashes=[dict(algorithm="SHA256", value=media_hash)],
        transfers=[
            dict(
                id="T1",
                released_by="Role A",
                received_by="Role B",
                timestamp=t,
                purpose="Test",
            )
        ],
    )
    report = dict(
        metadata=dict(
            title="Synthetic fixture",
            generated_at=t,
            report_number="TEST",
            generated_by="Fixture",
            classification="Internal",
        ),
        case_info=dict(case_number=c),
        examiner=dict(name="Synthetic", certifications=[]),
        evidence_items=[ev],
        timeline=[event],
        findings=[finding],
        hash_records=[digest(m["name"], m["sha256"]) for m in segments],
        chain_of_custody=[activity],
        coc_items=[coc],
    )
    save(controller, report)
    files = [
        "report." + extension for extension in ["pdf", "docx", "html", "csv", "json"]
    ]


def establish():
    global pin, verify, create, baseline, original
    fixture()
    original = tree(A)
    created = positive("create", controller, source, package)
    pin = h(package / "manifest.json")
    assert pin.encode() in created.stdout and sorted(tree(package)) == sorted(
        files + ["manifest.json"]
    )
    verify = ("verify", package, pin, source)
    create = ("create", controller, source, D / "rejected")
    positive(*verify)
    baseline = tree(package)
    assert tree(A) == original
    print("Synthetic positive create and verify passed", flush=True)


def check_create(label):
    target = D / "rejected"
    rejected(label, *create)
    no_publish(target)
    if target.exists():
        shutil.rmtree(target)


def source_tests():
    saved = {p: p.read_bytes() for p in (*A.iterdir(), source)}

    def restore():
        for path in A.iterdir():
            path.unlink()
        for path, data in saved.items():
            path.write_bytes(data)

    def deny(label):
        before = tree(A)
        check_create(label + " / create")
        rejected(label + " / verify", *verify)
        assert tree(A) == before
        restore()

    second = A / "unit.E02"
    for target, fixture in [
        (source, "source list"),
        (manifest, "acquisition manifest"),
        (held, "local acquisition pin"),
        (second, "segment"),
    ]:
        target.unlink()
        deny("Missing " + fixture)
        target.write_bytes(saved[target] + b"!")
        deny("Modified " + fixture)
    for target in (manifest, held, second):
        twin = D / "shadow"
        twin.write_bytes(target.read_bytes())
        target.unlink()
        target.symlink_to(twin)
        deny("Symlink in acquisition " + target.suffix)
        assert twin.read_bytes() == saved[target]
    second.write_bytes(b"x" * 4096)
    deny("Same-size segment substitution")
    second.write_bytes(b"")
    deny("Zero-length segment")
    second.write_bytes(saved[second][:-1])
    deny("Truncated segment")
    (A / "unit.E04").write_bytes(b"unknown")
    deny("Extra E04")
    (A / "unit.core-pending").write_text("1")
    deny("Pending acquisition marker")
    (A / "unit.core-sectors.jsonl").write_text("{}\n")
    deny("Unlisted sector log")
    for label, entries in [
        ("Absent source binding", []),
        ("Duplicate source binding", backing * 2),
        ("Invalid external source pin", [dict(backing[0], sha256="0" * 64)]),
        ("Source points to wrong evidence", [dict(backing[0], evidence_id="EV-X")]),
    ]:
        save(source, entries)
        deny(label)
    save(manifest, dict(doc, writeProtection="changed"))
    held.write_text(h(manifest) + "\n")
    deny("Acquisition manifest and local pin rewritten against retained source pin")
    # New local and external digests deliberately match these defective fixtures.
    # Require substantive rejection on creation rather than relying on an old digest.
    for name, change in [
        ("Skipped readback", dict(readback="skipped")),
        ("Compromised readback", dict(readback="compromised")),
        ("Absent readback digest", dict(reopenedMediaSha256=None)),
        ("Readback mismatch", dict(reopenedMediaSha256="a" * 64)),
        ("Unreadable physical media", dict(media=dict(unreadable=1, zeroFilled=0))),
        ("Zero-filled physical media", dict(media=dict(unreadable=0, zeroFilled=512))),
        ("Missing sector counters", dict(media={})),
        ("Unsupported manifest version", dict(schema=22)),
        (
            "Absent tracked sector log",
            dict(
                sectorLog=dict(
                    name="unit.core-sectors.jsonl", bytes=10, sha256="0" * 64
                )
            ),
        ),
        ("Segment order changed", dict(segments=segments[::-1])),
        (
            "Source segment bytes incorrect",
            dict(segments=[dict(segments[0], bytes=1)] + segments[1:]),
        ),
        (
            "Source segment hash incorrect",
            dict(segments=[dict(segments[0], sha256="b" * 64)] + segments[1:]),
        ),
        (
            "Source member traverses parent",
            dict(segments=[dict(segments[0], name="../unit.E01")] + segments[1:]),
        ),
        ("Unknown format", dict(format="other")),
        ("Blank acquisition ID", dict(acquisitionId=" ")),
    ]:
        save(manifest, dict(doc, **change))
        held.write_text(h(manifest) + "\n")
        save(source, [dict(backing[0], sha256=h(manifest))])
        check_create(name)
        restore()
    assert tree(A) == original
    print("Synthetic source checks complete", len(results), flush=True)


def report_tests():
    rejected("Wrong external report pin", "verify", package, "a" * 64, source)
    for name in files + ["manifest.json"]:
        path = package / name
        raw = path.read_bytes()
        j = len(raw) // 2
        path.write_bytes(raw[:j] + bytes([raw[j] ^ 1]) + raw[j + 1 :])
        rejected("One byte changed in " + name, *verify)
        path.unlink()
        rejected("Missing " + name, *verify)
        copy_of = D / "unchanged"
        copy_of.write_bytes(raw)
        path.symlink_to(copy_of)
        rejected("Symlink to identical " + name, *verify)
        assert h(copy_of) == sha(raw)
        path.unlink()
        copy_of.unlink()
        path.write_bytes(raw)
    extra = package / "appendage"
    extra.write_bytes(b"!")
    rejected("Extra package file", *verify)
    extra.unlink()
    alias = D / "alias"
    alias.symlink_to(package, target_is_directory=True)
    rejected("Package directory is a symlink", "verify", alias, pin, source)
    path = package / "report.csv"
    raw = path.read_bytes()
    path.write_bytes((package / "report.html").read_bytes())
    rejected("CSV replaced by another report format", *verify)
    m = package / "manifest.json"
    old = m.read_bytes()
    v = json.loads(old)
    for x in v["files"]:
        if x["name"] == path.name:
            x.update(bytes=path.stat().st_size, sha256=h(path))
    save(m, v)
    rejected("Rewritten CSV and manifest against retained external pin", *verify)
    rejected(
        "Rewritten package with internally inconsistent CSV",
        "verify",
        package,
        h(m),
        source,
    )
    path.write_bytes(raw)
    m.write_bytes(old)
    assert tree(package) == baseline
    print("Synthetic report tampering checks complete", len(results), flush=True)


def input_tests():
    wrong = "e" * 64
    cases = [
        ("Wrong case", "case_info.case_number", "CASE-02"),
        ("Evidence ID blank", "evidence_items.0.evidence_id", " "),
        ("Duplicate evidence ID", "evidence_items", report["evidence_items"] * 2),
        ("Duplicate finding ID", "findings", report["findings"] * 2),
        ("Finding lacks supporting evidence", "findings.0.supporting_evidence", []),
        (
            "Finding points to wrong evidence",
            "findings.0.supporting_evidence",
            ["EV-X"],
        ),
        ("Wrong timeline evidence", "timeline.0.evidence_id", "EV-X"),
        ("Missing timeline evidence", "timeline.0.evidence_id", None),
        ("Missing timeline source", "timeline.0.source", " "),
        ("Timeline date without zone", "timeline.0.timestamp", "2025-02-01T09:31:01"),
        ("Impossible date", "timeline.0.timestamp", "2025-02-29T00:00:00Z"),
        ("Invalid hash time", "hash_records.0.computed_at", "invalid"),
        ("Unknown digest type", "hash_records.0.algorithm", "unknown"),
        ("Malformed digest", "hash_records.0.value", "z" * 64),
        ("Missing digest", "hash_records.0.value", ""),
        ("Wrong segment hash", "hash_records.0.value", wrong),
        (
            "Extra segment digest",
            "hash_records",
            report["hash_records"] + report["hash_records"][:1],
        ),
        ("Missing segment digest", "hash_records", report["hash_records"][1:]),
        ("Wrong segment evidence", "hash_records.0.source_ref.evidence_id", "EV-X"),
        ("Wrong segment acquisition", "hash_records.0.source_id", "ACQ-X"),
        (
            "Contradictory expected hash",
            "hash_records.0.source_ref",
            dict(evidence_id="EV-1", expected_hash=wrong),
        ),
        ("Negative segment verdict", "hash_records.0.verified", False),
        (
            "Wrong logical media digest",
            "evidence_items.0.acquisition_hashes.0.value",
            wrong,
        ),
        (
            "Mismatched reopened hash",
            "evidence_items.0.verification_hashes.0.value",
            wrong,
        ),
        (
            "Negative readback verdict",
            "evidence_items.0.verification_hashes.0.verified",
            False,
        ),
        (
            "Mismatched acquisition ID",
            "evidence_items.0.acquisition_hashes.0.source_id",
            "ACQ-X",
        ),
        (
            "Wrong nested evidence reference",
            "evidence_items.0.acquisition_hashes.0.source_ref.evidence_id",
            "EV-X",
        ),
        ("No acquired hash", "evidence_items.0.acquisition_hashes", []),
        (
            "Wrong imaging start",
            "evidence_items.0.image_info.acquisition_date",
            "2026-01-01T09:00:00Z",
        ),
        ("Wrong stored segment length", "hash_records.0.source_ref.bytes", 2048),
        (
            "Comparison history marked verified",
            "hash_records.0.source_ref.comparison_source",
            "history",
        ),
        ("Unsupported package category", "report_type", "unexpected"),
        ("Transfer party missing", "chain_of_custody.0.received_by", ""),
        ("Claimed lock without actor and time", "coc_items.0.status", "locked"),
        ("Wrong declared logical size", "evidence_items.0.image_info.total_size", 4096),
        ("Wrong declared segment count", "evidence_items.0.image_info.segments", 2),
        (
            "Incorrect declared segment order",
            "evidence_items.0.image_info.file_names",
            [s["name"] for s in segments[::-1]],
        ),
        ("Missing image metadata", "evidence_items.0.image_info", None),
        ("Unknown custody evidence", "chain_of_custody.0.evidence_id", "EV-X"),
        ("Invalid custody timestamp", "chain_of_custody.0.timestamp", "missing"),
        ("Unsupported report subtype", "report_type", "chain_of_custody"),
        ("Blank custody number", "coc_items.0.coc_number", " "),
        (
            "Duplicate custody number",
            "coc_items",
            [
                report["coc_items"][0],
                dict(report["coc_items"][0], id="C2", transfers=[]),
            ],
        ),
        (
            "Duplicate custody ID",
            "coc_items",
            [
                report["coc_items"][0],
                dict(report["coc_items"][0], coc_number="TAG-2", transfers=[]),
            ],
        ),
        ("Custody item in another case", "coc_items.0.case_number", "CASE-02"),
        ("Unknown custody link", "coc_items.0.source_evidence_id", "EV-X"),
        ("Invalid intake digest", "coc_items.0.intake_hashes.0.value", "ab"),
        (
            "Duplicate transfer ID",
            "coc_items.0.transfers",
            report["coc_items"][0]["transfers"] * 2,
        ),
        ("Missing transfer recipient", "coc_items.0.transfers.0.received_by", ""),
        ("Blank transfer releaser", "coc_items.0.transfers.0.released_by", " "),
        ("Malformed handoff timestamp", "coc_items.0.transfers.0.timestamp", "unknown"),
        (
            "Handoff without time zone",
            "coc_items.0.transfers.0.timestamp",
            "2025-02-02T08:11:12",
        ),
    ]
    for label, field, value in cases:
        data = copy.deepcopy(report)
        obj = data
        parts = field.split(".")
        for k in parts[:-1]:
            obj = obj[int(k)] if isinstance(obj, list) else obj[k]
        obj[parts[-1]] = value
        save(controller, data)
        check_create(label)
        if field.startswith("coc_items"):
            target = D / "bad-form.pdf"
            rejected(label + " / form7", "form7", controller, target)
            no_publish(target)
            if target.exists():
                target.unlink()
    for label, field in [
        ("Missing timeline date", "timeline"),
        ("Missing custody date", "chain_of_custody"),
    ]:
        data = copy.deepcopy(report)
        del data[field][0]["timestamp"]
        save(controller, data)
        check_create(label)
    controller.write_bytes(b'{"truncated":')
    check_create("Malformed input JSON")
    save(controller, report)
    print("Synthetic attribution checks complete", len(results), flush=True)


def output_tests():
    rejected(
        "Refuse replacement of existing complete package",
        "create",
        controller,
        source,
        package,
    )
    assert tree(package) == baseline
    target = D / "protected"
    target.write_bytes(b"unchanged existing bytes")
    prior = h(target)
    rejected(
        "Refuse existing file as package destination",
        "create",
        controller,
        source,
        target,
    )
    rejected("Refuse existing Form 7 destination", "form7", controller, target)
    alias = D / "destination-link"
    alias.symlink_to(target)
    rejected("Refuse output through symlink", "form7", controller, alias)
    assert h(target) == prior and alias.is_symlink()
    rejected(
        "Refuse output in missing parent",
        "create",
        controller,
        source,
        D / "absent/package",
    )
    assert not (D / "absent").exists()
    for limit in [64, 8192]:
        partial = D / ("partial-" + str(limit))
        rejected(
            "File-size limit " + str(limit) + " bytes",
            "create",
            controller,
            source,
            partial,
            cap=limit,
        )
        results[-1]["files_after_failure"] = (
            sorted(p.name for p in partial.iterdir() if p.name in files)
            if partial.exists()
            else []
        )
        results[-1]["no_manifest"] = not (partial / "manifest.json").exists()
        results[-1]["passed"] &= results[-1]["no_manifest"]
        rejected(
            "Reject partial package after file-size limit " + str(limit),
            "verify",
            partial,
            pin,
            source,
        )
    form = D / "incomplete-form.pdf"
    rejected("Form 7 file-size limit", "form7", controller, form, cap=1024)
    no_publish(form)
    dest = D / "terminated"
    p = subprocess.Popen(
        [binary, "--evidence-report", "create", controller, source, dest],
        cwd=D,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    # Wait for a completed file. Killing before launch would not test interruption.
    try:
        timeout = time.monotonic() + 45
        while not (dest / "report.json").is_file() and time.monotonic() < timeout:
            if p.poll() is not None:
                break
            time.sleep(0.0005)
        if p.poll() is None:
            p.kill()
        stdout, stderr = p.communicate(timeout=10)
    finally:
        if p.poll() is None:
            p.kill()
            p.wait()
    good = (
        p.returncode == -signal.SIGKILL
        and (dest / "report.json").is_file()
        and not (dest / "manifest.json").exists()
        and b"manifest_sha256" not in stdout
    )
    record(
        "SIGKILL after report JSON published",
        p.returncode,
        good,
        command="create",
        no_manifest=not (dest / "manifest.json").exists(),
        files_after_failure=[f for f in files if (dest / f).is_file()],
    )
    rejected("Reject killed export", "verify", dest, pin, source)
    previous = tree(dest)
    rejected(
        "Refuse silently replacing killed export", "create", controller, source, dest
    )
    assert tree(dest) == previous
    print(
        "Synthetic interruption and publication checks complete",
        len(results),
        flush=True,
    )


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Pass the path to a CORE review executable")
    binary = Path(sys.argv[1]).resolve(strict=True)
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="core-report-test-") as tmp:
        D = Path(tmp)
        A = D / "acquisition"
        package = D / "package"
        env = dict(os.environ, TMPDIR=str(D))
        establish()
        source_tests()
        report_tests()
        input_tests()
        output_tests()
        positive(*verify)
        assert tree(A) == original and tree(package) == baseline
        assert len(set(r["test"] for r in results)) == len(results)
        bad = [r["test"] for r in results if not r["passed"]]
        out = dict(
            scope="Disposable synthetic acquisition manifests and three 4 KiB segment byte fixtures. Tests reporting and source bindings, without EWF decoding.",
            binary_sha256=h(binary),
            baseline_created=True,
            baseline_verified_before_and_after=True,
            baseline_package_unchanged=True,
            synthetic_source_restored=True,
            negative_controls=len(results),
            passed=len(results) - len(bad),
            failures=bad,
            results=results,
        )
        print(json.dumps(out, sort_keys=True))
        print("PASS" if not bad else "FAIL", out["passed"], "of", len(results), bad)
        if bad:
            sys.exit(1)
