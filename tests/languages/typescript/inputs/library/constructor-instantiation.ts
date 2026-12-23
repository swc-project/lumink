declare class Box<T> { get(): T; }
const direct = new Box<() => void>();
const callback = direct.get();
callback();
const Alias = Box;
const viaAlias = new Alias<{ run(): void }>();
viaAlias.get().run();
namespace Local { export class Holder<T> { get(): T { throw 0; } } }
const viaNamespace = new Local.Holder<() => void>();
const nested = viaNamespace.get();
nested();
