import { Link } from "./opaque";
import type * as External from "./opaque";

function Link(this: Link) {}
declare function getLink(): Link;
const link = getLink();
link;
Link();

namespace Local {
    export namespace Nested {
        export type Handler = () => void;
    }
}
declare const handler: Local.Nested.Handler;
handler();

type Opaque = External.Missing.Member;
type Missing = MissingType;
const value = MissingValue;

class Entry {
    readonly item = [1];
    read(value: unknown): value is typeof this.item[number] {
        return true;
    }
}
