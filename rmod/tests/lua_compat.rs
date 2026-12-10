//! Lua 5.1 (Lmod gold files) vs omnilua (Lua 5.4) check over every Lua text
//! the rt tests feed to Lmod. Run with output:
//!   cargo test --test lua_compat -- --nocapture
//!
//! - compile: every *.lua under rt/ (not t1/), messageDir, init/lmodrc.lua,
//!   settarg/settarg_rc.lua, src/SitePackage.lua, and the Lua that
//!   `tclsh src/tcl2lua.tcl` / `src/RC2lua.tcl` print for the TCL files in rt/.
//!   A file only counts as a failure if Lua 5.1 compiles it.
//! - data: run the pure-data files (messageDir, lmodrc, settarg rc, spider
//!   caches) in an empty env and compare serializeTbl of the env with
//!   `lua rmod/tests_lua/lua51_compat.lua data FILE` (system lua is 5.1).
//!   Skipped when `lua` is missing.
//! Each failure is retried in `Lua::new_versioned(LuaVersion::V51)`.

use omnilua::{Lua, LuaVersion, Table, Value};
use rmod::lua::{bridge, sandbox};
use rmod::lval::LVal;
use rmod::tools::serialize_tbl::{serialize_tbl, Opts};
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).canonicalize().unwrap()
}

fn rel(p: &Path) -> String {
    p.strip_prefix(root()).unwrap_or(p).display().to_string()
}

/// All files under `dir`, not following symlinked dirs, skipping t1/ (test output).
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(md) = std::fs::symlink_metadata(&p) else { continue };
        if md.is_dir() {
            if e.file_name() != "t1" {
                walk(&p, out);
            }
        } else if p.is_file() {
            out.push(p);
        }
    }
}

fn rt_files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    walk(&root().join("rt"), &mut v);
    v.sort();
    v
}

fn is_lua(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "lua")
}

fn name(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

fn is_data(p: &Path) -> bool {
    let r = rel(p);
    let n = name(p);
    r.starts_with("messageDir/")
        || n == "lmodrc.lua"
        || n == ".lmodrc.lua"
        || n == "settarg_rc.lua"
        || n == ".settarg.lua"
        || n.starts_with("spiderT")
        || n == "bad_cache.lua"
}

/// Lua files Lmod reads with loadfile (a first line starting with '#' is skipped).
fn is_loadfile(p: &Path) -> bool {
    is_data(p) || name(p).contains("SitePackage") || name(p).contains("hooks") || name(p) == "lmod_config.lua"
}

fn lua_files() -> Vec<PathBuf> {
    let r = root();
    let mut v: Vec<PathBuf> = rt_files().into_iter().filter(|p| is_lua(p)).collect();
    let mut md = Vec::new();
    walk(&r.join("messageDir"), &mut md);
    v.extend(md.into_iter().filter(|p| is_lua(p)));
    v.extend(["init/lmodrc.lua", "settarg/settarg_rc.lua", "src/SitePackage.lua"].map(|f| r.join(f)));
    v
}

fn is_tcl_rc(p: &Path) -> bool {
    let n = name(p);
    matches!(n.as_str(), ".modulerc" | ".version" | "dot.modulerc" | "modulerc" | "rc")
        || n.starts_with("modrc")
        || p.parent().is_some_and(|d| d.ends_with("modulerc.d"))
}

/// (tcl modulefiles, tcl rc files) under rt/.
fn tcl_files() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut mf, mut rc) = (Vec::new(), Vec::new());
    for p in rt_files().into_iter().filter(|p| !is_lua(p)) {
        let head: Vec<u8> = std::fs::read(&p).unwrap_or_default().into_iter().take(8).collect();
        if is_tcl_rc(&p) {
            rc.push(p);
        } else if head.starts_with(b"#%Module") {
            mf.push(p);
        }
    }
    (mf, rc)
}

/// Text after Lua's loadfile rule: drop a first line that starts with '#'.
fn skip_hash_line(code: &[u8]) -> &[u8] {
    if code.first() == Some(&b'#') {
        let nl = code.iter().position(|&c| c == b'\n').unwrap_or(code.len());
        return &code[nl..];
    }
    code
}

/// Lua 5.1 load result (loadfile for `path`, else loadstring of `code`); None if `lua` is missing.
fn lua51_load(path: Option<&Path>, code: &[u8]) -> Option<Result<(), String>> {
    use std::io::Write;
    let arg = path.map(|p| p.display().to_string()).unwrap_or("-".into());
    let mut child = Command::new("lua")
        .args(["rmod/tests_lua/lua51_compat.lua", "compile", &arg])
        .current_dir(root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take().unwrap().write_all(if path.is_some() { b"" } else { code }).ok()?;
    let out = child.wait_with_output().ok()?;
    let msg = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
    Some(if msg == "ok" { Ok(()) } else { Err(msg) })
}

struct Report {
    ok: usize,
    fail: Vec<String>,
    both_fail: usize,
}

impl Report {
    fn new() -> Self {
        Report { ok: 0, fail: Vec::new(), both_fail: 0 }
    }
    /// Record one compile. `loadfile`: Some(path) for files Lmod reads with
    /// loadfile; None for text Lmod runs with loadstring (chunk name = text,
    /// so syntax error texts in gold files can be compared).
    fn check(&mut self, label: &str, loadfile: Option<&Path>, code: &[u8]) {
        let chunk: &[u8] = if loadfile.is_some() { label.as_bytes() } else { code };
        let first = |e: &str| e.lines().next().unwrap_or("").to_string();
        // Lua's loadfile skips a first line that starts with '#' (init/lmodrc.lua
        // has one); omnilua's in-memory load does not, so Rust readers must do it.
        let code = if loadfile.is_some() { skip_hash_line(code) } else { code };
        let got = sandbox::with_lua(|lua| {
            lua.load(code).set_name(chunk).set_environment(sandbox::sandbox_env(lua)).into_function().map(|_| ()).map_err(|e| e.to_string())
        });
        let Err(e) = got else {
            self.ok += 1;
            return;
        };
        if let Some(Err(want)) = lua51_load(loadfile, code) {
            // Gold files show syntax errors of loadstring text: they must match.
            if loadfile.is_some() || first(&e) == want {
                self.both_fail += 1;
            } else {
                self.fail.push(format!("{label}: error text: omnilua `{}` vs lua5.1 `{want}`", first(&e)));
            }
            return;
        }
        let v51 = match Lua::new_versioned(LuaVersion::V51).load(code).set_name(chunk).into_function() {
            Ok(_) => "V51: ok".to_string(),
            Err(e) => format!("V51: {}", first(&e.to_string())),
        };
        self.fail.push(format!("{label}: {} [{v51}]", first(&e)));
    }
    fn print(&self, what: &str) -> usize {
        println!("== {what}: {} ok, {} fail, {} fail in Lua 5.1 too", self.ok, self.fail.len(), self.both_fail);
        for f in &self.fail {
            println!("   FAIL {f}");
        }
        self.fail.len()
    }
}

#[test]
fn compile_lua_files() {
    let mut r = Report::new();
    for p in lua_files() {
        let code = std::fs::read(&p).unwrap();
        // Lmod reads modulefiles and modulerc files as text (loadstring), the rest with loadfile.
        r.check(&rel(&p), is_loadfile(&p).then_some(p.as_path()), &code);
    }
    assert_eq!(r.print("Lua files"), 0);
}

/// Run `tclsh <prog> args` from the repo root; stdout or None on error.
fn tclsh(prog: &str, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("tclsh").arg(format!("src/{prog}")).args(args).current_dir(root()).env("LMOD_VERSION", "9.5.1").output().ok()?;
    out.status.success().then_some(out.stdout)
}

#[test]
fn compile_tcl_generated_lua() {
    if Command::new("tclsh").arg("/dev/null").output().is_err() {
        eprintln!("tclsh missing: skipped");
        return;
    }
    let dump = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tcl2lua");
    let (mf, rc) = tcl_files();
    let mut rep = Report::new();
    let mut tcl_err = Vec::new();
    for (p, is_rc) in mf.iter().map(|p| (p, false)).chain(rc.iter().map(|p| (p, true))) {
        let file = rel(p);
        // Same args as loadModuleFile.lua (mode load, shell bash, empty mList).
        let full = format!("{}/{}", name(p.parent().unwrap()), name(p));
        let out = if is_rc {
            tclsh("RC2lua.tcl", &[&file])
        } else {
            tclsh("tcl2lua.tcl", &["-l", "", "-f", &full, "-m", "load", "-u", &full, "-s", "bash", &file])
        };
        let Some(lua) = out else {
            tcl_err.push(file);
            continue;
        };
        let d = dump.join(&file);
        std::fs::create_dir_all(d.parent().unwrap()).unwrap();
        std::fs::write(d.with_extension("gen.lua"), &lua).unwrap();
        rep.check(&format!("{file} (tcl2lua)"), None, &lua);
    }
    println!("== TCL files: {} modulefiles, {} rc files, {} tclsh errors (not a Lua issue), output in {}", mf.len(), rc.len(), tcl_err.len(), dump.display());
    for f in &tcl_err {
        println!("   TCLERR {f}");
    }
    assert_eq!(rep.print("TCL-generated Lua"), 0);
}

fn fake_require(lua: &Lua) -> Value {
    // lmodrc does require("i18n"); both sides get i18n(k) = "i18n:"..k.
    lua.load("return function() return function(k) return 'i18n:' .. k end end").eval().unwrap()
}

/// Empty env that reads globals through __index (loadfile runs in _G).
fn data_env(lua: &Lua) -> omnilua::Result<Table> {
    let env = lua.create_table()?;
    let mt = lua.create_table()?;
    mt.set("__index", lua.globals())?;
    env.set_metatable(Some(&mt))?;
    env.set("require", fake_require(lua))?;
    Ok(env)
}

/// Run `code` in an empty env (plus fake require), serialize env like the dumper.
fn run_data(lua: &Lua, code: &[u8], chunk: &str) -> Result<String, String> {
    let env = data_env(lua).map_err(|e| e.to_string())?;
    let rv: Value = lua.load(skip_hash_line(code)).set_name(chunk).set_environment(env.clone()).eval().map_err(|e| e.to_string())?;
    env.set("return_value", rv).map_err(|e| e.to_string())?;
    env.set("require", Value::Nil).map_err(|e| e.to_string())?;
    let o = Opts { name: Some("_".into()), indent: Some(String::new()), ..Default::default() };
    Ok(serialize_tbl(&o, &LVal::Tbl(bridge::table_to_ltbl(&env))))
}

fn lua51_data(p: &Path) -> Option<String> {
    let out = Command::new("lua").args(["rmod/tests_lua/lua51_compat.lua", "data", &p.display().to_string()]).current_dir(root()).output().ok()?;
    if !out.status.success() {
        return Some(format!("ERROR: {}", String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("")));
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn data_files_match_lua51() {
    if Command::new("lua").arg("-v").output().is_err() {
        eprintln!("lua missing: skipped");
        return;
    }
    let (mut ok, mut both_fail, mut bad) = (0, 0, Vec::new());
    for p in lua_files().into_iter().filter(|p| is_data(p)) {
        let label = rel(&p);
        let code = std::fs::read(&p).unwrap();
        let want = lua51_data(&p).unwrap();
        let got = sandbox::with_lua(|lua| run_data(lua, &code, &format!("@{label}"))).unwrap_or_else(|e| format!("ERROR: {e}"));
        if got == want {
            ok += 1;
            continue;
        }
        if got.starts_with("ERROR") && want.starts_with("ERROR") {
            both_fail += 1;
            continue;
        }
        let v51 = run_data(&Lua::new_versioned(LuaVersion::V51), &code, &format!("@{label}")).unwrap_or_else(|e| format!("ERROR: {e}"));
        let first_diff = got.lines().zip(want.lines()).find(|(a, b)| a != b).map(|(a, b)| format!("omnilua `{}` vs lua5.1 `{}`", a.trim(), b.trim()));
        bad.push(format!(
            "{label}: {} [V51 {}]",
            first_diff.unwrap_or_else(|| format!("length {} vs {}", got.len(), want.len())),
            if v51 == want { "matches" } else { "differs" }
        ));
    }
    println!("== data files: {ok} match Lua 5.1, {} differ, {both_fail} fail in Lua 5.1 too", bad.len());
    for b in &bad {
        println!("   DIFF {b}");
    }
    assert!(bad.is_empty());
}

/// Site Lua reads files: SitePackage/hook files via require (rt/hook,
/// rt/genesis commonEnv), loadfile (rt/modulerc/loop_modulerc_d.lua), io.open
/// (rt/uitSitePkg). omnilua's Lua::new() has no HostHooks, so all of these
/// fail in the Rmod VM ("no file_loader_hook registered").
#[test]
#[ignore = "fails until lua/sandbox.rs builds the VM with omnilua HostHooks (file_loader, file_open, popen, os_execute)"]
fn sandbox_vm_has_file_hooks() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hooks");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("hashline.lua"), "# -*- lua -*-\nreturn 5\n").unwrap();
    let d = d.display();
    sandbox::with_lua(|lua| {
        for src in [
            format!("return assert(loadfile('{d}/hashline.lua'))()"),
            format!("package.path = '{d}/?.lua;' .. package.path; return require('hashline')"),
            format!("return assert(io.open('{d}/hashline.lua')):read('*l') == '# -*- lua -*-' and 5"),
            "return assert(io.popen('echo 5')):read('*n')".to_string(),
        ] {
            let r: omnilua::Result<i64> = lua.load(src.as_str()).eval();
            assert_eq!(r.map_err(|e| e.to_string()), Ok(5), "{src}");
        }
    });
}

/// The one Lua runtime error text in the gold files (rt/spider/err.txt).
#[test]
fn runtime_error_text_matches_gold() {
    let code = std::fs::read(root().join("rt/spider/mf7/bad/1.0.lua")).unwrap();
    let e = sandbox::with_lua(|lua| sandbox::sandbox_run(lua, &code).map(|_| ())).unwrap_err().to_string();
    assert!(e.starts_with("[string \"local v = nil...\"]:6: attempt to compare number with nil"), "{e}");
}
