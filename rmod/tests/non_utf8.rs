//! Non-UTF-8 bytes pass through untouched, as in Lua Lmod (Lua strings are bytes).
//! Expected bytes were checked against `lua src/lmod.in.lua bash ...`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, Output};

fn os(b: &[u8]) -> &OsStr {
    OsStr::from_bytes(b)
}

/// A module tree: mf/{a,caf,lat,tcl8} and mf\xe9/b (a non-UTF-8 directory name).
fn tree() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("non_utf8");
    let files: [(&[u8], &[u8]); 6] = [
        (b"mf/a/1.0.lua", b"prepend_path(\"PATH\",\"/x y/bin\")\n"),
        (b"mf/caf/1.0.lua", b"setenv(\"X\",\"caf\\233\")\nsetenv(\"Y\", os.getenv(\"NU8\") or \"nil\")\n"),
        (b"mf/lat/1.0.lua", b"-- Auteur: Ren\xe9\nsetenv(\"LAT\",\"ok\")\n"),
        (b"mf/tcl8/1.0", b"#%Module\nsetenv TCL8 \"v\xe9\"\n"),
        (b"mf\xe9/b/1.lua", b"setenv(\"B\",\"1\")\n"),
        (b"home/.keep", b""),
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
