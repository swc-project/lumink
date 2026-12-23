import type { Input as Data } from "./input";
export interface Reader<T> {
  value?: T;
  read(value: T): T;
  <U>(value: U): U;
}
export type Pair<T> = [left: T, right?: T];
type Callback = (value: number) => string;
export class Box<T> {
  readonly value: T;
  constructor(value: T) { this.value = value; }
  read(): T { return this.value; }
}
const identity = (value: number) => value;
