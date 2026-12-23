type Entry = [key: string, index?: number, ...rest: boolean[]];
type Optional<T> = { [K in keyof T]?: T[K] };
type Added<T> = { [K in keyof T as K]+?: T[K] };
type Removed<T> = { [K in keyof T]-?: T[K] };
