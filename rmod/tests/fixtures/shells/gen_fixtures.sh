#!/bin/bash
# Regenerate out/<shell>.txt from the Lua backends. Run from anywhere.
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../../.."
n=$(lua -e 'print(#dofile("rmod/tests/fixtures/shells/cases.lua"))')
for sh in bash zsh sh ksh csh tcsh fish nushell lisp emacs perl python json cmake bare r R rc ruby unknown; do
  out="$here/out/$sh.txt"; : > "$out"
  for i in $(seq 1 $n); do lua "$here/gen_fixtures.lua" $sh $i >> "$out"; done
done
