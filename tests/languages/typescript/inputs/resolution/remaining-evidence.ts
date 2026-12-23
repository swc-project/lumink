function source(): { key: boolean; detail: number } { return { key: true, detail: 2 }; }
let key = false;
({ key } = source());
const { detail: alias } = source();
const { key: picked } = source();

let run = (task: () => void) => task();
run = callback => callback();

interface Item<T> { readonly key: T }
type Listener<T> = (record: T) => void;
class Base<T> { constructor(public name: string, readonly listener?: Listener<Item<T>>) {} }
class Child extends Base<string> {}
new Child("work", record => { record.key; });

interface Link { readonly transformation: number }
declare const links: readonly [Link, ...Link[]];
links[0].transformation;

interface Literal { readonly tag: "literal"; readonly payload: string }
interface Empty { readonly tag: "empty" }
declare function input(): unknown;
declare function isVariant(value: unknown): value is Literal | Empty;
const value = input();
if (isVariant(value)) {
    value.tag === "literal" ? value.payload : undefined;
}

interface Tracker { run(): void }
class Concrete implements Tracker {
    readonly inner?: Tracker;
    run() {}
}
function search(value: Tracker | undefined) {
    while (value instanceof Concrete) {
        value = value.inner;
    }
}
