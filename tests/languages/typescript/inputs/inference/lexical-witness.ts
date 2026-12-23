#!/usr/bin/env node
import type { Item } from "./item";
export function show(number: number, label = "if 7") {
  /* return 7 */
  if (true && number > 0x10) {
    return `number ${number} ${label}`;
  }
  return null;
}
const flags = { return: false, number: 1_000n, type: /return[0-9]+/gi };
flags?.return;
class Child extends Parent { read() { return super.read() + this.value; } }
type Pair = [number, string];
type Box<T> = { value: T };
type Deep = Box<Box<number>>;
const compare = 7 < 8;
const ratio = 8 / 2;
const radix = [0b10, 0o7, 1e3];
type Enabled = true;
type NoResult = void;
void radix;
const undefined = 0;
undefined;
