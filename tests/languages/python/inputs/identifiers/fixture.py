"""Small Python capture reference with overlapping syntax and semantic roles."""
import pathlib as path
from typing import Sequence

LIMIT = 12
missing = unresolved_call("line\n", 3.5, True, None)

@classmethod
def build(cls, item: str = "a\tb", *args, **kwargs) -> list[str]:
    result = [value.upper() for value in item if value]
    return result

class Reader(Base):
    """Reader documentation."""
    def __init__(self, value: str):
        self.value = value

    @property
    def name(self):
        return f"value={self.value!r:>8}"

value = Reader("x")
value.name
path.Path("thing")
match value:
    case None:
        pass
    case _:
        print(LIMIT)

café = r"literal\n"
choice = lambda x: x if x is not None else 0
matrix = a @ b
