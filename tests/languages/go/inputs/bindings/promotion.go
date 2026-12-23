package sample
type A struct{}
func (A) Found() {}
type C0 struct { A }
type L0 struct{}
type R0 struct{}
type C1 struct { C0 }
type L1 struct { L0; R0 }
type R1 struct { L0; R0 }
type C2 struct { C1 }
type L2 struct { L1; R1 }
type R2 struct { L1; R1 }
type C3 struct { C2 }
type L3 struct { L2; R2 }
type R3 struct { L2; R2 }
type C4 struct { C3 }
type L4 struct { L3; R3 }
type R4 struct { L3; R3 }
type C5 struct { C4 }
type L5 struct { L4; R4 }
type R5 struct { L4; R4 }
type C6 struct { C5 }
type L6 struct { L5; R5 }
type R6 struct { L5; R5 }
type C7 struct { C6 }
type L7 struct { L6; R6 }
type R7 struct { L6; R6 }
type C8 struct { C7 }
type L8 struct { L7; R7 }
type R8 struct { L7; R7 }
type C9 struct { C8 }
type L9 struct { L8; R8 }
type R9 struct { L8; R8 }
type C10 struct { C9 }
type L10 struct { L9; R9 }
type R10 struct { L9; R9 }
type C11 struct { C10 }
type L11 struct { L10; R10 }
type R11 struct { L10; R10 }
type C12 struct { C11 }
type L12 struct { L11; R11 }
type R12 struct { L11; R11 }
type Outer struct { L12; C12 }
func test(x Outer) { x.Found() }
type MethodBase interface { Found() }
type Left interface { MethodBase }
type Right interface { MethodBase }
type Both interface { Left; Right }
func call(x Both) { x.Found() }
