#!/usr/bin/env python3
# Independent pinned Zed PHP query capture, using the Tree-sitter C API.
# The optional language registry is limited to bundled PHPDoc and HTML.
import argparse
import bisect
import ctypes as C
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(os.environ["PHP_ZED_CACHE"]).resolve()
POINTER = C.c_void_p
U32 = C.c_uint32

class Point(C.Structure):
    _fields_ = [('row', U32), ('column', U32)]
class Range(C.Structure):
    _fields_ = [('start_point', Point), ('end_point', Point), ('start_byte', U32), ('end_byte', U32)]
class Node(C.Structure):
    _fields_ = [('context', U32 * 4), ('id', POINTER), ('tree', POINTER)]
class Capture(C.Structure):
    _fields_ = [('node', Node), ('index', U32)]
class Match(C.Structure):
    _fields_ = [('id', U32), ('pattern_index', C.c_uint16), ('capture_count', C.c_uint16), ('captures', C.POINTER(Capture))]
class Step(C.Structure):
    _fields_ = [('type', C.c_int), ('value_id', U32)]


def build():
    parts = [
        'runtime/lib/src/lib.c',
        'grammar/php/php/src/parser.c', 'grammar/php/php/src/scanner.c',
        'grammar/html/src/parser.c', 'grammar/html/src/scanner.c',
        'grammar/phpdoc/src/parser.c', 'grammar/phpdoc/src/scanner.c',
    ]
    headers = ['runtime/lib/include', 'runtime/lib/src', 'grammar/php/php/src', 'grammar/html/src', 'grammar/phpdoc/src']
    command = ['clang', '-shared', '-fPIC', '-O2', '-std=c11']
    command.extend('-I' + str(ROOT / path) for path in headers)
    command.extend(str(ROOT / path) for path in parts)
    command.extend(['-o', str(ROOT / 'reference.dylib')])
    subprocess.run(command, check=True)


class Reference:
    def __init__(self):
        self.lib = C.CDLL(str(ROOT / 'reference.dylib'))
        signatures = {
            'ts_parser_new': (POINTER, []),
            'ts_parser_delete': (None, [POINTER]),
            'ts_parser_set_language': (C.c_bool, [POINTER, POINTER]),
            'ts_parser_set_included_ranges': (C.c_bool, [POINTER, C.POINTER(Range), U32]),
            'ts_parser_parse_string': (POINTER, [POINTER, POINTER, C.c_char_p, U32]),
            'ts_tree_root_node': (Node, [POINTER]),
            'ts_tree_delete': (None, [POINTER]),
            'ts_node_start_byte': (U32, [Node]),
            'ts_node_end_byte': (U32, [Node]),
            'ts_node_type': (C.c_char_p, [Node]),
            'ts_node_has_error': (C.c_bool, [Node]),
            'ts_query_new': (POINTER, [POINTER, C.c_char_p, U32, C.POINTER(U32), C.POINTER(C.c_int)]),
            'ts_query_delete': (None, [POINTER]),
            'ts_query_predicates_for_pattern': (C.POINTER(Step), [POINTER, U32, C.POINTER(U32)]),
            'ts_query_capture_name_for_id': (POINTER, [POINTER, U32, C.POINTER(U32)]),
            'ts_query_string_value_for_id': (POINTER, [POINTER, U32, C.POINTER(U32)]),
            'ts_query_cursor_new': (POINTER, []),
            'ts_query_cursor_delete': (None, [POINTER]),
            'ts_query_cursor_exec': (None, [POINTER, POINTER, Node]),
            'ts_query_cursor_next_capture': (C.c_bool, [POINTER, C.POINTER(Match), C.POINTER(U32)]),
            'ts_query_cursor_next_match': (C.c_bool, [POINTER, C.POINTER(Match)]),
            'ts_query_cursor_remove_match': (None, [POINTER, U32]),
        }
        for name, (result, arguments) in signatures.items():
            function = getattr(self.lib, name)
            function.restype, function.argtypes = result, arguments
        self.languages = {}
        for name in ['php', 'html', 'phpdoc']:
            function = getattr(self.lib, 'tree_sitter_' + name)
            function.restype = POINTER
            self.languages[name] = function()

    def value(self, query, index, capture=False):
        size = U32()
        name = 'ts_query_capture_name_for_id' if capture else 'ts_query_string_value_for_id'
        ptr = getattr(self.lib, name)(query, index, C.byref(size))
        return C.string_at(ptr, size.value).decode('utf-8')

    def query(self, language, path):
        source = path.read_bytes()
        offset, error = U32(), C.c_int()
        query = self.lib.ts_query_new(self.languages[language], source, len(source), C.byref(offset), C.byref(error))
        if not query:
            raise RuntimeError(f'Query error {error.value} at {offset.value}: {path}')
        return query

    def captures(self, query, match, source):
        output = []
        for index in range(match.capture_count):
            capture = match.captures[index]
            start = self.lib.ts_node_start_byte(capture.node)
            end = self.lib.ts_node_end_byte(capture.node)
            name = self.value(query, capture.index, capture=True)
            output.append((start, end, name, source[start:end].decode('utf-8')))
        return output

    def predicates(self, query, pattern):
        count = U32()
        steps = self.lib.ts_query_predicates_for_pattern(query, pattern, C.byref(count))
        output, current = [], []
        for index in range(count.value):
            step = steps[index]
            if step.type == 0:
                output.append(current)
                current = []
            else:
                current.append((step.type, step.value_id))
        return output

    def evaluate(self, query, match, source):
        captures = self.captures(query, match, source)
        properties = {}
        for steps in self.predicates(query, match.pattern_index):
            command = self.value(query, steps[0][1])
            if command == 'set!':
                key = self.value(query, steps[1][1])
                properties[key] = self.value(query, steps[2][1]) if len(steps) > 2 else True
                continue
            def values(step):
                if step[0] == 2:
                    return [self.value(query, step[1])]
                name = self.value(query, step[1], capture=True)
                return [text for _, _, capture, text in captures if capture == name]
            left = values(steps[1])
            if command in ['match?', 'not-match?']:
                pattern = values(steps[2])[0]
                result = all(re.search(pattern, text) is not None for text in left)
                if command == 'not-match?': result = not result
            elif command in ['eq?', 'not-eq?']:
                right = values(steps[2])
                result = all(a == b for a in left for b in right)
                if command == 'not-eq?': result = not result
            elif command in ['any-of?', 'not-any-of?']:
                choices = {self.value(query, step[1]) for step in steps[2:]}
                result = all(text in choices for text in left)
                if command == 'not-any-of?': result = not result
            else:
                raise RuntimeError('Unsupported query predicate: ' + command)
            if not result: return False, properties
        return True, properties

    def run_query(self, query, node, source, ordered):
        cursor = self.lib.ts_query_cursor_new()
        self.lib.ts_query_cursor_exec(cursor, query, node)
        match, selected = Match(), U32()
        output, valid = [], {}
        try:
            while True:
                available = self.lib.ts_query_cursor_next_capture(cursor, C.byref(match), C.byref(selected)) if ordered else self.lib.ts_query_cursor_next_match(cursor, C.byref(match))
                if not available: break
                if match.id not in valid:
                    valid[match.id] = self.evaluate(query, match, source)
                accepted, properties = valid[match.id]
                if not accepted:
                    self.lib.ts_query_cursor_remove_match(cursor, match.id)
                    continue
                captures = self.captures(query, match, source)
                if ordered:
                    output.append((captures[selected.value], match.pattern_index))
                else:
                    output.append((captures, properties, match.pattern_index))
            return output
        finally:
            self.lib.ts_query_cursor_delete(cursor)

    def layer(self, language, source, ranges, depth):
        parser = self.lib.ts_parser_new()
        if not self.lib.ts_parser_set_language(parser, self.languages[language]):
            raise RuntimeError('Grammar ABI rejected: ' + language)
        if ranges is not None:
            lines = [-1] + [index for index, byte in enumerate(source) if byte == 10]
            def point(offset):
                row = bisect.bisect_left(lines, offset) - 1
                return Point(row, offset - lines[row] - 1)
            included = (Range * len(ranges))(*(Range(point(start), point(end), start, end) for start, end in ranges))
            if not self.lib.ts_parser_set_included_ranges(parser, included, len(ranges)):
                raise RuntimeError('Invalid included ranges')
        tree = self.lib.ts_parser_parse_string(parser, None, source, len(source))
        node = self.lib.ts_tree_root_node(tree)
        query_path = ROOT / ('html/languages/html' if language == 'html' else 'languages/' + language)
        highlights = self.query(language, query_path / 'highlights.scm')
        try:
            raw = self.run_query(highlights, node, source, ordered=True)
            records = [dict(start=start, end=end, capture=name, language=language, depth=depth, pattern=pattern, ordinal=index) for index, ((start, end, name, text), pattern) in enumerate(raw)]
            injection_path = query_path / 'injections.scm'
            injections = []
            if injection_path.exists():
                query = self.query(language, injection_path)
                try:
                    injections = self.run_query(query, node, source, ordered=False)
                finally:
                    self.lib.ts_query_delete(query)
            return records, injections, bool(self.lib.ts_node_has_error(node))
        finally:
            self.lib.ts_query_delete(highlights)
            self.lib.ts_tree_delete(tree)
            self.lib.ts_parser_delete(parser)


def safe_write(path, data):
    data = data.encode('utf-8') if isinstance(data, str) else data
    if bytes([111, 120, 99]) in data.lower():
        raise RuntimeError('Forbidden byte sequence: output rejected')
    path.write_bytes(data)


def collect(reference, source):
    queue = [('php', None, 0)]
    records, layers, skipped = [], [], []
    while queue:
        language, ranges, depth = queue.pop(0)
        rows, injections, error = reference.layer(language, source, ranges, depth)
        records.extend(rows)
        layers.append(dict(language=language, ranges=ranges, depth=depth, parse_error=error, capture_count=len(rows)))
        combined = {}
        for captures, properties, pattern in injections:
            content = [(start, end) for start, end, name, text in captures if name == 'injection.content']
            names = [text for start, end, name, text in captures if name == 'injection.language']
            name = properties.get('injection.language', names[0] if names else '').lower()
            if name not in reference.languages:
                skipped.append(dict(language=name, ranges=content, pattern=pattern, depth=depth + 1))
            elif properties.get('injection.combined'):
                combined.setdefault(name, []).extend(content)
            else:
                queue.append((name, content, depth + 1))
        queue.extend((name, sorted(set(ranges)), depth + 1) for name, ranges in combined.items())
    # C capture order is retained within each layer. Zed merges layers by
    # start byte, descending end byte, then injection depth.
    records.sort(key=lambda row: (row['start'], -row['end'], row['depth'], row['ordinal']))
    return records, layers, skipped


def main():
    parser = argparse.ArgumentParser(description='Capture the host PHP grammar and each injected PHPDoc or HTML layer.')
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('sources', nargs='+', type=Path)
    args = parser.parse_args()
    build()
    reference = Reference()
    args.output.mkdir(parents=True, exist_ok=True)
    for path in args.sources:
        source = path.read_bytes()
        records, layers, skipped = collect(reference, source)
        header = {"source": {"sha256": hashlib.sha256(source).hexdigest(), "byteLength": len(source)}}
        rows = [f"{row['start']}\t{row['end']}\t{row['capture']}\n" for row in records]
        safe_write(args.output / (path.name + '.tsv'), '# ' + json.dumps(header, separators=(',', ':')) + '\n' + ''.join(rows))


if __name__ == '__main__':
    main()
