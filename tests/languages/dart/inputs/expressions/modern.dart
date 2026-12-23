import 'dart:async' as tasks;

/// Unicode 🐦. Nested /* comments */ stay in this line.
sealed class Shape {}
final class Point<T extends num> extends Shape {
  final T x, y;
  const Point(this.x, {required this.y});
  T get first => x;
  String describe(String label) => '$label: ${x + y} $this';
}

extension type Id(int value) {
  bool get valid => value >= 0;
}

extension Pretty on Shape {
  String format() => switch (this) {
    Point(:final x, y: var y) when x > 0 => '$x, $y',
    _ => 'other',
  };
}

typedef Pair<T> = (T, {T second});
T identity<T>(T value) => value;

void render(int a, int b, int c, int d) {
  final nested = <String, List<int>>{'a': [1, 0xA_B, 2_000]};
  final copy = identity<Map<String, List<int>>>(nested);
  final less = a < b && c > d;
  final bits = (a >> b) + (c >>> d);
  final point = Point<int>(a, y: b);
  final record = (point, label: '中文');
  final (value, :label) = record;
  if (value case Point(:final x) when x > 0) {
    print('$label ${"${x + 1}"}');
  }
  final text = r'''raw $x
${literal}''' """line
$label \u{1F600}""";
  /* outer /* inner */ done */
  List<int>? values = copy['a'];
  values?..add(a)..add(b);
  print(values?.first);
  Function.apply(Point<int>.new, [a], {#y: b});
}
