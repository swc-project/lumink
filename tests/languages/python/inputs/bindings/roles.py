"""Representative Python 3.15 source for a complete LSP document response."""

import collections.abc
import math as maths
import sys
from enum import Enum
from typing import Callable, Final, NamedTuple, Protocol, TypeVar


LIMIT: Final = 16
plain = 42
floating = 1.25e3
imaginary = 2j
名字 = "value 😀"
escaped = "first\nsecond\t\u03bb"
raw = r"first\nsecond"
binary = b"bytes\x41\n"
formatted = f"{名字!r:>{LIMIT}}"
template = t"hello {名字!s}"
printf = "item %s: %04d %%" % (名字, LIMIT)

type Pair[T = str] = tuple[T, T]
T = TypeVar("T")


class Mode(Enum):
    READY = "ready"
    STOPPED = "stopped"


class Record(NamedTuple):
    name: str
    count: int = 0


class Sink(Protocol):
    def write(self, value: str, /) -> int: ...


class Store[T]:
    marker = "store"

    def __init__(self, value: T) -> None:
        self.value = value
        self.history: list[T] = [value]

    @property
    def latest(self) -> T:
        return self.value

    @staticmethod
    def identity(value: T) -> T:
        return value

    @classmethod
    def build(cls, value: T) -> "Store[T]":
        return cls(value)

    def update(self, value: T, *, record: bool = True) -> T:
        previous = self.value
        self.value = value
        if record:
            self.history.append(value)
        return previous


def apply[T](value: T, function: Callable[[T], T], /, *rest: T, **named: T) -> T:
    accumulator = function(value)
    for item in rest:
        accumulator = function(item)
    for key, item in named.items():
        print(key, item)
    return accumulator


def outer(start: int):
    current = start

    def advance(step: int = 1) -> int:
        nonlocal current
        current += step
        return current

    return advance


async def receive(stream):
    async for item in stream:
        await item.wait()
        yield item


def summarize(values: list[int]) -> str:
    total = sum(value for value in values if value > 0)
    indexed = {index: value for index, value in enumerate(values)}
    first, *remaining = values
    projector = lambda value: value + first
    selected = [projector(value) for value in remaining]
    match indexed:
        case {0: head, **tail} if head > 0:
            return f"{head=} {tail!r} {selected} {total}"
        case _:
            return "empty"


def read_pair(path: str):
    try:
        with open(path) as handle:
            line = handle.readline()
        with open(path) as (left, right):
            return left, right, line
    except (OSError, ValueError) as error:
        raise RuntimeError("read failed") from error
    finally:
        print("finished")


if sys.version_info >= (3, 15) and sys.platform == "linux":
    active = True
else:
    inactive = False

store = Store(plain)
old = store.update(7, record=False)
result = maths.sqrt(store.latest)
status = Mode.READY
record = Record(名字, count=LIMIT)
annotations = collections.abc.Iterable[int]
unresolved.attribute
