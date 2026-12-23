declare const words: string[];
words.map(word => word.toUpperCase()).filter((word, index, all) => all.indexOf(word) === index).join(",");
const nested = words.map(word => [word]);
nested[0].filter(word => word.startsWith("a"));
nested.every(group => group.some(word => word.endsWith("z")));
const literals = ["one", ...words];
literals.forEach(word => word.slice(1));
declare const index: number;
nested[index][index].toLowerCase();
nested[nested.length - 1][0].charAt(0);
words.slice().sort().map(word => word.substring(1));

interface Lookup<V> extends Map<string, V> {}
declare const inherited: Lookup<Set<number>>;
inherited.get("a")?.has(1);
inherited.forEach(() => {});
declare const collections: Map<string, Set<number>>[];
collections[index].set("a", new Set());
collections[collections.length - 1].clear();
declare const map: Map<string, Set<number>>;
map.forEach((values, key, source) => {
  values.add(1);
  key.toUpperCase();
  source.delete(key);
});
for (const values of map.values()) values.has(1);
const [key, values] = map.entries().next().value!;
key.toLowerCase();
values.has(1);
declare const iterator: Iterator<Set<number>, undefined>;
iterator.next().value?.has(1);

declare const opaque: any;
opaque.map(value => value.toUpperCase());
declare const custom: { map(callback: any): { filter: string } };
custom.map(() => "a").filter;
declare const unknownIndex: string;
collections[unknownIndex].clear();
declare const mixed: string[] | { map: any };
mixed.map(value => value.toUpperCase());

function narrowed(input: { readonly tag: "list"; values: string[] } | { readonly tag: "other"; values: number }) {
  switch (input.tag) {
    case "list": {
      const nested = input.values.map(value => [value]);
      nested[0].forEach(value => value.toUpperCase());
      break;
    }
  }
}
type Key = "null" | "array" | "object" | "string" | "number" | "boolean" | "symbol" | "undefined" | "bigint" | "function";
declare let buckets: { [K in Key]?: number[] } | undefined;
declare const keyName: Key;
(buckets[keyName] ??= []).push(1);
const fallback: ReadonlyArray<never> = [];
(buckets?.[keyName] ?? fallback).map(value => value).filter(() => true);
declare const wrongKey: "missing";
buckets?.[wrongKey]?.push(1);
