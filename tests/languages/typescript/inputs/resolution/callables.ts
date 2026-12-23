type Fn = (value: number) => number;
declare const typed: Fn;
const direct = (value: number) => value;
const constructed = class Example {};
type Maybe = Fn | { tag: string };
declare const maybe: Maybe;
typed(1); direct(1); new constructed(); maybe();
