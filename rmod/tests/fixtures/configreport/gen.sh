#!/bin/bash
# Regenerate the fixtures from the real Lua Lmod. Run from anywhere.
set -e
D=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$D/../../../.." && pwd)
LMOD=$ROOT/src/lmod.in.lua
run() { # case-name env...
  local c=$1; shift
  local O=$D/$c
  rm -rf "$O"; mkdir -p "$O/home"
  [ -n "$RCHOME" ] && cp "$RCHOME" "$O/home/.lmodrc.lua"
  local E=(env -i PATH="$PATH" HOME="$O/home" LANG=C "$@")
  (cd "$O/home" && "${E[@]}" lua "$D/dump.lua" "$O" "$LMOD" bash --config      2> "$O/config.txt" >/dev/null)
  (cd "$O/home" && "${E[@]}" lua "$D/dump.lua" "$O" "$LMOD" bash --miniConfig  2> "$O/mini.txt"   >/dev/null)
  (cd "$O/home" && "${E[@]}" lua "$D/dump.lua" "$O" "$LMOD" bash --config_json 2> "$O/json.txt"   >/dev/null)
  rm -rf "$O/home"
}
RCHOME=      run default
RCHOME=$ROOT/init/lmodrc.lua run help MODULEPATH=$ROOT/rt/help/mf
RCHOME=      run configDir MODULEPATH=$ROOT/rt/configDir/mf LMOD_CONFIG_DIR=$ROOT/rt/configDir/lmod_cfg_dir
RCHOME=      run sitePkg MODULEPATH=$ROOT/rt/sitePkg/mf LMOD_SITEPACKAGE_PREPEND=$ROOT/rt/sitePkg/pm/site1.lua:$ROOT/rt/sitePkg/pm/site2.lua:
RCHOME=      run vars MODULEPATH=/a:/b LMOD_RC=$D/sc_lmodrc.lua LMOD_SITE_NAME=TACC LMOD_SYSHOST=frontera \
  LMOD_SYSTEM_NAME=sys1 LMOD_AVAIL_STYLE=grouped:system LMOD_SHORT_TIME=5 LMOD_ANCIENT_TIME=3600.5 LMOD_PAGER=none \
  LMOD_CASE_INDEPENDENT_SORTING=yes LMOD_SYSTEM_DEFAULT_MODULES=StdEnv LMOD_MODULERC=/no/such/rc \
  LMOD_FILE_IGNORE_PATTERNS='{"%.foo", "[x]bar"}' LMOD_ADMIN_FILE=/no/admin LMOD_COLORIZE=no LMOD_TCLSH=/bin/false \
  LMOD_ALLOW_TCL_MFILES=no LMOD_LD_LIBRARY_PATH=/opt/lib LMOD_SITE_MSG_FILE=/m.lua
