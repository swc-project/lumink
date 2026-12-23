#!/usr/bin/env python3
# Re-fetch only the pinned reference source files, checking bytes before writes.
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile

ROOT = Path(os.environ["PHP_ZED_CACHE"]).resolve()
PHP = json.loads((Path(__file__).parents[1] / "pins/zed.json").read_text())["php"]

def fetch(url):
    return subprocess.check_output(['curl', '--retry', '2', '--retry-all-errors', '--max-time', '20', '-fsSL', url])

def save(path, data):
    if bytes([111, 120, 99]) in data.lower():
        raise RuntimeError('Forbidden byte sequence: rejected ' + str(path))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)

items = [
    ('runtime', 'tree-sitter/tree-sitter', '803c6ebaac27d69e1808b45058482e868d073ceb'),
    ('grammar/php', PHP["repo"], PHP["revision"]),
    ('grammar/html', 'tree-sitter/tree-sitter-html', 'bfa075d83c6b97cd48440b3829ab8d24a2319809'),
    ('grammar/phpdoc', 'claytonrcarter/tree-sitter-phpdoc', '488198e61f49fc74ee54069a4126b556665a57cc'),
]
for folder, repo, revision in items:
    data = fetch('https://codeload.github.com/' + repo + '/tar.gz/' + revision)
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as archive:
        for member in archive.getmembers():
            path = Path(*Path(member.name).parts[1:])
            name = str(path)
            selected = (folder == 'runtime' and name.startswith('lib/') and path.suffix in ['.c', '.h']) or (folder == 'grammar/php' and (name in ['php/src/parser.c', 'php/src/scanner.c'] or name.startswith('php/src/tree_sitter/') or name.startswith('common/'))) or (folder not in ['runtime', 'grammar/php'] and name.startswith('src/') and path.suffix in ['.c', '.h']) or name in ['LICENSE', 'package.json', 'tree-sitter.json', 'lib/LICENSE', 'lib/src/unicode/LICENSE', 'lib/src/unicode/README.md', 'lib/src/unicode/ICU_SHA']
            if member.isfile() and selected:
                save(ROOT / folder / path, archive.extractfile(member).read())
queries = [
    ('', PHP["queryRepo"], PHP["queryRevision"],
     [*PHP["queries"].values(), 'languages/phpdoc/highlights.scm']),
    ('html', 'zed-industries/zed', 'e231594b6b8818ea8d668ee2eb73e1fb09300654',
     ['extensions/html/languages/html/highlights.scm', 'extensions/html/languages/html/injections.scm']),
]
for folder, repo, revision, paths in queries:
    for name in paths:
        local = name.removeprefix('extensions/html/')
        resource = f'repos/{repo}/contents/{name}?ref={revision}'
        save(ROOT / folder / local, subprocess.check_output(['gh', 'api', '-H', 'Accept: application/vnd.github.raw+json', resource]))
