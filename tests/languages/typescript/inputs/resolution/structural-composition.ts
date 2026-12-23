interface ReadonlySide {
  readonly common: number;
  left: number;
}

interface MutableSide {
  common: number;
  right: number;
}

declare const union: ReadonlySide | MutableSide;
union.common;
union.left;
union.right;

declare const intersection: ReadonlySide & MutableSide;
intersection.common;
intersection.left;
intersection.right;

type CallableIntersection = (() => void) & { readonly tag: string };
declare const callable: CallableIntersection;
callable;
callable();
callable.tag;

type DisjointUnion = { onlyLeft: number } | { onlyRight: number };
declare const disjoint: DisjointUnion;
disjoint.onlyLeft;
disjoint.onlyRight;
