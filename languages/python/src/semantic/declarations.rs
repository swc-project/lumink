//! Resolve built-ins only after checking local bindings. Spelling and
//! capitalization alone cannot establish which declaration a name refers to.

use super::{DEFAULT_LIBRARY, Fact, Kind};

pub(super) fn lookup(module: &str, name: &str) -> Option<Fact> {
    let kind = match module {
        "builtins" => match name {
            "abs" | "aiter" | "all" | "anext" | "any" | "ascii" | "bin" | "breakpoint"
            | "callable" | "chr" | "compile" | "delattr" | "dir" | "divmod" | "eval" | "exec"
            | "format" | "getattr" | "globals" | "hasattr" | "hash" | "hex" | "id" | "input"
            | "isinstance" | "issubclass" | "iter" | "len" | "locals" | "max" | "min" | "next"
            | "oct" | "open" | "ord" | "pow" | "print" | "repr" | "round" | "setattr"
            | "sorted" | "sum" | "vars" | "__import__" | "__build_class__" => Kind::Function,
            "bool"
            | "bytearray"
            | "bytes"
            | "classmethod"
            | "complex"
            | "dict"
            | "enumerate"
            | "filter"
            | "float"
            | "frozenset"
            | "int"
            | "list"
            | "map"
            | "memoryview"
            | "object"
            | "property"
            | "range"
            | "reversed"
            | "set"
            | "slice"
            | "staticmethod"
            | "str"
            | "super"
            | "tuple"
            | "type"
            | "zip"
            | "ArithmeticError"
            | "AssertionError"
            | "AttributeError"
            | "BaseException"
            | "BaseExceptionGroup"
            | "BlockingIOError"
            | "BrokenPipeError"
            | "BufferError"
            | "BytesWarning"
            | "ChildProcessError"
            | "ConnectionAbortedError"
            | "ConnectionError"
            | "ConnectionRefusedError"
            | "ConnectionResetError"
            | "DeprecationWarning"
            | "EOFError"
            | "EncodingWarning"
            | "Exception"
            | "ExceptionGroup"
            | "FileExistsError"
            | "FileNotFoundError"
            | "FloatingPointError"
            | "FutureWarning"
            | "GeneratorExit"
            | "ImportError"
            | "ImportWarning"
            | "IndentationError"
            | "IndexError"
            | "InterruptedError"
            | "IsADirectoryError"
            | "KeyError"
            | "KeyboardInterrupt"
            | "LookupError"
            | "MemoryError"
            | "ModuleNotFoundError"
            | "NameError"
            | "NotADirectoryError"
            | "NotImplementedError"
            | "OSError"
            | "OverflowError"
            | "PendingDeprecationWarning"
            | "PermissionError"
            | "ProcessLookupError"
            | "PythonFinalizationError"
            | "RecursionError"
            | "ReferenceError"
            | "ResourceWarning"
            | "RuntimeError"
            | "RuntimeWarning"
            | "StopAsyncIteration"
            | "StopIteration"
            | "SyntaxError"
            | "SyntaxWarning"
            | "SystemError"
            | "SystemExit"
            | "TabError"
            | "TimeoutError"
            | "TypeError"
            | "UnboundLocalError"
            | "UnicodeDecodeError"
            | "UnicodeEncodeError"
            | "UnicodeError"
            | "UnicodeTranslateError"
            | "UnicodeWarning"
            | "UserWarning"
            | "ValueError"
            | "Warning"
            | "ZeroDivisionError" => Kind::Class,
            "Ellipsis" | "NotImplemented" | "copyright" | "credits" | "exit" | "help"
            | "license" | "quit" | "IOError" | "EnvironmentError" => Kind::Variable,
            _ => return None,
        },
        "typing" | "typing_extensions" => match name {
            "TypeVar" | "TypeVarTuple" | "ParamSpec" | "Generic" | "Protocol" | "NamedTuple"
            | "TypedDict" | "Any" | "Callable" | "Final" | "ClassVar" | "Iterator" | "Iterable"
            | "Optional" | "Union" | "Literal" | "Self" | "TypeAlias" | "Never" | "NoReturn"
            | "Concatenate" | "Required" | "NotRequired" | "ReadOnly" | "Sequence" | "Mapping"
            | "MutableMapping" | "Set" | "Collection" => Kind::Class,
            "cast"
            | "overload"
            | "final"
            | "runtime_checkable"
            | "assert_type"
            | "assert_never"
            | "reveal_type"
            | "get_args"
            | "get_origin"
            | "get_type_hints"
            | "no_type_check"
            | "dataclass_transform"
            | "override" => Kind::Function,
            "TYPE_CHECKING" => {
                return Some(Fact {
                    kind: Kind::Variable,
                    modifiers: DEFAULT_LIBRARY,
                });
            }
            _ => return None,
        },
        "collections.abc"
            if matches!(
                name,
                "Iterator"
                    | "Iterable"
                    | "Callable"
                    | "Sequence"
                    | "Mapping"
                    | "MutableMapping"
                    | "Set"
                    | "Collection"
            ) =>
        {
            return lookup("typing", name);
        }
        "enum" if matches!(name, "Enum" | "IntEnum" | "StrEnum" | "Flag" | "IntFlag") => {
            return Some(Fact::new(Kind::Class));
        }
        "collections" if name == "deque" => return Some(Fact::new(Kind::Class)),
        "heapq"
            if matches!(
                name,
                "heappush"
                    | "heappop"
                    | "heapify"
                    | "heapreplace"
                    | "heappushpop"
                    | "merge"
                    | "nlargest"
                    | "nsmallest"
            ) =>
        {
            return Some(Fact::new(Kind::Function));
        }
        "time" if matches!(name, "monotonic" | "time" | "perf_counter" | "sleep") => {
            return Some(Fact::new(Kind::Function));
        }
        "_queue" if matches!(name, "Empty" | "SimpleQueue") => return Some(Fact::new(Kind::Class)),
        "threading"
            if matches!(
                name,
                "Lock"
                    | "RLock"
                    | "Condition"
                    | "Semaphore"
                    | "BoundedSemaphore"
                    | "Thread"
                    | "Event"
            ) =>
        {
            return Some(Fact::new(Kind::Class));
        }
        "types" if name == "GenericAlias" => return Some(Fact::new(Kind::Class)),
        "types" if name == "new_class" => return Some(Fact::new(Kind::Function)),
        "math"
            if matches!(
                name,
                "sqrt" | "sin" | "cos" | "floor" | "ceil" | "isfinite" | "isinf" | "isnan"
            ) =>
        {
            return Some(Fact::new(Kind::Function));
        }
        _ => return None,
    };
    Some(Fact {
        kind,
        modifiers: DEFAULT_LIBRARY,
    })
}
