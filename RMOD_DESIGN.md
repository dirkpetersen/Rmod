# Rmod design

Rmod is a faithful port of Lmod (Lua) to Rust. The goal is byte-compatible
output: all `rt/` tests must pass against the Rust binary with the current
gold files. This file is the contract for the agents that port the code.

## Fixed decisions

- Pure Rust. User-supplied Lua (modulefiles, `.modulerc.lua`, `lmodrc.lua`,
  `SitePackage.lua`, hook files, `messageDir/*.lua`, `settarg_rc.lua`, spider
  cache files) runs in `omnilua = "=0.7.6"` (pure-Rust PUC Lua 5.4).
- Lmod's own logic (`src/`, `shells/`, `tools/`, `settarg/`) becomes Rust. The
  old Lmod Lua sources are never embedded or run.
- TCL modulefiles and TCL modulerc files go through `tclsh src/tcl2lua.tcl`
  and `tclsh src/RC2lua.tcl` (shell out). The Lua they print runs in omnilua.
- Rmod release version: 0.9.5.1 (`rmod --version`). `rmod lmod <shell>
  --version` prints the Lmod banner (`Modules based on Lua: Version 9.5.1 ...`)
  exactly like `src/lmod.in.lua`; wrapperDiff ignores the version text.

## Crate layout (`rmod/`)

One crate, one multicall binary `rmod` (`src/main.rs` -> `cmd::dispatch`),
the rest is a library so every module has unit tests.

Rule: `src/Foo.lua` -> `rmod/src/foo.rs`, `tools/Foo.lua` ->
`rmod/src/tools/foo.rs`, `shells/Foo.lua` -> `rmod/src/shells/foo.rs`,
`settarg/Foo.lua` -> `rmod/src/settarg/foo.rs` (snake_case: `MName.lua` ->
`mname.rs`, `ModuleA.lua` -> `module_a.rs`). Exceptions and merges:

| Rust path (`rmod/src/`) | Lua source |
|---|---|
| `lval.rs` | (new) `LVal`/`LTbl` owned Lua-like value tree; `fmt_num` = Lua 5.1 `tostring(number)` |
| `tools/lua_pattern.rs` | (new) Lua patterns, port of the lstrlib.c matcher |
| `lua/bridge.rs`, `lua/shims.rs` | (new) omnilua <-> `LVal`; Lua-visible shims for Lmod internals |
| `lua/sandbox.rs` | src/sandbox.lua |
| `mc/<mode>.rs` | src/MC_<Mode>.lua (`main_control.rs` = MainControl.lua) |
| `tools/i18n.rs` | tools/i18n/*.lua + `i18n()`, `build_i18n_messages()` of src/utils.lua |
| `tools/string_utils.rs` | tools/string_utils.lua + replaceStr.lua |
| `tools/optiks.rs` | tools/Optiks.lua + Optiks_Option.lua |
| `tools/term_width.rs` | tools/TermWidth.lua + haveTermSupport.lua |
| `tools/json.rs` | tools/json.lua (encode only) |
| `hook.rs`, `timer.rs` | src/Hook.lua + HookArray.lua, src/Timer.lua + CTimer.lua |
| `pkg.rs` | src/Pkg.lua, PkgBase.lua, PkgTACC.lua, StandardPackage.lua (Lua-visible `Pkg`) |
| `settarg/base_shell.rs` | settarg/BaseShell.lua, Bare.lua, Bash.lua, Csh.lua |
| `cmd/<name>.rs` | `<name>.in.lua` entry scripts (`lmod`, `spider`, `clear_lmod`, `ml` = ml_cmd, `epoch` = proj_mgmt/epoch, `settarg_cmd`, ...) |
| (none) | tools/Stack.lua (`Vec`), pairsByKeys.lua (`BTreeMap` order), deepcopy.lua (`Clone`), inherits.lua (traits), declare.lua, strict.lua (Lua shims only) |

Stay Lua (site data, run by omnilua): src/SitePackage.lua, settarg/settarg_rc.lua,
messageDir/*.lua. Stay shell: src/update_lmod_system_cache_files.in, settarg/targ.in, init/*.

## Multicall binary

`rmod <sub> args...` where `<sub>` is the old script name without `.in.lua`:
`lmod <shell> ...`, `spider`, `sh_to_modulefile`, `settarg_cmd`,
`clearLMOD_cmd`, `check_module_tree_syntax`, `spiderCacheSupport`, `epoch`,
`computeHashSum`, `addto`, `ml` (from ml_cmd). If the binary is started through
a link whose name is a subcommand (`ml`), that name is used. Each `cmd/*.rs`
has `pub fn main(args: Vec<String>) -> i32`.

Rmod finds its data tree (messageDir, src/tcl2lua.tcl, init/, SitePackage.lua)
in `$RMOD_ROOT`, else the repo root known at compile time
(`CARGO_MANIFEST_DIR/..`). See `my_globals::cmd_dir()` / `project_dir()`.

## Coding conventions (all agents)

1. Each Rust file starts with `//! Port of <lua file>.` Keep Lua names in
   snake_case: `M.foo(self, ...)` -> method `foo`, module function `M.foo` ->
   `pub fn foo`, `l_foo` -> private `fn l_foo` (or a better name; keep the
   Lua name in a comment if it differs).
2. Lmod is single threaded and uses globals. Rust keeps them as thread-local
   singletons. A class with `Foo:singleton()` gets
   `pub fn singleton() -> Rc<RefCell<Foo>>` (and `Foo::clear()` where Lua has
   `__clear`). Rule: never hold a `borrow()`/`borrow_mut()` across a call that
   can run Lua or re-enter the same object (a modulefile can call back into
   MainControl -> Hub -> FrameStk). Copy data out, drop the borrow, then call.
3. Fixed-shape Lua tables become structs; free-form or serialized tables use
   `lval::{LVal, LTbl}`. Hash tables -> `BTreeMap` (never `HashMap`: output
   order must be deterministic; it is also pairsByKeys order). Arrays -> `Vec`.
   Lua `false`/`nil` -> `Option`.
4. Fatal errors do what Lmod does: `LmodError` prints, writes the shell
   failure code and calls `utils::os_exit(1)` (flushes stdout/stderr first).
   So most functions return plain values, not `Result`. Use `Result` only where
   Lua uses `pcall` or returns `nil, msg`.
5. Message texts come only from messageDir via `tools::i18n::i18n(key, &args)`.
   Message args are an `LTbl` (`i18n::msg_args(&[("name", v)])`).
6. Output goes through `std::io::Write` on stdout/stderr exactly where Lua
   uses `io.stdout:write` / `io.stderr:write` / `print`. Lua `print(x)` is
   `x .. "\n"` to stdout.
7. Numbers printed as Lua 5.1 does (`lval::fmt_num`, `%.14g`).
8. Debug tracing: `dbg::start(..)`, `dbg::print(..)`, `dbg::fini(..)`; they
   are no-ops unless `-D` set debug level (same output format as Dbg.lua).
9. Stubs: until a function is ported its body is `todo!("<Lua file>:<func>")`.
10. Smallest faithful code. No new abstractions, no speculative options.

## Dynamic globals in Rust

| Lmod global | Rust |
|---|---|
| `cosmic` | `tools::cosmic`: `cosmic::with(\|c\| ..)`, `cosmic::value(name)`, `cosmic::yes(name)`, `cosmic::assign`; filled by `my_globals::init_cosmic()` |
| `masterTbl()` / `optionTbl()` | `options::MasterTbl` struct, `options::master_tbl()` -> `Rc<RefCell<MasterTbl>>`, `to_ltbl()` for Lua |
| `FrameStk:singleton()` | `frame_stk::FrameStk::singleton()`; a `Frame` holds `Option<Rc<RefCell<MName>>>`, `Rc<RefCell<MT>>`, varT |
| `MT` (`frameStk:mt()`) | `mt::MT` (typed fields = serialized keys, `to_ltbl`/`from_ltbl`) |
| `MCP`, `mcp`, `MCPQ`, `mcpStack` | `main_control::{mcp, set_mcp, MCP, set_MCP, MCPQ, set_MCPQ, mcp_stack_push, mcp_stack_pop}` over `Rc<dyn MainControl>` |
| `Shell` | `shells::base_shell::{shell, set_shell, build}` over `Rc<dyn BaseShell>` |
| hooks | `hook::{register, apply, exists}`, `HookFn::{Rust, Lua}`; args/results are omnilua `Value`s (hooks get `t.mname` userdata) |
| `ExitHookA` | `hook::HookArray::exit_hook_a()` |
| `dbg` | `tools::dbg` free functions over thread-local state |
| `ModuleA`, `MRC`, `Cache`, `Hub` | their `singleton(..)`, `MRC::clear()` |
| Lua VM | `lua::sandbox::with_lua(\|lua\| ..)`: one omnilua VM per process |
| module lists `mA` | `&[main_control::MRef]`, `MRef = Rc<RefCell<MName>>` |
| flags in myGlobals (`prtHdr`, `ModuleName`, `s_warning`, ...) | thread-local cells in the owning module (add as needed; keep the Lua name in a comment) |

### MainControl modes

`main_control.rs` holds the base functions of MainControl.lua as free
functions `pub fn setenv(mc: &dyn MainControl, argT: &ArgT)` and the trait
`MainControl` whose action methods default to those base functions (= the
load meaning). Each `mc/<mode>.rs` defines a struct and implements the trait,
overriding the actions its Lua table reassigns (`M.setenv =
MainControl.unsetenv` -> `fn setenv(&self, a: &ArgT) { main_control::unsetenv(self, a) }`).
`main_control::build(name, mode)` is the factory (`MainControl.build`).

## Lua VM and sandbox

`lua/sandbox.rs` builds one omnilua `Lua` per process (thread-local) and the
`sandbox_env` table of src/sandbox.lua: the same safe subset of `string`,
`table`, `os`, `io`, `math`, `package`, plus every modulefile function. Each
modulefile function is a Rust closure that calls `modfuncs::<name>(lua, args)`
with signature `fn(&Lua, Variadic<Value>) -> omnilua::Result<Variadic<Value>>`.
modfuncs validates args (l_build_check_argT) into `modfuncs::ArgT` and calls
the current `mcp`. `sandbox_registration{}` adds entries to `sandbox_env`.
Modulefiles run with `Chunk::set_environment(sandbox_env)`.

`lua/shims.rs` installs `package.preload` entries so site Lua that does
`require("X")` gets a Rust-backed table (status: strict, declare,
string_utils, Dbg, Cosmic, Hook, FrameStk, MName, posix, lfs, i18n,
serializeTbl, lmod_system_execute, Pkg/StandardPackage are wired; the ones
that call unported modules panic with `todo!` until those land):

- `Hook`: `register(name, fn)`, `apply(name, ...)`; known hooks: load,
  unload, load_spider, startup, finalize, avail, isVisibleHook,
  reverseMapPathFilter, spider_decoration, decorate_module, msgHook, ...
- `strict`, `declare` (no-op / `declare(name)` makes a global),
  `string_utils` (installs `string.split`, `string.escape`, `trim`, ...),
  `Dbg` (`dbg:start/print/fini/active/printT`, via `require("Dbg"):dbg()`),
  `Cosmic` (`Cosmic:singleton():assign/value/get`),
  `FrameStk` (`FrameStk:singleton():mt()`, `:sn()`, `:fullName()`),
  `MName`
  (`MName:new("mt",name)` with `:version`, `:sn`, `:userName`, `:fullName`,
  `:defaultKind`, `:isVisible`), `posix` and `lfs` minimal subset (`dir`,
  `attributes`, `getenv`, `setenv`, `uname`, `stat`), `fileOps` functions,
  `lmod_system_execute`, `serializeTbl`, `Pkg`/`StandardPackage`.
- globals: `masterTbl()`, `i18n(...)`, `loaded_modules()`,
  `sandbox_registration{}`, `LmodError`/`LmodMessage`/..., `pathJoin`.
- Not provided because Lmod has no such API: `MT:mt()`/`mt:getStatus()`
  (rt/pecos/SitePackage.lua only reaches it on a path the test never runs).

### Site Lua API (`lua/site_api.rs`)

What a SitePackage.lua / hook file / lmodrc can use beyond the list above
(test: `tests/site_api.rs` runs every contrib/*/SitePackage.lua):

- globals: `ExitHookA.register(fn)` (run at exit like Lmod, `.` or `:`),
  `epoch`, `parseVersion`, `pairsByKeys`, `deepcopy`, `inheritsFrom`,
  `TermWidth`, `haveTermSupport`, `connected2Term`, `optionTbl`, `quiet`,
  `expert`, `cmdDir`, `usrCacheDir`, `getMT` (the MT string), `LmodErrorExit`,
  `length`, `build_fullName`, `path2pathA`, `loadModuleFile{file=,...}`,
  `Hub` (unported table), `posix`, `lfs`.
- `mcp`, `MCP`: context queries only (`name`, `mode`, `tcl_mode`,
  `myFileName`, `myModuleName`, `myModuleFullName`, `myModuleUsrName`,
  `myModuleVersion`, `myShellName`, `myShellType`). Other methods raise an
  error that names the modulefile function to call instead.
- `Shell`: `name`, `type`, `real_shell`, `isActive`.
- `FrameStk`: also `count`, `atTop`, `empty`, `fn`. `MT` (`MT:singleton()`,
  `frameStk:mt()`): `status`, `fullName`, `userName`, `exists`, `have`,
  `haveProperty`, `version`, `fn`, `stackDepth`, `empty`, `getfamily`,
  `list(kind, status)`. `MName` (and `t.mname` in hooks): also `fn`,
  `isloaded`, `valid`, `stackDepth`.
- `require`: `MT`, `json` (`encode` only), `BeautifulTbl`, `ColumnTable`
  (`:new{...}:build_tbl()`), `Banner` (`singleton():width/border/bannerStr`),
  `PkgBase`, `posix.unistd`, `posix.sys.stat`, `posix.syslog`, `posix.pwd`,
  `posix.sys.time`, `posix.libgen`, `posix.glob`. Every other
  Lmod module name (src/, tools/, shells/) loads as `true` (global-only
  files) or as a table that errors on use (`Cache`, `ModuleA`, `MRC`,
  `Spider`, `Var`, ...), never as Lmod's Lua source from `src/`.
- `posix`: also `getpid`, `getuid`, `geteuid`, `getgid`, `getppid`,
  `getcwd`, `readlink`, `stat` (luaposix 36 legacy form), `openlog`,
  `closelog`, `syslog` (table: `openlog/syslog/closelog/LOG_*`, libc),
  `getlogin`, `getpwuid` (`pw_name`, `pw_dir`, `pw_shell`, `pw_gecos`,
  `pw_uid`, `pw_gid`), `gettimeofday`, `basename`, `dirname`, `glob`,
  `mkdir`. `posix.sys.stat.stat/lstat/mkdir` return `nil, msg, errno` on
  failure like luaposix. Absent luaposix names (raise "attempt to call a nil
  value"): `fork`, `exec*`, `wait`, `pipe`, `dup*`, `kill`, `signal`,
  `sleep`, `time`/`clock_gettime`, `chmod`, `chown`, `umask`, `link`,
  `symlink`, `unlink`, `rename`, `rmdir`, `opendir`/`dir`/`files`, `fnmatch`,
  `getgrgid`/`getgrnam`, `getpwnam`, `getgroups`, `setuid`/`setgid`,
  `isatty`, `ttyname`, `errno`, `posix.fcntl`, `posix.sys.socket`,
  `posix.termio`, `posix.poll`, `posix.signal`, `posix.sys.wait`.
  `lfs`: also `symlinkattributes`, `touch`, `rmdir`, `chdir`.
- Differs from Lua Lmod: `posix` is a global (luaposix < 34 set it; the
  contrib files need it). Modulefiles see only sandbox.lua's `posix`/`lfs`
  subsets.

## omnilua gaps

1. The Lua pattern engine (`string.find/match/gmatch/gsub`) is private in
   omnilua. Rust code needs it to port Lmod's pattern code faithfully.
   Workaround: `tools/lua_pattern.rs`, a port of the lstrlib.c matcher
   (`find`, `lmatch`, `match1`, `gmatch`, `gsub`, `gsub_n`, `gsub_fn`).
2. Default chunk name is `chunk`: `lua.load("local x=1\nfoo()").exec()`
   gives `[string "chunk"]:2: ...`; Lua gives `[string "local x = 1..."]:2:`.
   Workaround: `sandbox_run` sets the source as the chunk name (tested).
3. Lua 5.4 number formatting: `tostring(5.0)` is `"5.0"`; Lmod's gold files
   come from Lua 5.1 (`"5"`). Workaround: the bridge passes integral floats
   to Lua as integers, and Rust formats numbers with `lval::fmt_num`
   (`%.14g`). Runtime error texts are 5.4 style (`attempt to call a nil value
   (global 'foo')`); Lmod CI passes on 5.4 too, so gold files avoid them.
   If a test needs 5.1 behavior, `Lua::new_versioned(LuaVersion::V51)` is
   the switch to try.
4. `os.date()` with no args is not used from Rust; `file_ops::os_date()`
   shells out to `date` for cache-file headers (shortcut).

## Test switch

`rt/common_funcs.sh` has `rmodRun`: with `RMOD_BIN` set, a call
`$LUA_EXEC <dir>/<name>.in.lua args` runs `$RMOD_BIN <name> args`
(`ml_cmd` -> `ml`). All helpers (`runLmod`, `runFish`, `runNushell`, `runR`,
`runJson`, `runSpiderCmd`, `runSh2MF`/`buildSh2MF`, `runCkMTSyntax`,
`runSettargBash`, `buildNewDB`, `EPOCH`, `userCacheDir`,
`runLmodProtectedVars`) go through it. The step header in `_stderr.NNN` still
shows the Lua command, so gold files do not change. Unset: unchanged behavior.

`tm` (Hermes `CleanEnv`) deletes all env vars except a keep list, so
`RMOD_BIN=... tm` does not reach the test. `BASH_ENV` is kept, and bash
sources it, so pass RMOD_BIN through a file (see CLAUDE.md).

Later (tdesc files that call Lua directly, not covered by the switch):
- `csh_swap`, `help`, `jsonShell`: call `$LUA_EXEC src/lmod.in.lua` directly.
- `end2end`: builds and installs Lmod with configure/make.
- `cache`, `build_cache`, `modulerc`, `tabcompl`: call `spiderCacheSupport.in.lua` / `spider.in.lua` directly.
- `load`: symlinks `myModuleCmd` to `src/lmod.in.lua`.
- scripts under `proj_mgmt/` used by tests (`epoch` is covered).
- `buildNewDB` also writes `luac` bytecode (`*.luac_5.x`); the Rust cache
  reader must ignore bytecode files and read the `.lua` text form.

## Phase plan

Phase 0 (done): skeleton, contract signatures, ported shared core, test
switch. Phase 1: the work packages below, in parallel. Each agent owns only
its files and may read any file. A needed signature change in another
package's file is a one-line request to that owner.

## Work packages (phase 1)

Already in parallel staging crates (`rmod_staging/<pkg>/`, merged later into
the skeleton files named here): markdown (markdown_*.rs), cli (tools/optiks.rs,
options.rs, parse_version.rs), settarg (settarg/*, cmd/settarg_cmd.rs), sh2mf
(cmd/sh_to_modulefile.rs, convert_sh2mf.rs, tools/capture.rs), textfmt
(tools/{column_table,beautiful_tbl,term_width,banner}.rs, colorize.rs,
pager.rs), shells (shells/*), configreport (configuration.rs report part),
smalltools (cmd/{addto,clear_lmod,epoch,ml}.rs).

Remaining packages, similar size (Lua lines), disjoint file ownership:

| WP | Files (rmod/src/) | Lua lines |
|---|---|---|
| 1 Module table | mt.rs, frame_stk.rs, collection_file_a.rs | ~2250 |
| 2 Names and rc | mname.rs, mn_*.rs, mrc.rs, mrc_funcs.rs, mrc_load.rs, mrc_sandbox.rs | ~2800 |
| 3 Module tree | module_a.rs, location_t.rs, dir_tree.rs, tools/mf_base.rs, mf_lua.rs, mf_tcl.rs | ~2000 |
| 4 Spider and cache | spider.rs, cache.rs, cmd/spider.rs, cmd/spider_cache_support.rs, cmd/check_module_tree_syntax.rs | ~4200 |
| 5 MainControl | main_control.rs, mc/*.rs | ~4900 |
| 6 Hub and commands | hub.rs, cmdfuncs.rs, cmd/lmod.rs, exec.rs, print_env_t.rs, timer.rs | ~3900 |
| 7 Modulefile runtime | modfuncs.rs, load_module_file.rs, hook.rs, pkg.rs, read_lmodrc.rs, my_config.rs, utils.rs (below the core marker), tools/file_ops.rs (below the marker), tools/base64.rs, tools/lmod_system_execute.rs, cmd/compute_hash_sum.rs | ~4600 |

Core (owner of shared files; small changes on request): lval.rs,
lua/{bridge,sandbox,shims}.rs, tools/{lua_pattern,string_utils,serialize_tbl,
json,i18n,cosmic,dbg}.rs, my_globals.rs, var.rs, version.rs, lib.rs, mod.rs
files, Cargo.toml.

Order: WP1-3 and 7 can start at once (they only call down into core).
WP5 and WP6 need WP1-3 bodies to run tests but can be written against the
signatures. First end-to-end target: `rt/always` (use/load/list/unload).
Each package keeps unit tests next to its code and runs its rt tests.

## Open risks

- Output order: Lmod sometimes iterates `pairs()` (hash order) where gold
  files still pass on Lua 5.1-5.4, so the order cannot matter there; Rust
  uses sorted maps. If a test does depend on 5.1 hash order, it must be
  matched case by case.
- Spider cache files are Lua; reading big caches through omnilua may be slow.
- `buildNewDB` in rt writes `luac` bytecode next to the `.lua` cache; Rmod
  must read only the text form.
- Signature churn: phase 0 signatures were written from the Lua callers but
  not exercised; expect small changes, coordinated through the owner file.
