# Rmod: plan

The order is by value. Each step is small and has a clear check.

## 1. Keep CI green (now)

- Rerun the macOS Lua jobs when GitHub has runners:
  `gh run rerun <run-id> -R dirkpetersen/Rmod --failed`.
- If macOS arm64 jobs keep getting cancelled, set
  `strategy.fail-fast: false` in `.github/workflows/test.yml`, so one
  cancelled job does not stop the others. Optional: run macOS for one
  Lua version only (Ubuntu already tests 5.1 to 5.4).
- Check: all four workflows pass on the newest `Rmod` commit.

## 2. Close test gaps

- Turn on `rt/pecos` and `rt/boegel` locally with Lua Lmod. If they pass
  there, make them pass with rmod. If they do not pass with Lua, leave
  them inactive, as upstream does.
- Add `cargo test` cases for the G8 fixes: `sandbox_run`, `os.exit`,
  `unload()` with no arguments, global `load` versus `load_module`.
- Check: `rt/rmod_check.sh` reports all tests passed; `cargo test` passes.

## 3. Real site trial

- Install 0.9.5.1 on one test node with a real module tree (Lua and TCL
  modulefiles, a spider cache, the site `SitePackage.lua`).
- Compare `module avail`, `spider`, `load`, `list`, `save/restore` with
  Lua Lmod on the same tree. Record each difference as an issue.
- Measure the start time and the spider cache time against Lua Lmod.
- Check: no difference that changes user results.

## 4. Remove the vendored omnilua fixes

- Report the two lexer and parser faults to omnilua upstream (owner
  decides, because this is outward-facing).
- When upstream releases the fixes, delete `rmod/vendor/lua-lex` and
  `rmod/vendor/lua-parse` and update `Cargo.toml`.

## 5. Track upstream Lmod

- For each new Lmod release: port the diff of `src/`, `shells/`,
  `tools/` and `messageDir/`, copy the new `rt/` tests and gold files,
  run both test suites, then release Rmod `0.<Lmod version>`.
- A small script that lists the changed Lua files between two Lmod tags
  makes this faster. Write it only when the first upstream update comes.

## 6. Later, only on request

- Remove the Lua dependency from the test tools (`proj_mgmt/`,
  `Cleanup.lua`) only if CI without Lua becomes a goal.
- Packages (rpm, deb, Spack, EasyBuild) when a site asks for them.

## Budget

Each step stays inside the daily budget rule in the global CLAUDE.md.
Steps 1 and 2 are small. Step 3 needs the owner, because it needs a real
cluster node.
