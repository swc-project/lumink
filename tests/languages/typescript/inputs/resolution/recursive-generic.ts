type Tree = Leaf | Branch;
class Leaf {}
class Branch<T extends Tree = Tree> {}
