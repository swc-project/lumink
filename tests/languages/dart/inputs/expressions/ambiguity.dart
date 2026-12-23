void check(dynamic a, dynamic b, dynamic c, dynamic d) {
  f(a<b,c>(d));
  f(a<b,c>-d);
  final tearOff = f<int>;
  if (f<int> == tearOff) print(f<List<int>>);
  final closure = <T>(T x) => x;
  var x = a >= b ? a : b;
  x >>= 1;
  x >>>= 2;
  switch (d) {
    case (int x, int y) when x > y:
      print(x);
    default:
      break;
  }
}
