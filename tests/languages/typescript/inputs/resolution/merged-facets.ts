class ClassFacet {}
namespace ClassFacet {
  export const member = 1;
}
ClassFacet.member;

function FunctionFacet() {}
namespace FunctionFacet {
  export const member = 1;
}
FunctionFacet.member;

enum EnumFacet {
  Value,
}
namespace EnumFacet {
  export const member = 1;
}
EnumFacet.member;

interface ClassFacet {
  readonly instance: number;
}
new ClassFacet().instance;

namespace Qualified {
  export class Constructor {
    static readonly value = 1;
  }
}
declare const ConstructorAlias: typeof Qualified.Constructor;
ConstructorAlias.value;
