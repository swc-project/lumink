class X: pass
class Y: pass
class Left(X, Y):
    def method(self): pass
class Right(Y, X): pass
class Broken(Left, Right): pass
broken = Broken()
broken.method()
class Duplicated(Left, Left): pass
duplicated = Duplicated()
duplicated.method()
