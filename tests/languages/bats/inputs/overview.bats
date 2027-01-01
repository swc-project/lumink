#!/usr/bin/env bats

setup() {
  board="$BATS_TEST_TMPDIR/departures"
  printf '%s\n' 'T2 09:20' 'T20 10:30' > "$board"
}

departures() {
  grep "^$1 " "$board"
}

@test "line T2 excludes T20" {
  run departures T2
  [ "$status" -eq 0 ]
  [ "$output" = 'T2 09:20' ]
}

@test "an unknown line has no departures" {
  run departures T5
  [ "$status" -eq 1 ]
  [ -z "$output" ]
}
