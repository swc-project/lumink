"""Generate the offline manifest with the pinned Go front end."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
INPUTS = HERE.parents[3] / "tests/languages/go/inputs"
PACKAGES = ("src/go/ast", "src/go/parser", "src/go/scanner", "src/go/token")


def overlay_sources(archive, root, work):
    replacements = {
        str(file): "" for package in PACKAGES for file in (root / package).glob("*.go")
    }
    with tarfile.open(archive, "r|gz") as tar:
        for member in tar:
            path = Path(*Path(member.name).parts[1:])
            if not member.isfile() or path.parent.as_posix() not in PACKAGES:
                continue
            if path.suffix != ".go" or path.name.endswith("_test.go"):
                continue
            source = work / path
            source.parent.mkdir(parents=True, exist_ok=True)
            source.write_bytes(tar.extractfile(member).read())
            replacements[str(root / path)] = str(source)
    return replacements


def generate(archive):
    # The host toolchain can predate syntax accepted by the reference parser.
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, GOENV="off", GOTOOLCHAIN="local", GOMODCACHE=tmp)
        root = Path(subprocess.check_output(["go", "env", "GOROOT"], env=env, text=True).strip())
        replacements = overlay_sources(archive, root, Path(tmp))
        overlay = Path(tmp) / "overlay.json"
        overlay.write_text(json.dumps({"Replace": replacements}))
        return subprocess.check_output(
            ["go", "run", f"-overlay={overlay}", HERE / "main.go", INPUTS], env=env
        )


if __name__ == "__main__":
    sys.stdout.buffer.write(generate(Path(sys.argv[1]).resolve()))
