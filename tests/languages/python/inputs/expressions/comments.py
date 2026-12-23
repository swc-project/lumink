#!/usr/bin/env python3
# NOTE: comments retain TODO and FIXME tags.
value = 1  # type: int
items = []  # type: List[tuple[str, int]]
ignored = missing  # type: ignore  # ordinary tail
function = callback  # type: (str, *Any) -> None
# type:
# type: # not an annotation

invoke(  # arguments
    *items,  # keywords
    **options,
)
