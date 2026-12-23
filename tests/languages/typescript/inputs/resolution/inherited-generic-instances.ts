interface Base<T> {
  value: T;
}

interface Callable extends Base<() => void> {}
interface Plain extends Base<string> {}

declare const callable: Callable;
declare const plain: Plain;
callable.value();
plain.value;
callable.value;
