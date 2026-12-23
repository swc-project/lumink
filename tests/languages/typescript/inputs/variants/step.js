export function step(iterator, shouldPause) {
  let entry;
  do {
    entry = iterator.next();
    if (shouldPause(entry.value)) debugger;
  } while (!entry.done);
}
