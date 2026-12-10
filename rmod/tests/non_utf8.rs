//! Non-UTF-8 bytes pass through untouched, as in Lua Lmod (Lua strings are bytes).
//! Expected bytes were checked against `lua src/lmod.in.lua bash ...`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, Output};

fn os(b: &[u8]) -> &OsStr {
    OsStr::from_bytes(b)
}

/// A module tree: mf/{a,caf,lat,tcl8,src} and mf\xe9/{b,pk} (a non-UTF-8 directory name).
/// Written once: tests run in parallel threads, and a rewrite while another
/// test's rmod reads a file gives it an empty modulefile.
fn tree() -> PathBuf {
    static TREE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    TREE.get_or_init(make_tree).clone()
}

fn make_tree() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("non_utf8");
    let src = format!("source_sh('bash','{}/src.sh')\n", d.display());
    let files: [(&[u8], &[u8]); 9] = [
        (b"mf/a/1.0.lua", b"prepend_path(\"PATH\",\"/x y/bin\")\n"),
        (b"mf/caf/1.0.lua", b"setenv(\"X\",\"caf\\233\")\nsetenv(\"Y\", os.getenv(\"NU8\") or \"nil\")\n"),
        (b"mf/lat/1.0.lua", b"-- Auteur: Ren\xe9\nsetenv(\"LAT\",\"ok\")\n"),
        (b"mf/tcl8/1.0", b"#%Module\nsetenv TCL8 \"v\xe9\"\n"),
        (b"mf\xe9/b/1.lua", b"setenv(\"B\",\"1\")\n"),
        (b"home/.keep", b""),
        (b"mf\xe9/pk/1.0.lua", b"local p = require(\"posix\")\nsetenv(\"PG\", tostring(p.getenv(\"NU8\")))\nprepend_path(\"PATH\", pathJoin(myFileName():match(\"(.*)/\"), \"bin\"))\n"),
        (b"src.sh", b"export SRC_V=$'v\\xe9'\nexport PATH=$'/opt/\\xe9/bin':$PATH\n"),
        (b"mf/src/1.0.lua", src.as_bytes()),
    ];
    for (p, body) in files {
        let p = d.join(os(p));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    d
}

fn lmod(env: &[(&str, &[u8])], args: &[&[u8]]) -> Output {
    let d = tree();
    let mut c = Command::new(env!("CARGO_BIN_EXE_rmod"));
    c.env_clear().env("HOME", d.join("home")).env("PATH", "/usr/bin:/bin").env("MODULEPATH", d.join("mf"));
    for (k, v) in env {
        c.env(k, os(v));
    }
    c.arg("lmod").arg("bash").args(args.iter().map(|a| os(a))).output().unwrap()
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn non_utf8_path_is_kept_on_load_and_unload() {
    let o = lmod(&[("PATH", b"/home/ren\xe9/bin:/usr/bin:/bin")], &[b"load", b"a"]);
    assert!(has(&o.stdout, b"PATH=/x\\ y/bin:/home/ren\xe9/bin:/usr/bin:/bin;"), "{}", String::from_utf8_lossy(&o.stdout));

    // unload after eval of the load output: PATH loses only /x y/bin.
    let rmod = env!("CARGO_BIN_EXE_rmod");
    let script = format!("eval \"$('{rmod}' lmod bash load a)\"; '{rmod}' lmod bash unload a");
    let d = tree();
    let o = Command::new("/bin/bash")
        .env_clear()
        .env("HOME", d.join("home"))
        .env("MODULEPATH", d.join("mf"))
        .env("PATH", os(b"/home/ren\xe9/bin:/usr/bin:/bin"))
        .args(["-c", &script])
        .output()
        .unwrap();
    assert!(!has(&o.stdout, b"unset PATH;"), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(has(&o.stdout, b"PATH=/home/ren\xe9/bin:/usr/bin:/bin;"), "{}", String::from_utf8_lossy(&o.stdout));
}

#[test]
fn non_utf8_modulepath() {
    let d = tree();
    let mut mp = d.as_os_str().as_bytes().to_vec();
    mp.extend_from_slice(b"/mf\xe9");
    let o = lmod(&[("MODULEPATH", &mp)], &[b"load", b"b"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(has(&o.stdout, b"B=1;"));
    assert!(has(&o.stdout, b"/mf\xe9/b/1.lua"));
}

#[test]
fn latin1_modulefile_loads() {
    let o = lmod(&[], &[b"load", b"lat"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(has(&o.stdout, b"LAT=ok;"));
}

#[test]
fn lua_strings_and_getenv_keep_bytes() {
    let o = lmod(&[("NU8", b"r\xe9")], &[b"load", b"caf"]);
    assert!(has(&o.stdout, b"X=caf\xe9;"), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(has(&o.stdout, b"Y=r\xe9;"));
    let o = lmod(&[("NU8", b"r\xe9")], &[b"show", b"caf"]);
    assert!(has(&o.stderr, b"setenv(\"X\",\"caf\xe9\")"), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn non_utf8_arg_does_not_panic() {
    let o = lmod(&[], &[b"load", b"a\xff"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(has(&o.stderr, b"\"a\xff\""), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn tcl_latin1_value_is_byte_identical() {
    if Command::new("tclsh").arg("/dev/null").output().is_err() {
        return;
    }
    let o = lmod(&[], &[b"load", b"tcl8"]);
    assert!(has(&o.stdout, b"TCL8=v\xe9;"), "{}", String::from_utf8_lossy(&o.stdout));
}

/// Run a bash script with rmod as `m`; returns stdout+stderr of the script.
fn session(home: &str, mpath: &[u8], script: &str) -> Output {
    let d = tree();
    let home = d.join(home);
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let rmod = env!("CARGO_BIN_EXE_rmod");
    Command::new("/bin/bash")
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("MODULEPATH", os(mpath))
        .env("NU8", os(b"r\xe9"))
        .env("LMOD_SHORT_TIME", "0")
        .args(["-c", &format!("m() {{ eval \"$('{rmod}' lmod bash \"$@\")\"; }}\n{script}")])
        .output()
        .unwrap()
}

fn mf_e9() -> Vec<u8> {
    let mut mp = tree().as_os_str().as_bytes().to_vec();
    mp.extend_from_slice(b"/mf\xe9");
    mp
}

#[test]
fn save_restore_keeps_non_utf8_modulepath() {
    let o = session("home_sr", &mf_e9(), "m load pk; m avail 2>&1; m save x; m purge; m restore x; m avail 2>&1; echo \"MP=$MODULEPATH\"; echo \"P=$PATH\"; echo \"PG=$PG\"");
    let mut want = b"MP=".to_vec();
    want.extend(mf_e9());
    want.push(b'\n');
    assert!(has(&o.stdout, &want), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(has(&o.stdout, b"/mf\xe9/pk/bin:/usr/bin:/bin\n"));
    assert!(has(&o.stdout, b"PG=r\xe9\n"));
    assert!(!has(&o.stdout, b"\xf4\x8f"));
    // avail finds pk both times (before save and after restore).
    assert_eq!(o.stdout.windows(6).filter(|w| w == b"pk/1.0").count(), 2, "{}", String::from_utf8_lossy(&o.stdout));
}

#[test]
fn source_sh_keeps_bytes() {
    let o = lmod(&[], &[b"load", b"src"]);
    assert!(has(&o.stdout, b"SRC_V=v\xe9;"), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(has(&o.stdout, b"/opt/\xe9/bin"));
    assert!(!has(&o.stdout, b"\xf4\x8f"));
}

#[test]
fn spider_cache_write_and_read_keep_bytes() {
    // spider -o spiderT writes the raw byte, and avail reads it back as a user cache.
    let mp = mf_e9();
    let rmod = env!("CARGO_BIN_EXE_rmod");
    let script = format!("mkdir -p ~/.cache/lmod; '{rmod}' spider -o spiderT \"$MODULEPATH\" > ~/.cache/lmod/spiderT.lua; cat ~/.cache/lmod/spiderT.lua; LMOD_TRACING=yes m -t spider 2>&1");
    let o = session("home_cache", &mp, &script);
    assert!(has(&o.stdout, &mp) && !has(&o.stdout, b"\xf4\x8f"), "{}", String::from_utf8_lossy(&o.stdout));
    // The cache key read back matches MODULEPATH: dynamic (cached) search, not a full one.
    let mut dyn_msg = b"dynamic spider search on ".to_vec();
    dyn_msg.extend_from_slice(&mp);
    assert!(has(&o.stdout, &dyn_msg), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(has(&o.stdout, b"pk/1.0\n"));
}
