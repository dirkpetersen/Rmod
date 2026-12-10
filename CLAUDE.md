# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

This repository is a fork of Lmod (https://github.com/TACC/Lmod), a Lua implementation of environment modules. Lmod runs as a Lua program that reads modulefiles (Lua or TCL) and prints shell code. The user's shell then evaluates that code.

## Commands

Lmod runs from the source tree. You do not need to build it to test it. Lua 5.1 to 5.4 is supported (CI tests all four). Lua modules needed: luaposix, luafilesystem, luajson, lua-term, busted.

- Regression tests use `tm` from Hermes (https://github.com/TACC/Hermes, put `Hermes/bin` on `PATH`):
  - All tests: `tm` in the repo root, or `make test` from a configured build dir.
  - One test: `tm rt/avail` (a directory), or `tm -k <keyword>` to select by the `keywords` in each `.tdesc`.
  - Failed tests leave `rt/<test>/t1/<arch-date>/test.failed`. Compare `_out.left` / `_out.right` and `_err.left` / `_err.right` in that dir (CI prints these with `diff -c`).
- Unit tests (busted, specs in `spec/<Class>/*_spec.lua`):
  `PROJDIR=$PWD LMOD_FAST_TCL_INTERP=no busted --verbose -m "./src/?.lua;./tools/?.lua;./tools/?/init.lua"`
  Add `-t <tag>` to run one tag (for example `-t Var`), or use `make busted TAG=Var`.
- Lint: `luacheck --exclude-files src/*.new.lua -- src shells tools settarg spec` (`make luachk`).
- Install: `./configure --prefix=<dir> && make install`. Do not edit `configure` by hand. Change `configure.ac` and regenerate. The install builds rmod with cargo (or uses `--with-rmodBin=<path>` / `RMOD_BIN`) and puts `libexec/rmod` plus small `sh` wrappers (`lmod`, `spider`, `ml_cmd`, ...) in place of the Lua programs. Lua is not needed.
- Docs (Sphinx, in `docs/`): `cd docs && pip install -r requirements.txt && make`.
- Do not run `make gittag` or `make world_update`. They commit, tag and push releases.

## Regression test layout (`rt/`)

Each `rt/<name>/` holds a `<name>.tdesc` (a Lua table with a `runScript`), modulefile trees (usually `mf/`) and the gold files `out.txt` and `err.txt`.

- The `runScript` sources `rt/common_funcs.sh` and calls `runLmod <args>` once per step. `runLmod` runs `src/lmod.in.lua shell --regression_testing` directly and evals the output. Other helpers: `runR`, `runFish`, `runJson`, `runSpiderCmd`, `buildSpiderT`, and more.
- Output is normalized by `cleanUp` (paths, versions, dates) and then compared with `wrapperDiff`.
- To add a step, append a `runLmod` call with the next `#N` comment and update the gold files. To update gold files, check the new `out.txt` / `err.txt` in `rt/<name>/t1/<arch-date>/` and copy them over the gold files only when the change is intended.
- Name tests for issues like `rt/<feature>_<issue#>/`, for example `rt/load_suggest_cmd_805/`.

## Architecture

See `README.design.md` for naming rules: a `T` suffix means table (`varT`), an `A` suffix means array (`varA`).

Request flow: `src/lmod.in.lua` (main) parses the args. The `lmodCmdA` table maps a user command to a function in `src/cmdfuncs.lua`. That function calls `MainControl` or `Hub` directly. `Hub.lua` does the real work (load, unload, swap, and so on).

- **MainControl modes.** Each modulefile function (`setenv`, `prepend_path`, `load`, `depends_on`, ...) is defined in `src/modfuncs.lua`. It calls the current MainControl object `mcp`. What the call does depends on the mode, and each mode is a subclass `src/MC_<Mode>.lua` (Load, Unload, Show, Spider, Access, CheckSyntax, ComputeHash, MgrLoad, Refresh, Quiet). For example, `setenv` sets the variable in Load mode and clears it in Unload mode. `MCP` (capital) is the global positive (load) instance. `mcp` is the instance in use now.
- **Modulefile evaluation.** `src/loadModuleFile.lua` runs Lua modulefiles in a sandbox (`src/sandbox.lua`). TCL modulefiles are converted to Lua by `src/tcl2lua.tcl` (or the faster built-in TCL interpreter `pkgs/tcl2lua`, which `LMOD_FAST_TCL_INTERP=no` turns off).
- **Module table (`src/MT.lua`).** It holds the loaded modules. It is serialized into the user's environment (`_ModuleTable_*` variables) between commands, so every command starts by reading it back.
- **Module location.** `src/ModuleA.lua`, `src/DirTree.lua` and `src/LocationT.lua` walk `MODULEPATH`. `src/MName.lua` with `src/MN_*.lua` resolve a user name such as `gcc`, `gcc/12` or a range to one modulefile. `src/MRC.lua` applies `.modulerc` aliases, defaults and hide/forbid rules.
- **Spider and cache.** `src/Spider.lua` and `src/Cache.lua` build and read the spider cache (also with `src/spider.in.lua` and `src/update_lmod_system_cache_files.in`). This cache gives `avail`, `spider`, and the hierarchy data (`parentAA`) used to suggest load commands.
- **Shell output.** `shells/<Shell>.lua` (Bash, Csh, Fish, R, Python, CMake, Json, Nushell, ...) derive from `shells/BaseShell.lua` and turn the env changes into code for that shell. The shell name is the first argument to `lmod`.
- **Messages.** User messages use keys such as `LmodError{msg="e_Unable_2_Load", ...}`. The text is in `messageDir/en.lua`, with translations in the other files there. Add new keys to `en.lua`.
- **Config.** `src/myConfig.lua` reads configure-time values and `LMOD_*` env vars. `src/Configuration.lua` reports them (`module --config`). Site hooks go through `src/Hook.lua` and `SitePackage.lua`.
- **Shared helpers** are in `tools/` (for example `Dbg.lua` for debug tracing with `module -D`, `serializeTbl.lua`, `string_utils.lua`). `settarg/` is a separate tool with its own version file.

## Versioning

`src/Version.lua` and `settarg/Version.lua` are generated by `make gittag`. Release notes are in `README.new` (one line per patch version). `PROGRESS.md` holds working notes for the issue in progress.

## Rmod (Rust port)

The Rust port lives in `rmod/` (design and work packages: `RMOD_DESIGN.md`). Build and unit-test it:

    cd rmod && cargo build --release && cargo test

`rt/common_funcs.sh` runs `$RMOD_BIN <subcommand>` instead of the Lua scripts when `RMOD_BIN` is set. `tm` deletes most env vars before it runs a test, so `RMOD_BIN=... tm` does not work. `tm` keeps `BASH_ENV`, so pass `RMOD_BIN` through a file. From the repo root:

    echo "export RMOD_BIN=$PWD/rmod/target/release/rmod" > /tmp/rmod.env
    BASH_ENV=/tmp/rmod.env tm rt/<test>

Without `BASH_ENV` the tests use Lua Lmod as before. The step headers in the output still show the Lua command, so the gold files are the same for both.
