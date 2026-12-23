"""Build the offline fixture manifest using the pinned Dart front end."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3] / "tests/languages/dart/inputs"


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


def extract_front_end(archive, sdk):
    with tarfile.open(archive, "r|gz") as tar:
        for member in tar:
            path = Path(*Path(member.name).parts[1:])
            if not member.isfile() or ".." in path.parts:
                continue
            if not path.is_relative_to("pkg/_fe_analyzer_shared/lib"):
                continue
            dest = sdk / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(tar.extractfile(member).read())


def main(archive):
    files = sorted(ROOT.rglob("*.dart"))
    with tempfile.TemporaryDirectory() as tmp:
        sdk = Path(tmp)
        extract_front_end(archive, sdk)
        sections = references(sdk, files)
    rows = ["path\tsuite\ttokens\tdeclarations\tstructure"]
    for file, section in zip(files, sections):
        rows.append("\t".join([str(file.relative_to(ROOT)), *fingerprints(section)]))
    print("\n".join(rows))


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
