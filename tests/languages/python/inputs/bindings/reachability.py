"""Bounded reachability with structural declarations and complete semantic output."""

import sys
from typing import TYPE_CHECKING


class Known:
    def value(self, item: int) -> int:
        return item


known = Known()
known_result = known.value(1)


if False:
    HIDDEN = 1
    print(HIDDEN)
    hidden_class = Known

    class DeadClass:
        def method(self, item: Known) -> Known:
            return item

    def dead_function(item: Known, count: int = 1) -> Known:
        return item


hidden_reference = HIDDEN
dead_class_reference = DeadClass
dead_function_reference = dead_function


if sys.version_info >= (3, 15) and sys.platform == "linux":
    LIVE = Known
    live_instance = Known()
else:
    DEAD = Known
    print(DEAD)
    dead_instance = Known()

live_reference = LIVE
dead_reference = DEAD
live_member = live_instance.value(2)


if False:
    outer_disabled = len([1])
    if False:
        NESTED = Known
        print(NESTED)
    else:
        inner_disabled = str(3)
else:
    reachable_builtin = len([1, 2])


if TYPE_CHECKING:
    from collections.abc import Iterator as CheckingIterator
    from typing import Callable as CheckingCallable
    checking_value: CheckingIterator[int]
else:
    RUNTIME_ONLY = 1
    print(RUNTIME_ONLY)

checking_reference = CheckingIterator
checking_callable_reference = CheckingCallable
runtime_reference = RUNTIME_ONLY
