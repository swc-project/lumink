class Box {}

interface CallableWithProperty {
  (): void;
  tag: string;
}

interface Holder {
  callback: () => void;
  callable: CallableWithProperty;
  ctor: typeof Box;
}

declare const value: CallableWithProperty;
declare const holder: Holder;

value;
value();
holder.callback;
holder.callback();
holder.callable;
holder.callable();
holder.ctor;
new holder.ctor();

function accept(ctor: new () => Box, callback: () => void) {
  ctor;
  callback();
}
