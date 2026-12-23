from typing import Protocol, overload

type Pair[T] = tuple[T, T]

class Factory[T](Protocol):
    @overload
    def make(self, value: str = ...) -> Pair[T]: ...

def choose(arg: str | None = None, *items: int, **opts: str):
    text = f"{arg!s:>{len(items)}}"
    template = t"hello {arg}"
    for value in items:
        if value not in (0, 1):
            yield value
    match arg:
        case {"key": item, **rest}:
            return item
        case [first, *_]:
            return first
