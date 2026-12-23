# Decorators, definitions and multi-line contexts.
@factory.make(level=2)
class Container(Base):
    """First class docstring."""
    answer = 42
    """Attribute documentation."""

    def __init__(self, item: "Item" = make_default()):
        self.item = item
        """Field documentation."""
        self.__doc__

    @staticmethod
    def check(value: list[int], *, default=None):
        return isinstance(value, Sequence) and len(value) > 0

selected = lambda arg=make_default(): arg
item = Container(1)
item.run(key="a\nb", value=item.VALUE)
text = f"value={item!r:>{width}} and {item.name}"
raw = rf"path\n{item}"
try:
    raise ValueError("bad")
except ValueError as error:
    print(error)
