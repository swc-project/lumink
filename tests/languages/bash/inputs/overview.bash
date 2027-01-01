#!/usr/bin/env bash

# Cue sheets store the offset in whole seconds, sometimes zero-padded.
if [[ ! -r ${1:-cues.txt} ]]; then
  printf '%s: cue sheet missing\n' "$(basename "$0")" >&2
  exit 1
fi
mapfile -t cues < <(sort -n "${1:-cues.txt}")
for cue in "${cues[@]}"; do
  [[ $cue =~ ^([0-9]+)[[:space:]]+(.+)$ ]] || continue
  seconds=$((10#${BASH_REMATCH[1]}))
  printf '%02d:%02d – %s\n' "$((seconds / 60))" "$((seconds % 60))" \
    "${BASH_REMATCH[2]}"
done
