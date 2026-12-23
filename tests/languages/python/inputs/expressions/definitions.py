# Definitions and declaration headers.
from collections.abc import Callable

@cache
@tools.trace(level=2)
class Service(Base, package.Mixin, metaclass=Factory):
    """A service with an attributed method."""

    @classmethod
    def build(cls, name: str, /, count: int = 2, *, active=True, **options) -> "Service":
        return cls(name, count=count)

    async def run(self, item: list[str], *items: bytes, flag: bool = False) -> None:
        self.value = item
        await self.emit(item, flag=flag)

    def __len__(self):
        return len(self.value)


def transform(value: int | None = None, callback: Callable[[int], str] = str) -> tuple[int, str]:
    return (1, callback(value))


class Derived(build_base(key=some_value), package.Base):
    pass
