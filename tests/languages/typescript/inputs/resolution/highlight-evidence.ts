function closure<T>(value: T) {
    return () => value;
}
const genericCallback = closure(1);
genericCallback();

function namedClosure() {
    return body;
    function body() {}
}
const namedCallback = namedClosure();
namedCallback();

function contextual(callback: (run: () => void) => void) {}
contextual(run => run());
function defaulted(run = namedCallback) {
    run();
}

class Base {
    readonly common = 1;
}
class Left extends Base {
    readonly tag = "left";
    readonly inner = { run() {} };
}
class Right extends Base {
    readonly tag = "right";
    readonly alternative = 1;
}
function dispatch(value: Left | Right) {
    value.common;
    switch (value.tag) {
        case "left": return value.inner.run();
        case "right": return value.alternative;
    }
}

function primitive(value: string | (() => string)): string {
    if (typeof value === "string") return value;
    return value();
}

class Settings {
    constructor(readonly listener: () => void) {}
    run() {
        const self = this;
        self.listener();
    }
}

function overloads() {
    function overload(value: string): string;
    function overload(value: number): number;
    function overload(value: string | number) { return value; }
    return overload(1);
}
type Index = { [key: string]: number };
