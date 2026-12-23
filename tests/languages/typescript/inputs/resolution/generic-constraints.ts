interface Context {
    readonly optional: boolean;
    readonly mutable: boolean;
    readonly defaulted: boolean;
    readonly notes: string;
}
class Base {
    readonly context?: Context;
    readonly encoding = false;
}
class Left extends Base {}
class Right extends Base {}
type Tree = Left | Right;

function project() {
    return <T extends Tree>(node: T) => node.encoding ? node.encoding : false;
}

const optional = <T extends Tree>(node: T) => {
    return node.context
        ? node.context.optional
            ? [node.context.mutable, node.context.defaulted, node.context.notes]
            : node.context
        : undefined;
};

const mutable = function <T extends Tree>(node: T) {
    return node.context
        ? node.context.mutable
            ? [node.context.optional, node.context.defaulted, node.context.notes]
            : node.context
        : undefined;
};

class Walker {
    visit<T extends Tree>(node: T) { return node.encoding; }
}
function named<T extends Tree>(node: T) { return node.encoding; }
