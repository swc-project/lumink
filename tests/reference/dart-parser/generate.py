"""Build the offline fixture manifest using the pinned Dart front end."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


REVISION = "24d809390211d757498624e6af8db7d356dc5f2b"
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2] / "parsers/dart/tests/fixtures/dart"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def digest(rows):
    return sha256("".join(f"{row}\n" for row in rows).encode())


def references(sdk, files):
    config = {
        "configVersion": 2,
        "packages": [
            {
                "name": "_fe_analyzer_shared",
                "rootUri": (sdk / "pkg/_fe_analyzer_shared").as_uri() + "/",
                "packageUri": "lib/",
                "languageVersion": "3.13",
            }
        ],
    }
    with tempfile.TemporaryDirectory() as tmp:
        packages = Path(tmp) / "package_config.json"
        packages.write_text(json.dumps(config))
        output = subprocess.check_output(
            [
                os.environ.get("DART", "dart"),
                f"--packages={packages}",
                HERE / "oracle.dart",
                *files,
            ],
            env={**os.environ, "DART_SUPPRESS_ANALYTICS": "true"},
            text=True,
        )
    sections = output.split("FILE ")[1:]
    if len(sections) != len(files):
        raise ValueError("Incomplete response from the Dart front end")
    return sections


def fingerprints(section):
    status, *records = section.splitlines()
    if int(status):
        return ["recovery", "-", "-", "-"]

    leaves = []
    names = set()
    groups = set()
    for record in records:
        tag, start, end, *extra = record.split()
        start, end = int(start), int(end)
        if tag == "L":
            (kind,) = extra
            # Lumink emits escape spans inside literals. Compare contiguous
            # string fragments as one run on each side of the boundary.
            if kind == "string" and leaves and leaves[-1][1:] == (start, kind):
                start = leaves.pop()[0]
            leaves.append((start, end, kind))
        elif tag == "D":
            names.add((start, end))
        elif tag in {"A", "T", "I"}:
            groups.add((start, end, tag))
        else:
            raise ValueError(record)
    return [
        "valid",
        digest(f"{a} {b} {kind}" for a, b, kind in leaves),
        digest(f"{a} {b}" for a, b in sorted(names)),
        digest(f"{a} {b} {tag}" for a, b, tag in sorted(groups)),
    ]


def main(sdk):
    def git(*args):
        return subprocess.check_output(["git", "-C", sdk, *args], text=True).strip()

    if git("rev-parse", "HEAD") != REVISION:
        raise ValueError(f"Expected dart-lang/sdk at {REVISION}")
    if git("status", "--porcelain", "--", "pkg/_fe_analyzer_shared"):
        raise ValueError("The SDK front end has local changes")
    files = sorted(ROOT.rglob("*.dart"))
    if len(files) != 100:
        raise ValueError(f"Expected 100 fixtures, found {len(files)}")
    paths = [str(file.relative_to(ROOT)) for file in files]
    # The test directories may be absent from a sparse SDK checkout.
    tree = git("ls-tree", "-r", "HEAD", "--", *paths)
    blobs = {}
    for row in tree.splitlines():
        info, path = row.split("\t")
        blobs[path] = info.split()[2]
    hashes = git("hash-object", "--no-filters", *files).splitlines()
    if len(hashes) != len(paths):
        raise ValueError("Incomplete response from git hash-object")
    for path, blob in zip(paths, hashes):
        if blob != blobs.get(path):
            raise ValueError(f"{path} differs from dart-lang/sdk at {REVISION}")

    rows = ["path\tsuite\tsource\ttokens\tdeclarations\tstructure"]
    for path, file, section in zip(paths, files, references(sdk, files)):
        suite, *hashes = fingerprints(section)
        rows.append("\t".join([path, suite, sha256(file.read_bytes()), *hashes]))
    print("\n".join(rows))


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
