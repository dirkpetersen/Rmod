#!/bin/bash
# Regenerate tests/fixtures/{out,err}.txt by running the original Lua program.
here=$(cd "$(dirname "$0")" && pwd)
projectDir=$(cd "$here/../../.." && pwd)
tmp=$(mktemp -d)
env -i /bin/bash "$here/replay.sh" "$tmp" /usr/bin/lua "$projectDir/src/sh_to_modulefile.in.lua"
cp "$tmp/out.txt" "$tmp/err.txt" "$here/fixtures/"
rm -rf "$tmp"
