abstract class AbstractBase {
  abstract readonly value: number;
  abstract method(): void;
}

declare const abstractValue: AbstractBase;
abstractValue.value;
abstractValue.method();

/** @deprecated use current instead */
function legacy() {}
legacy();

let mutable = 1;
mutable = 2;
