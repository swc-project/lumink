namespace Space {
  export interface Shape {
    readonly size: number;
    invoke(): void;
  }
  export const value = 1;
  export function work() {}
}

let item: Space.Shape;
Space.value;
Space.work();
item.size;
item.invoke();

class Box {
  static readonly count = 0;
  readonly value = 1;
  async method() {}
}

Box.count;
new Box().value;
new Box().method();

const callback = () => {};
const object = { property: 1, callback, method() {} };
object.property;
object.callback;
object.callback();
object.method;
