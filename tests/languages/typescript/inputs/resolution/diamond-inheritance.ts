interface Root { callback: () => void }
interface A0 extends Root {}
interface B0 extends Root {}
interface Join0 extends A0, B0 {}
interface A1 extends Join0 {}
interface B1 extends Join0 {}
interface Join1 extends A1, B1 {}
interface A2 extends Join1 {}
interface B2 extends Join1 {}
interface Join2 extends A2, B2 {}
interface A3 extends Join2 {}
interface B3 extends Join2 {}
interface Join3 extends A3, B3 {}
interface A4 extends Join3 {}
interface B4 extends Join3 {}
interface Join4 extends A4, B4 {}
interface A5 extends Join4 {}
interface B5 extends Join4 {}
interface Join5 extends A5, B5 {}
declare const obj: Join5;
obj.callback();
obj.missing;
