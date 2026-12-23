namespace Root {
  export const value = 1;
  export namespace Branch {
    export class Nested {
      readonly field = 1;
    }
  }
}

import First = Root;
import Second = First;
import Branch = Second.Branch;

Second.value;
new Branch.Nested().field;

export import PublicRoot = Second;
PublicRoot.value;
