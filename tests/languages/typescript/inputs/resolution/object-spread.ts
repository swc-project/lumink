interface Source {
  readonly value: number;
  method(): void;
}

declare const source: Source;
const copy = { ...source };
copy.value;
copy.method();

const methods = { member() {} };
const values = { member: 1 };

const methodLast = { ...values, ...methods };
methodLast.member;

const valueLast = { ...methods, ...values };
valueLast.member;

const explicitLast = { ...methods, member: 1 };
explicitLast.member;

const spreadLast = { member: 1, ...methods };
spreadLast.member;

type UnionSource = { left(): void } | { right(): void };
declare const unionSource: UnionSource;
const unionCopy = { ...unionSource };
unionCopy.left;
unionCopy.right;
