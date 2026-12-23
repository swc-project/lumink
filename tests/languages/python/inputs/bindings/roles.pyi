"""Python stubs retain declarations, overloads, generics, and string annotations."""

from collections.abc import Iterator
from typing import ClassVar, Final, Protocol, overload

VERSION: Final[str]

type Result[T = bytes] = tuple[T, int]


class Reader(Protocol):
    def read(self, count: int = ...) -> bytes: ...


class Buffer[T]:
    capacity: ClassVar[int]
    value: T

    def __init__(self, value: T) -> None: ...
    def __iter__(self) -> Iterator[T]: ...

    @property
    def current(self) -> T: ...

    @classmethod
    def empty(cls) -> "Buffer[T]": ...


@overload
def convert(value: str) -> bytes: ...
@overload
def convert(value: bytes) -> str: ...


def consume[T](reader: Reader, default: T, /) -> Result[T]: ...
