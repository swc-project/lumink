Math.min(1, 2);
Math.max(1, 2);
Math.floor(1);
Math.abs(1);
JSON.stringify({}).toLowerCase();
globalThis.Number.isFinite(1);
Symbol.for("key");
Symbol.keyFor(Symbol()).slice(1);
isFinite(1);
isNaN(1);

declare const text: string;
text.substring(1).toUpperCase();
"literal".charAt(0).toLowerCase();
`value: ${text}`.charCodeAt(0);
declare const quoted: "literal";
quoted.startsWith("lit");
const pattern = /item/;
pattern.test(text);
pattern.exec(text);

declare let values: string[] | undefined;
(values || (values = [])).push("item");
(values ?? []).slice();
(values ??= []).forEach(value => value);
[].concat([]);

function shadow(Math: { max: string }, JSON: { stringify: string }) {
  Math.max;
  JSON.stringify;
}
declare const opaque: any;
(opaque ?? []).push;
