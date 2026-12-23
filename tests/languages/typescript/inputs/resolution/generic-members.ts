type ReadonlyRecord = { readonly item: number };

interface Box<T> {
  value: T;
}

declare const boxed: Box<ReadonlyRecord>;
boxed.value.item;

interface CallableBox<T> {
  (value: T): void;
  current: T;
}

declare const callable: CallableBox<ReadonlyRecord>;
callable;
callable(callable.current);
callable.current.item;
