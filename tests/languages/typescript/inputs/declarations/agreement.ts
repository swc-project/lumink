// λ stays inside the comment with 42.
const amount = 42;
const ready = true;
const missing = null;
const label = "line\nend";
const summary = `value ${amount}`;

function scale(value: number): number {
    if (ready) return amount * 2;
    return amount - 1;
}

const total = scale(amount);
export { total, label, missing, summary };
