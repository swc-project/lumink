from dataclasses import dataclass

@dataclass
class Move:
    x: int
    y: int

def distance(command):
    match command:
        case Move(x=0, y=n) | Move(x=n, y=0) if n > 0:
            return n
        case 1 + 2j:
            return 0
        case _:
            return None
