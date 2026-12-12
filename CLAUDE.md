# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Rmod is a Rust port of Lmod (environment modules). This repository is a fork of https://github.com/TACC/Lmod and holds both programs:

- `rmod/`: the Rust port. This is the program that is installed and released.
- `src/`, `shells/`, `tools/`, `settarg/`: the original Lua Lmod. It is the reference for the behavior.

Both read modulefiles (Lua or TCL) and print shell code that the user's shell evaluates. Both must pass the same `rt/` tests with the same gold files (CI runs both), so a change in output must be made in Lua and in Rust.

`Rmod-CHANGELOG.md` holds the current state and `Rmod-PLAN.md` the next steps.

## Commands

For the Rust commands, see "Rmod (Rust port)" below. Lua Lmod runs from the source tree. You do not need to build it to test it. Lua 5.1 to 5.4 is supported (CI tests all four). Lua modules needed: luaposix, luafilesystem, luajson, lua-term, busted.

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

This section describes the Lua code. The Rust code has the same structure and file names (see "Rmod (Rust port)").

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

`src/Version.lua` and `settarg/Version.lua` are generated by `make gittag`. Release notes are in `README.new` (one line per patch version).

The Rmod version is `0.<Lmod version>`. It is set in `rmod/src/version.rs` (`RMOD_VERSION`, and the Lmod tag and date) and, with three parts, in `rmod/Cargo.toml`. Release notes are in `CHANGELOG.md`. A pushed `0.*` tag publishes a release, and the build fails if `rmod --version` does not match the tag.

## Rmod (Rust port)

`RMOD_DESIGN.md` is the port contract: the file map, conventions, site Lua API and omnilua gaps. Its phase plan and work packages are done.

### Build and test

    cd rmod && cargo build --release && cargo test
    cargo test --test site_api            # one file in rmod/tests/
    cargo test <name>                     # tests whose name contains <name>
    ./target/release/rmod lmod bash avail # run it: rmod <subcommand> args

Some `cargo test` cases compare with Lua. They expect `lua` to be Lua 5.1 (with posix and lfs) and need `tclsh`.

Regression tests against the Rust binary, from the repo root (needs `tm`). The script builds rmod, runs the tests and prints the diffs of failed tests:

    rt/rmod_check.sh              # all tests
    rt/rmod_check.sh rt/avail     # one test

Plain `tm` tests Lua Lmod. `RMOD_BIN=... tm` does not work, because `tm` deletes most env vars. It keeps `BASH_ENV`, so the script passes `RMOD_BIN` through a file. `rmodRun` in `rt/common_funcs.sh` then runs `$RMOD_BIN <subcommand>` in place of the Lua script. The step headers in the output still show the Lua command, so the gold files are the same for both.

`rt/end2end` runs `configure` and `make install`, which need cargo. If cargo is not found there, set `PATH_TO_CARGO` and `RUSTC` in the `BASH_ENV` file (see `.github/workflows/test.yml`).

### Structure and rules

- **File map.** `src/Foo.lua` is `rmod/src/foo.rs` in snake_case (`MName.lua` is `mname.rs`, `MC_Load.lua` is `mc/load.rs`). The entry scripts `*.in.lua` are `cmd/*.rs`. `cmd/mod.rs` selects the subcommand from the first argument or from the name of the link.
- **Embedded Lua.** The Lua code of Lmod is never run. Only user and site Lua (modulefiles, `SitePackage.lua`, hooks, `.modulerc.lua`, `messageDir/*.lua`) runs, in omnilua (Lua 5.4). `lua/sandbox.rs` is the modulefile environment. `lua/shims.rs` and `lua/site_api.rs` give site code the Lmod API. `rmod/vendor/` holds two patched omnilua crates.
- **Data tree.** rmod reads `messageDir/`, `src/*.tcl`, `init/` and `src/SitePackage.lua` from `$RMOD_ROOT`, else from the install tree, else from the source tree it was built from.
- **Globals are thread-local singletons** (`Foo::singleton()`). Never hold a `borrow()` or `borrow_mut()` across a call that can run Lua or re-enter the object, because a modulefile can call back into `MainControl`, `Hub` and `FrameStk`.
- **Use `BTreeMap`, not `HashMap`.** The output order must be deterministic.
- **Bytes that are not UTF-8 must pass through.** Use `tools::bytes` (`decode` at inputs, `encode` at outputs) for env values, args, files and output.
- **Match Lua number output.** Print numbers with `lval::fmt_num`.

### Web site

`rmod-site/` builds the GitHub Pages site from `docs/source` (pandoc and zensical). Do not edit a copy of the docs. Edit `docs/source`.
