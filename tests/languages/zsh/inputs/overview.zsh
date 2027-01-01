#!/bin/zsh

# Show each release tag once, in alphabetical order.
function badges {
  emulate -L zsh
  local -aU tags
  tags=(${(os:,:)1})
  (( $#tags )) || return 1
  print -r -- "${(j: · :)tags}"
}

badges "${RELEASE_TAGS:-stable,arm64,cli,stable}"
