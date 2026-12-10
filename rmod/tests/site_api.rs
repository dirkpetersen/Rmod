//! The Lua API that site Lua (SitePackage.lua, hooks) uses: run each
//! contrib/*/SitePackage.lua through a `load foo` + `unload foo` in bash and
//! check that the hooks and ExitHookA functions ran. syslog and `logger`
//! are stubbed to write to a record file. The expected records were checked
//! against Lua Lmod (with a global `posix`, which the contrib files need).

use std::path::{Path, PathBuf};
use std::process::Command;

const WRAPPER: &str = r#"
local rec = os.getenv("REC")
local function w(s) local f = assert(io.open(rec, "a")); f:write(s, "\n"); f:close() end
local posix = require("posix")
rawset(_G, "posix", posix)
posix.syslog = { openlog = function(id) w("openlog " .. id) end,
                 syslog = function(p, m) w("syslog " .. p .. " " .. m:gsub("[Tt][Ii][Mm][Ee]=%S+", "time=T"):gsub("[Hh][Oo][Ss][Tt]=%S+", "host=H")) end,
                 closelog = function() w("closelog") end, LOG_INFO = 6 }
dofile(os.getenv("CONTRIB_SP"))
"#;

/// Run `load foo` then `unload foo` with `site_pkg` as the site's
/// SitePackage.lua; returns (bash output, record lines).
fn run(name: &str, site_pkg: &Path) -> (String, Vec<String>) {
    let d = std::env::temp_dir().join(format!("rmod_site_api_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for sub in ["mf/foo", "mf/bar", "bin", "sp", "home"] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    std::fs::write(d.join("mf/foo/1.0.lua"), "setenv(\"FOO\",\"1\") depends_on(\"bar\")\n").unwrap();
    std::fs::write(d.join("mf/bar/2.0.lua"), "setenv(\"BAR\",\"1\")\n").unwrap();
    let logger = d.join("bin/logger");
    std::fs::write(&logger, "#!/bin/sh\necho \"logger $*\" >> \"$REC\"\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&logger, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(d.join("sp/SitePackage.lua"), WRAPPER).unwrap();
    let rec = d.join("rec");
    let l = format!("{} lmod", env!("CARGO_BIN_EXE_rmod"));
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!("eval \"$({l} bash load foo)\"; echo RC=$? FOO=$FOO; eval \"$({l} bash unload foo)\"; echo FOO=$FOO"))
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", d.join("bin").display()))
        .env("HOME", d.join("home"))
        .env("USER", "tester")
        .env("REC", &rec)
        .env("CONTRIB_SP", site_pkg)
        .env("MODULEPATH", d.join("mf"))
        .env("LMOD_PACKAGE_PATH", d.join("sp"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let mf = d.join("mf").display().to_string();
    let recs = std::fs::read_to_string(&rec).unwrap_or_default().lines().map(|l| l.replace(&mf, "MF")).collect();
    let _ = std::fs::remove_dir_all(&d);
    (text, recs)
}

fn contrib(sub: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../contrib").join(sub).join("SitePackage.lua")
}

const SYSLOG_EXIT: [&str; 2] = ["openlog ModuleUsageTracking", "closelog"];

#[test]
fn contrib_site_packages_run_and_fire_hooks() {
    let usage = |fmt: &dyn Fn(&str, &str) -> String| -> Vec<String> {
        let mut v = vec![SYSLOG_EXIT[0].to_string()];
        v.push(fmt("bar/2.0", "MF/bar/2.0.lua"));
        v.push(fmt("foo/1.0", "MF/foo/1.0.lua"));
        v.extend(["closelog", SYSLOG_EXIT[0], "closelog"].map(String::from));
        v
    };
    let logger_more = |rest: &str| format!("logger -t lmod -p user.notice -- username=tester, jobid=, {rest}");
    let cases: Vec<(&str, Vec<String>)> = vec![
        ("tracking_module_usage/gen_1", usage(&|m, f| format!("syslog 6 user=tester module={m} path={f} host=H time=T"))),
        ("tracking_module_usage/gen_2", usage(&|m, f| format!("syslog 6 user=tester module={m} path={f} host=H time=T"))),
        ("Bright", usage(&|m, f| format!("syslog 6 USER=tester JOB_ID=unknown MODULE={m} FULLPATH={f} host=H time=T"))),
        ("TACC", {
            // TACC keeps its messages in a hash table: compare sorted.
            let mut v = usage(&|m, f| format!("syslog 6 user='tester' module='{m}' path='{f}' host=H time=T"));
            v.sort();
            v
        }),
        ("more_hooks", vec![
            logger_more("cmd=load, args=foo"),
            logger_more("userload=no, module=bar/2.0, fn=MF/bar/2.0.lua"),
            logger_more("userload=yes, module=foo/1.0, fn=MF/foo/1.0.lua"),
            logger_more("cmd=unload, args=foo"),
        ]),
        ("hook", ["bar/2.0", "foo/1.0"].iter().map(|m| format!("logger -t lmod -p local0.info user=tester,module={m},fn=MF/{m}.lua,job=unknown")).collect()),
        ("Personal", vec![]),
        ("SitePackage", vec![]),
    ];
    for (sub, want) in cases {
        let (out, mut recs) = run(&sub.replace('/', "_"), &contrib(sub));
        assert_eq!(out, "RC=0 FOO=1\nFOO=\n", "{sub}: {out}");
        if sub == "TACC" {
            recs.sort();
        }
        assert_eq!(recs, want, "{sub}");
    }
}

/// The API list of RMOD_DESIGN.md ("Site Lua API"); expected values are Lua Lmod's.
#[test]
fn site_lua_api() {
    let sp = std::env::temp_dir().join(format!("rmod_site_api_{}_probe.lua", std::process::id()));
    std::fs::write(&sp, include_str!("fixtures/site_api/SitePackage.lua")).unwrap();
    let (out, recs) = run("api", &sp);
    let _ = std::fs::remove_file(&sp);
    assert_eq!(out, "RC=0 FOO=1\nFOO=\n");
    let want = include_str!("fixtures/site_api/expected.txt");
    assert_eq!(recs.join("\n") + "\n", want);
}
