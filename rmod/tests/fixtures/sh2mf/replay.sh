#!/bin/bash
# Replay the sh_to_modulefile calls of rt/sh_to_mf, rt/ksh_to_mf and
# rt/zsh_to_mf (plus some option edge cases) in a fixed environment.
# Usage: env -i /bin/bash replay.sh <outdir> <program...>
# Writes <outdir>/out.txt and <outdir>/err.txt with run-specific paths masked.
set -u
out=$(cd "$1" && pwd); shift
PROG=("$@")
projectDir=$(cd "$(dirname "$0")/../../../.." && pwd)
export HOME=$out PATH=/usr/bin:/bin
cd "$out" || exit 1
rm -f _out _err
n=0
step () {
  n=$((n+1))
  printf '=== step %d: %s\n' $n "$*" >> _out
  printf '=== step %d: %s\n' $n "$*" >> _err
  "${PROG[@]}" "$@" >> _out 2>> _err
  echo "rc=$?" >> _out
}

# rt/sh_to_mf
export testDir=$projectDir/rt/sh_to_mf
export LD_LIBRARY_PATH="/df/gh"
export FOO_ESC='\['
export CI_RUNNER_TAGS='["ansible", "yaml"]'
step            $testDir/tstScript.sh
step --to TCL   $testDir/tstScript.sh
step            $testDir/path_both_ends.sh
step --from csh $testDir/cshScript.csh
step            $testDir/broken.sh
step            $testDir/unalias.sh
step            $testDir/spack_foo.sh
export LD_LIBRARY_PATH="bar:$LD_LIBRARY_PATH"
step            $testDir/tst2.sh
step -o $out/A_1.0 --to TCL $testDir/tstScript.sh
cat $out/A_1.0 >> _out

# extra cases
step --cleanEnv $testDir/tst2.sh
step $testDir/second.sh arg1 "arg 2"
step --to=tcl $testDir/tst2.sh
step --help
step --version
step --bogus $testDir/second.sh
step --to
mkdir -p onlybin && ln -sf /usr/bin/lua onlybin/lua && ln -sf /usr/bin/env onlybin/env
PATH=$out/onlybin step $testDir/second.sh

edge=$projectDir/rmod/tests/fixtures/sh2mf/scripts
step $edge/edge.sh
step --to TCL $edge/edge.sh
step --from tcsh $edge/edge.csh

# rt/ksh_to_mf
export testDir=$projectDir/rt/ksh_to_mf
step --from ksh $testDir/script.ksh

# rt/zsh_to_mf
export testDir=$projectDir/rt/zsh_to_mf
step --from zsh $testDir/tstScript.zsh

for f in out err; do
  sed -e "s|$out|OutDIR|g" -e "s|$projectDir|ProjectDIR|g" _$f > $f.txt
done
