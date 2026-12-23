Array.isArray([]);
BigInt(1);
class Box {}
new Box();

const local = { isArray() { return false; } };
local.isArray();
function convert(value: number) { return value; }
convert(1);

function shadow(
  Array: { isArray(value: unknown): boolean },
  BigInt: (value: number) => bigint,
) {
  Array.isArray([]);
  return BigInt(1);
}
