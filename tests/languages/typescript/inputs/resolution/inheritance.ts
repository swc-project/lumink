class Base {
  readonly item = 1;
  static readonly total = 1;
  async run() {}
}

class Derived extends Base {}

new Derived().item;
Derived.total;
new Derived().run();
Derived.prototype.item;

interface Parent<T> {
  readonly value: T;
  invoke(): void;
}

interface Child<T> extends Parent<T> {}
declare const child: Child<string>;
child.value;
child.invoke();
