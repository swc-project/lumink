export async function* readLines(stream) {
  for await (const chunk of stream) {
    yield* chunk.split("\n");
  }
}
