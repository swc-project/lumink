# Imports and control flow.
import os.path as path
from ..package.module import thing as local, OTHER

async def consume(source):
    global STATE
    async for item in source:
        if item is None:
            continue
        elif item not in ignored:
            yield item
        else:
            break
    try:
        with manager() as resource:
            assert resource.ready, "ready"
            del resource.value
    except ValueError as error:
        raise RuntimeError(str(error)) from error
    finally:
        pass
    return True if STATE else False

match value:
    case {"name": name, "items": [first, *rest]}:
        result = name
    case _:
        result = None
