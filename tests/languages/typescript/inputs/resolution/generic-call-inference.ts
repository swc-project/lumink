interface Result {
  readonly value: number;
  invoke(): void;
}

declare function identity<T>(value: T): T;

const inferred = identity({
  value: 1,
  invoke() {},
});

inferred.value;
inferred.invoke();

function constrained<T extends Result>(value: T) {
  value.value;
  value.invoke();
}
