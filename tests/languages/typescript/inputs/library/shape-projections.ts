declare const callbacks: (() => void)[];
for (const callback of callbacks) callback();
callbacks.forEach(callback => callback());
declare const entries: readonly (readonly [() => void, string])[];
for (const [getValue, key] of entries) getValue();

interface State {
    readonly encoding: string;
    readonly context: string;
    readonly annotations: string;
    readonly checks: string;
}
type Box<T> = { value: T };
function modify<A extends State>(state: A, visit: (d: { [P in keyof A]: Box<A[P]> }) => void): A {
    return state;
}
function update<A extends State>(state: A) {
    modify(state, d => {
        d.encoding.value;
        d.context.value;
        d.annotations.value = d.annotations.value;
        d.checks.value;
    });
}
