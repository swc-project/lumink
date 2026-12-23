from collections.abc import Callable

def compose[T: (str, bytes), *Args](
    encode: Callable[[T], bytes],
    load: Callable[[*Args], T],
) -> Callable[[*Args], bytes]: ...
