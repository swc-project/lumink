declare const builtin: string[];
declare const local: { map(callback: (value: string) => string): string[] };
declare const mixed: typeof builtin | typeof local;
builtin.map;
local.map;
mixed.map;
