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
