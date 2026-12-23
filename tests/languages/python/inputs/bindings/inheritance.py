class A:
    class member: pass
class B(A): pass
class C(A):
    def member(self): pass
class D(B, C): pass
class Base:
    def member(self): pass
class Local(Base):
    member = unknown
diamond = D()
local = Local()
diamond.member()
local.member()
