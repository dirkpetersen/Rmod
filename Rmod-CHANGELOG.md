# Rmod: current state (2026-12-10)

This file records where the Rmod port is now. For the release notes, see
`CHANGELOG.md`. For the next steps, see `Rmod-PLAN.md`.

## Summary

- Lmod 9.5.1 is ported from Lua to Rust (`rmod/`). Release 0.9.5.1 is
  published: https://github.com/dirkpetersen/Rmod/releases/tag/0.9.5.1
  (source tarball, static musl binaries for x86_64 and aarch64).
- Regression tests: 169 of 169 active `rt/` tests pass with the Rust
  binary and with Lua Lmod. `rt/pecos` and `rt/boegel` are inactive
  (`active = false`), as in upstream Lmod.
- `cargo test` passes. The build has no warnings.
- Documentation site: https://dirkpetersen.github.io/Rmod/

## CI status on branch `Rmod` (commit 19fa692ae)

| Workflow | State |
|---|---|
| rmod tests (cargo test, musl build, full `rt/` suite against rmod) | pass |
| test creation of the documentation | pass |
| rmod pages | pass |
| run Lmod tests (Lua 5.1 to 5.4) | Ubuntu: all pass. macOS 5.1: pass. macOS 5.2, 5.3, 5.4: not run, because GitHub had no free macOS arm64 runner ("job was not acquired"). A rerun is started. |

## Work done on 2026-12-10

1. Foundation: design contract `RMOD_DESIGN.md`, crate `rmod/`, the
   `RMOD_BIN` switch in `rt/common_funcs.sh`.
2. Port in 7 work packages (MT, MName/MRC, ModuleA, Spider/Cache,
   MainControl, Hub/cmdfuncs, modfuncs/hooks) plus 8 smaller crates
   (markdown, cli, settarg, sh_to_modulefile, text format, shells,
   config report, small tools).
3. Regression fixing in 8 test groups (G1 to G8). All groups pass.
4. Review fixes: bytes that are not UTF-8, faster spider cache reader,
   larger site Lua API (all `contrib/` files work), robustness.
5. Release 0.9.5.1, GitHub Pages site.
6. CI repair for the Lua test workflow (see below).

### Group G8 (hooks, SitePackage, site configs, load suggestions)

All 20 active tests pass. Fixes, each faithful to the Lua code:

- Global `sandbox_run` for site Lua, as in `src/sandbox.lua`.
- `os.exit` ends the process, as in C Lua. Before, omnilua panicked.
- `build_i18n_messages()` reloads each time, so a site message file that
  `lmod_config.lua` sets is used.
- A modulefile function with no arguments counts one argument, as Lua
  `pack(first_elem, ...)` does (TCL `module unload` with no name).
- The global `load` stays the Lua builtin. The modulefile function is
  the global `load_module`, as in Lmod. Before, site code that called
  `load(code)` recursed until the stack overflowed.

### CI repair (Lua test workflow, `.github/workflows/test.yml`)

`rt/end2end` runs `configure` and `make install`, which now build rmod
with cargo. `tm` removes `PATH` and `end2end` changes `HOME`, so cargo
was not found. The workflow now passes `PATH_TO_CARGO`, `RUSTC`,
`CARGO_HOME` and `RUSTUP_HOME` through `BASH_ENV`, which `tm` keeps.
`PATH` does not change, because `rt/sh_to_mf` prints it.

## Known limits

- macOS arm64 runners on GitHub are often busy. Jobs can be cancelled
  before they start. This is not a code fault.
- Vendored omnilua fixes stay until upstream fixes them:
  `rmod/vendor/lua-lex`, `rmod/vendor/lua-parse`.
- Lua modulefiles run in Lua 5.4 semantics (omnilua). Modulefiles that
  need Lua 5.1 behavior can differ. See "Known differences" in
  `README.md`.
- `rt/oldStdEnv` sets `LMOD_TERM_WIDTH=100000`, so the output cleanup
  step takes about one minute. This is the same with Lua Lmod.
