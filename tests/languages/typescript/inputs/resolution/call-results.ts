interface Result {
  readonly value: number;
  invoke(): void;
}

interface Factory {
  (): Result;
  new (): Result;
}

declare const factory: Factory;
factory().value;
factory().invoke();
new factory().value;
new factory().invoke();

interface Box<T> {
  get(): T;
}

declare const box: Box<Result>;
box.get().value;
box.get().invoke();

class LocalResult {
  readonly value = 1;
}

const make = () => new LocalResult();
make().value;
