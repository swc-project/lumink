for (const top of []) {
  top;
}

{
  const block = 1;
  block;
}

function outer(parameter: number) {
  const inner = 1;
  class Local<T> {}
  function nested() {}
  parameter;
  inner;
  nested();
}
