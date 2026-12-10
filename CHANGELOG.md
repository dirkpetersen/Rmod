# Rmod changelog

Each Rmod version tracks one Lmod version: Rmod 0.9.5.1 tracks Lmod 9.5.1.
For the Lmod changes, see `README.new`.

## 0.9.5.1: first Rust release

- Lmod 9.5.1 ported from Lua to Rust (`rmod/`). One crate, one multicall
  binary `rmod` with the subcommands `lmod`, `ml`, `spider`,
  `sh_to_modulefile`, `settarg_cmd`, `clearLMOD_cmd`,
  `check_module_tree_syntax`, `spiderCacheSupport`, `epoch`,
  `computeHashSum` and `addto`. A link with a subcommand name (for
  example `lmod`) runs that subcommand.
- Drop-in for Lmod: same `module` commands, same modulefile API, same
  output, same messages (`messageDir/`).
- Lua modulefiles, `.modulerc.lua`, `lmodrc.lua`, `SitePackage.lua`, hook
  files and spider cache files run in omnilua 0.7.6, an embedded Lua 5.4
  VM in pure Rust. No system Lua, luaposix or luafilesystem is needed.
- TCL modulefiles and TCL modulerc files are converted with `tclsh`
  (`src/tcl2lua.tcl`, `src/RC2lua.tcl`), as in Lmod.
- All shell backends ported: bash (also sh, ksh, zsh), csh, fish, rc,
  Perl, Python, R, Ruby, Lisp, CMake, Json and Nushell.
- `RMOD_ROOT` sets the data tree (`messageDir/`, `src/*.tcl`, `init/`).
- `rmod --version` prints `rmod 0.9.5.1`. `module --version` prints the
  Lmod 9.5.1 banner.
- Test switch: with `RMOD_BIN` set, `rt/common_funcs.sh` runs the Rust
  binary in place of the Lua scripts. The gold files do not change.
- Known differences: hash-order iteration is sorted; site Lua runs as
  Lua 5.4; `spider -o xmlSoftwarePage` is not available (needs LuaXML).
- Release criterion: all `rt/` regression tests pass against `rmod` with
  the unchanged gold files. The maintainer confirms this at release.
