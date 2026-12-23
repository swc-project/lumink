"""Run the parser crate's generator against the source archive installed by mise."""

import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def source_archive(language):
    name = f"{language}-source"
    archive = shutil.which(f"{name}.tar.gz")
    if not archive:
        raise SystemExit(f"Run mise run reference {language} parser")
    with (ROOT / "mise.lock").open("rb") as file:
        tool, = tomllib.load(file)["tools"][f"http:{name}"]
    # Each source archive is identical across platforms.
    checksums = {v["checksum"] for k, v in tool.items() if k.startswith("platforms.")}
    with open(archive, "rb") as file:
        actual = hashlib.file_digest(file, "sha256").hexdigest()
    if checksums != {"sha256:" + actual}:
        raise SystemExit(f"{name} differs from mise.lock")
    return archive


def main():
    cli = argparse.ArgumentParser()
    cli.add_argument("language", choices=("go", "dart", "lua"))
    cli.add_argument("--output", type=Path)
    args = cli.parse_args()
    language = args.language
    generator = ROOT / "parsers" / language / "tests/reference/generate.py"
    manifest = subprocess.check_output([sys.executable, generator, source_archive(language)])

    directory = args.output or ROOT / "tests/languages" / language / "references"
    path = directory / "parser/manifest.tsv"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(manifest)
    print(path)


if __name__ == "__main__":
    main()
