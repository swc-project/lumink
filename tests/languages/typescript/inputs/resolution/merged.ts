interface Merged { value: string }
namespace Merged { export const value = "ok"; }
let typed: Merged;
Merged.value;
