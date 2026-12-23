function greet(value: string, count = 2): string {
  let result = value;
  result = value;
  const record = { value, nested: { value: result }, [value]: count };
  return record.nested.value;
}
