## Documentation

The code is the source of truth. Document only what the code doesn't make
clear, such as a constraint, an invariant, or the reason for a design choice.
Keep it brief.

- Prefer rustdoc over standalone documentation. Use `//!` to explain the purpose
  of a crate or module and `///` to describe what callers can rely on.
- Use `//` to explain why a particular approach is necessary. Leave the change
  history to Git.
- Document each fact once, near the code it describes.
- Never include details that are likely to go stale, such as figures, version
  numbers, external references, or commit hashes.
- Prefer runnable doctests for API examples.
- Do not edit the root `README.md` unless the user explicitly asks you to.

## Language test inputs

Use as few files as practical to cover the language's highlighting behavior.
Limit `tests/languages/<language>/inputs/` to 100 files across all variants.

- Prefer official upstream tests and real-world code from different packages.
  Prioritize token kinds, AST node kinds, and parent-child pairs missing
  from the corpus. For equal coverage, choose shorter files.
- Keep each upstream test case in its own file whenever practical.
- Cover syntax, contextual ambiguities, Unicode, CRLF, and error recovery.
  Test dialects, name binding, type inference, and depth limits where applicable.
- Fill gaps with focused examples. Isolate cases that could mask others.
  Use the smallest example that reliably reproduces each regression.
