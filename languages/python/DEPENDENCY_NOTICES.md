# Python source notices

Ruff provides the parser, syntax tree, and text offsets. Lumink implements
semantic highlighting independently, using Pyrefly's public behavior as
a reference and typeshed as the basis for its library declarations.
Neither the Pyrefly server nor the typeshed source tree is required at runtime.

The package includes [Pyrefly's MIT notice](PYREFLY-LICENSE.txt) and
[typeshed's Apache-2.0 license](TYPESHED-LICENSE.txt).

The `queue.py` fixture is an unmodified copy of CPython's `Lib/queue.py`.
The [CPython license](CPYTHON-LICENSE.txt) accompanies this file.
