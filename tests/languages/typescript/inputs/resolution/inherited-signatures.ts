interface Callable {
  (): void;
}

interface Child extends Callable {}
declare const plain: Child;
plain;
plain();

interface Tagged {
  tag: string;
}

interface TaggedChild extends Callable, Tagged {}
declare const tagged: TaggedChild;
tagged;
tagged();
tagged.tag;

interface Factory {
  new (): Tagged;
}

interface ChildFactory extends Factory {}
declare const make: ChildFactory;
new make();

class Empty {
  static tag = 0;
}
interface WithEmptyBase extends Callable, Empty {}
declare const stillCallable: WithEmptyBase;
stillCallable;
stillCallable();
