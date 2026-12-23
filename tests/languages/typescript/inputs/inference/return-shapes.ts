function choose<T>(node: T, flag: boolean) {
    if (flag) return { shared: true, node };
    return { shared: false, node };
}
let shared = false;
let node;
({ shared, node } = choose(1, true));
const nullable = (flag: boolean) => flag ? { field: 1 } : undefined;
nullable(true)?.field;
