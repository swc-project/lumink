interface Box<T> { readonly value: T; map(input: T): Box<T>; }
class Service { static readonly count = 0; async run(input: Box<string>) { return this.count + input.value; } }
const local = new Service(); local.run;
