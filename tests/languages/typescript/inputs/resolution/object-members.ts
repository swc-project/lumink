const object = {
  async run() {
    return this.run;
  },
  get value() {
    return 1;
  },
};

object.run;
object.run();
object.value;

class StaticOwner {
  static readonly value = 1;
  static {
    this.value;
  }
}
