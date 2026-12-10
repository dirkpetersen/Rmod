#!/bin/bash
# Replay the settarg calls of rt/settarg/settarg.tdesc (plus a few extra options)
# with a settarg command, eval each bash result like runSettargBash does, and
# write all normalized stdout/stderr to one file.
#   usage: replay.sh <output file> <settarg command...>
# Regenerate the fixture with the Lua original:
#   rmod/tests/fixtures/settarg/replay.sh rmod/tests/fixtures/settarg/expected.txt lua <Rmod>/settarg/settarg_cmd.in.lua
out=$(realpath -m "$1"); shift
data=$(cd "$(dirname "$0")/data" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work" || exit 1
cp "$data/settarg_rc.lua" settarg_rc.lua
cp "$data/dot_settarg.lua" .settarg.lua
: > "$out"

for v in $(env | sed -n 's/^\(_ModuleTable[^=]*\|_SettargTable[^=]*\|TARG[^=]*\|SETTARG[^=]*\|LMOD[^=]*\)=.*/\1/p'); do
  unset "$v"
done
unset TARGET COLUMNS
export HOME=$work PATH=/usr/bin:/bin LMOD_TERM_WIDTH=100000 TARG_RTM="Is Great"
export LMOD_SETTARG_RC=$work/settarg_rc.lua

n=0
step() {   # step <eval?> args...
  local ev=$1; shift
  n=$((n+1))
  "$@" > so 2> se
  local rc=$?
  { echo "=== step $n: ${*:${#S[@]}+1} (rc=$rc)"; echo "--- stdout"; cat so; echo "--- stderr"; cat se; } >> "$out"
  [ "$ev" = 1 ] && eval "$(cat so)"
}
S=("$@")
run()  { step 1 "${S[@]}" -s bash --generic_arch "$@"; }
show() { step 0 "${S[@]}" "$@"; }
setMT() {  # setMT name/version ...  : module table as Lmod stores it
  local mt="_ModuleTable_={MTversion=3,mT={" m
  for m in "$@"; do mt+="[\"${m%/*}\"]={fullName=\"$m\",status=\"active\",},"; done
  mt+="},}"
  export _ModuleTable001_=$(printf '%s' "$mt" | base64 -w0 | tr '+/' '-_') _ModuleTable_Sz_=1
}

# load settarg
export PATH=/proj/settarg:$PATH SETTARG_TAG1=OBJ SETTARG_TAG2=_
setMT settarg/1.0
run dbg                                     # 3
export SETTARG_TAG1=obj SETTARG_TAG2=__
run opt                                     # 4
run empty                                   # 5
# load gcc mpich
export PATH=/opt/apps/mpich/bin:$PATH
setMT settarg/1.0 gcc/4.7.2 mpich/3.0.4
run                                         # 7
run f_f                                     # 8
run b:b                                     # 9
run -r f_f                                  # 10
run -r b:b                                  # 11
run f_f b:b                                 # 12
run --stt dbg                               # 13
run --purge                                 # 14
# unload mpich
export PATH=${PATH#/opt/apps/mpich/bin:}
setMT settarg/1.0 gcc/4.7.2
run                                         # 17

# extra coverage
show -s csh --generic_arch opt
show -s bash --generic_arch --report
LMOD_TERM_WIDTH=80 show -s bash --generic_arch --report
show --help
LMOD_TERM_WIDTH=60 show --help
show --version
show --bogus
show -s bash --generic_arch "a b"
setMT settarg/1.0 cmplr/clang/9.1
run --generic-arch dbg xyz
run --destroy

os="$(uname -s)-$(uname -r)"
sed -i -e "s|$work|@WORK@|g" -e "s|$os|@OS@|g" \
    -e "s|^\(TARG_HOST=\).*|\1@HOST@;|" -e "s|^\(setenv TARG_HOST \).*|\1@HOST@;|" "$out"
