"""Binding and declaration edge cases; complete server output is authoritative."""

from typing import (
    Callable as LibraryCallable,
    ClassVar as LibraryClassVar,
    Final as LibraryFinal,
    TypeVar as LibraryTypeVar,
)
from absent_package import action as imported_action
import absent_package.tools as imported_tools


# Distinct UTF-8 spellings share normalized binding identities.
Key = 1
Key += 1
ﬀ = len
normalized_function = ff
Ⅳ = "four"
roman = IV


class Ｌocal:
    def run(self, value: int) -> int:
        return value


normalized_instance = Local()
normalized_result = normalized_instance.run(Key)


def local_function(value: int) -> int:
    return value


def f(value: int) -> int:
    return value


f = f
function_alias = local_function
class_alias = Local
function_result = function_alias(3)
instance = class_alias()
member_result = instance.run(4)
rebound_result = f(5)

SCALAR = 1
left = right = SCALAR
first, second = left, right
*HEAD, TAIL = (first, second, 3)
lowercase = first
CAPITALIZED = lowercase
chained_result = CAPITALIZED


def forward_shadow():
    before = len
    len = lambda item: item
    after = len([1, 2])
    return before, after


def parameter_shadow(list, TypeVar):
    return list(), TypeVar("ordinary call")


lambda_shadow = lambda len: len
lambda_factory = lambda value: value
lambda_result = lambda_factory(6)
blocked_builtin = lambda_shadow(local_function)


def loop_prior(values: list[int]):
    target = local_function
    for target in values:
        seen = target
    return target, seen


def branch_first(choice: bool):
    if choice:
        selected = local_function
        first_only = Local
    else:
        selected = Local
        other_only = local_function
    return selected, first_only, other_only


def delete_binding():
    temporary = local_function
    del temporary
    deleted_reference = temporary
    return deleted_reference


outer_function = local_function


class Generic[T]:
    outer_function = 0
    declared: LibraryClassVar[int] = 1
    token = T

    def __init__(self, value: T) -> None:
        self.value = value

    def use(self, value: T) -> T:
        outer_function(1)
        return value

    def shadow[T](self, value: T) -> T:
        return value


def generic_function[T](value: T) -> T:
    annotation_alias: LibraryCallable[[T], T] = lambda argument: argument
    return annotation_alias(value)


global_target = local_function


def nested_global(change: bool):
    if change:
        global global_target
    global_target = local_function
    return global_target


def enclosing():
    captured = local_function

    def nested_nonlocal(change: bool):
        if change:
            nonlocal captured
        captured = local_function
        return captured

    return nested_nonlocal


class Properties:
    @property
    def value(self) -> int:
        return 7

    def read(self) -> int:
        return self.value


property_instance = Properties()
property_result = property_instance.value


def custom_property(function):
    return function


property = custom_property


class ShadowedProperty:
    @property
    def value(self) -> int:
        return 8


shadowed_instance = ShadowedProperty()
shadowed_result = shadowed_instance.value


class TypeVar:
    def __init__(self, name: str) -> None:
        self.name = name


fake_type_parameter = TypeVar("Ordinary")
Real = LibraryTypeVar("Real")
TAG: LibraryFinal[str] = "tag"
type Alias[T] = tuple[T, T]

unknown = imported_action()
unknown_result = unknown()
unknown_member = unknown.run()
imported_result = imported_tools.run()
