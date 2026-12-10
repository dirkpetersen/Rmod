//! Rust port of Lmod's settarg tool (settarg/settarg_cmd.in.lua and friends).
//! omnilua is used only to read Lua data: the settarg_rc / .settarg.lua config
//! files and the _ModuleTable_ / _SettargTable_ tables stored in the environment.

mod tbl;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::env::var;
use tbl::{arr, beautiful_tbl, from_lua, ipairs, is_ws, serialize_tbl, split_ws, Tbl, K, V};

/// Mirrors settarg/Version.lua M.name().
const VERSION_NAME: &str = "9.5.1 2026-11-30 16:33 -06:00";
/// Used when no settarg_rc.lua sits next to the executable (the Lua tool ships it in its own dir).
const DEFAULT_RC: &str = include_str!("settarg_rc.lua");

type Exit = Result<(), i32>;

// ------------------------------------------------------------------ options (Optiks)

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Flag,
    Store,
    Append,
}

const OPTS: &[(&[&str], &str, Act, &str)] = &[
    (&["-h", "-?", "--help"], "cmdHelp", Act::Flag, "This help message"),
    (&["-v", "--version"], "version", Act::Flag, "Print version info and quit"),
    (&["-s", "--shell"], "shell", Act::Store, ""),
    (&["-D", "--debug"], "debug", Act::Flag, ""),
    (&["-t", "--target"], "target", Act::Store, ""),
    (&["-p", "--purge"], "purgeFlag", Act::Flag, "purge all extra fields"),
    (&["--destroy"], "destroyFlag", Act::Flag, "Obliterate all settarg environment variables"),
    (&["--report"], "report", Act::Flag, "Report the settarg configuration table "),
    (&["--stt"], "stt", Act::Flag, "Report the settarg table in the environment"),
    (&["-r", "--remove"], "remOptions", Act::Append, ""),
    (&["--no_cpu_model"], "noCpuModel", Act::Flag, ""),
    (&["--generic_arch"], "genericArch", Act::Flag, ""),
    (&["--no_grouping"], "noGrouping", Act::Flag, ""),
];

#[derive(Default)]
struct Opts {
    flags: BTreeSet<&'static str>,
    vals: BTreeMap<&'static str, Vec<String>>,
    pargs: Vec<String>,
}

impl Opts {
    fn f(&self, dest: &str) -> bool {
        self.flags.contains(dest)
    }
}

fn optiks_error(msg: String) -> i32 {
    eprint!("\nsettargError: {msg}\n");
    1
}

fn find_opt(name: &str) -> Option<&'static (&'static [&'static str], &'static str, Act, &'static str)> {
    OPTS.iter().find(|(names, ..)| {
        names.iter().any(|n| {
            let key = n.trim_start_matches('-');
            key == name || key.replace('_', "-") == name
        })
    })
}

fn parse_args(args: &[String]) -> Result<Opts, i32> {
    let mut o = Opts::default();
    let mut arg_a: VecDeque<String> = args.iter().cloned().collect();
    let mut no_process = false;
    while let Some(mut key) = arg_a.pop_front() {
        let b = key.as_bytes();
        if !no_process && b.len() > 1 && b[0] == b'-' && b[1].is_ascii_alphanumeric() {
            // "-abc" -> "-a" "-b" "-c";  "-ab=x" -> "-a" "-b=x"
            let mut a = Vec::new();
            for j in 1..b.len() {
                if b.get(j + 1) == Some(&b'=') {
                    a.push(format!("-{}", String::from_utf8_lossy(&b[j..])));
                    break;
                }
                a.push(format!("-{}", String::from_utf8_lossy(&b[j..j + 1])));
            }
            for x in a.drain(1..).rev() {
                arg_a.push_front(x);
            }
            key = a.remove(0);
        }
        let body = key.strip_prefix("--").or_else(|| key.strip_prefix('-'));
        let opt_name = body
            .filter(|s| !s.is_empty() && !s.starts_with(['=', '-']))
            .map(|s| s.split('=').next().unwrap().to_string());
        let eq_arg = key.split_once('=').map(|(_, v)| v.to_string());
        if key == "--" {
            no_process = true;
        } else if opt_name.is_none() || no_process {
            o.pargs.push(key);
            no_process = true;
        } else {
            let name = opt_name.unwrap();
            let Some(&(_, dest, act, _)) = find_opt(&name) else {
                return Err(optiks_error(format!("Unknown Option: \"{name}\"\n")));
            };
            if act == Act::Flag {
                o.flags.insert(dest);
                continue;
            }
            let Some(v) = eq_arg.or_else(|| arg_a.pop_front()) else {
                return Err(optiks_error(format!("No value given for option: \"{name}\"\n")));
            };
            let e = o.vals.entry(dest).or_default();
            if act == Act::Store {
                e.clear();
            }
            e.push(v);
        }
    }
    Ok(o)
}

fn build_help_msg() -> String {
    let rows: Vec<Vec<String>> = OPTS
        .iter()
        .map(|(names, dest, act, help)| {
            let disp: Vec<String> = names
                .iter()
                .map(|n| match act {
                    Act::Flag => n.to_string(),
                    _ if n.len() < 3 => format!("{n} {dest}"),
                    _ => format!("{n}={dest}"),
                })
                .collect();
            let help = if help.is_empty() { " " } else { help };
            vec![format!("  {}", disp.join(" ")), help.to_string()]
        })
        .collect();
    format!(
        "Usage: settarg [options] [dbg|opt|...] [anything_else]\n\nOptions:\n{}\n",
        beautiful_tbl(&rows, tbl::term_width().saturating_sub(1))
    )
}

// ------------------------------------------------------------------ Lua data

fn new_lua() -> omnilua::Lua {
    omnilua::Lua::new()
}

/// Run a chunk that assigns global `name` (e.g. "_ModuleTable_={...}") and return that global.
fn load_global(code: &str, name: &str) -> Result<V, String> {
    let lua = new_lua();
    lua.load(code).exec().map_err(|e| e.to_string())?;
    let v: omnilua::Value = lua.globals().get(name).map_err(|e| e.to_string())?;
    Ok(from_lua(&v, 0).unwrap_or(V::T(Tbl::new())))
}

/// base64 as in tools/base64.lua (alphabet with '-' and '_'); decode also takes '+' and '/'.
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encode64(data: &[u8]) -> String {
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn decode64(data: &str) -> String {
    let val = |c: u8| match c {
        b'+' => Some(62),
        b'/' => Some(63),
        _ => B64.iter().position(|&x| x == c).map(|p| p as u32),
    };
    let mut out = Vec::new();
    for g in data.as_bytes().chunks(4) {
        let v: Vec<Option<u32>> = (0..4).map(|i| g.get(i).and_then(|&c| val(c))).collect();
        let (a, b) = (v[0].unwrap_or(0), v[1].unwrap_or(0));
        out.push((a << 2 | b >> 4) as u8);
        if let Some(c) = v[2] {
            out.push(((b << 4 | c >> 2) & 255) as u8);
            if let Some(d) = v[3] {
                out.push(((c << 6 | d) & 255) as u8);
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Join env vars <prefix>001_, <prefix>002_, ... (count limited by <prefix>_Sz_) and decode.
fn get_chunked(prefix: &str) -> Option<String> {
    let sz = var(format!("{prefix}_Sz_")).ok().and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(usize::MAX);
    let s: String = (1..=sz).map_while(|i| var(format!("{prefix}{i:03}_")).ok()).collect();
    (!s.is_empty()).then(|| decode64(&s))
}

// ------------------------------------------------------------------ STT

struct Stt {
    build_scenario_state: Option<String>,
    targ_a: Vec<String>,
    extra_t: BTreeSet<String>,
    version: f64,
}

impl Stt {
    fn load() -> Result<Stt, i32> {
        let Some(s) = get_chunked("_SettargTable") else {
            return Ok(Stt {
                build_scenario_state: Some("unknown".into()),
                targ_a: vec![],
                extra_t: BTreeSet::new(),
                version: 1.0,
            });
        };
        let v = load_global(&s, "_SettargTable_").map_err(|e| {
            eprintln!("settarg: unable to load _SettargTable_: {e}");
            1
        })?;
        let t = v.tbl().cloned().unwrap_or_default();
        let get = |k: &str| t.get(&K::S(k.into()));
        let o = Stt {
            build_scenario_state: get("buildScenarioState").and_then(V::str),
            targ_a: get("targA").and_then(V::tbl).map(|a| ipairs(a).into_iter().filter_map(V::str).collect()).unwrap_or_default(),
            extra_t: get("extraT").and_then(V::tbl).map(|m| m.keys().filter_map(|k| match k { K::S(s) => Some(s.clone()), K::N(n) => Some(n.to_string()) }).collect()).unwrap_or_default(),
            version: match get("version") { Some(V::N(n)) => *n, _ => f64::NAN },
        };
        if o.version != 1.0 {
            let ev = get("version").and_then(V::str).unwrap_or_else(|| "nil".into());
            eprint!("\nSettarg has detected the following error: Settarg Table Versions do not match: \n  settarg table version: 1\n  environment version: {ev}\n\n");
        }
        Ok(o)
    }

    fn get_build_scenario(&self) -> Option<String> {
        self.build_scenario_state.clone().filter(|s| s != "empty")
    }

    fn get_extra(&self) -> String {
        self.extra_t.iter().cloned().collect::<Vec<_>>().join("_")
    }

    fn to_v(&self) -> V {
        let mut t = Tbl::new();
        if let Some(s) = &self.build_scenario_state {
            t.insert(K::S("buildScenarioState".into()), V::S(s.clone()));
        }
        t.insert(K::S("extraT".into()), V::T(self.extra_t.iter().map(|k| (K::S(k.clone()), V::B(true))).collect()));
        t.insert(K::S("targA".into()), arr(self.targ_a.clone()));
        t.insert(K::S("version".into()), V::N(self.version));
        V::T(t)
    }

    fn serialize(&self, pretty: bool) -> String {
        let s = serialize_tbl("_SettargTable_", &self.to_v(), pretty);
        if pretty { s } else { s.chars().filter(|c| !is_ws(*c)).collect() }
    }
}

// ------------------------------------------------------------------ uname

struct Uname {
    os_name: String,
    mach_descript: String,
    mach_name: String,
    mach_family_name: String,
    host_name: String,
}

fn capture(cmd: &str, args: &[&str]) -> String {
    std::process::Command::new(cmd)
        .args(args)
        .stderr(std::process::Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// getUname.lua
fn get_uname(o: &Opts) -> Uname {
    let u = capture("uname", &["-s", "-r", "-m"]);
    let mut it = u.split_whitespace();
    let (sysname, release, machine) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
    let os = sysname.replace([' ', '/'], "_");
    let (mut mach_name, mut mach_descript, mut mach_family) = (machine.to_string(), machine.to_string(), machine.to_string());
    let i86 = machine.len() == 4 && machine.starts_with('i') && machine.ends_with("86") && (b'3'..=b'6').contains(&machine.as_bytes()[1]);
    if o.f("genericArch") {
        mach_name = "_generic".into();
        mach_descript = "generic".into();
        mach_family = "generic".into();
    } else if os == "Linux" && (machine == "x86_64" || i86) && !o.f("noCpuModel") {
        let (mut cpu_family, mut model, mut count, mut avx2) = (String::new(), String::new(), 0, false);
        let after_colon = |l: &str| l.rfind(':').map(|i| l[i + 1..].trim_start_matches(is_ws).to_string()).unwrap_or_default();
        let hex = |s: String| format!("{:02x}", s.trim().parse::<u64>().unwrap_or(0));
        for line in std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default().lines() {
            let l = line.trim_start_matches(' ');
            if l.starts_with("cpu family") {
                cpu_family = hex(after_colon(line));
            } else if l.starts_with("model name") {
                mach_descript = after_colon(line);
            } else if l.starts_with("model") {
                model = hex(after_colon(line));
            } else if l.starts_with("flags") {
                avx2 = line.contains("avx2");
            } else {
                continue;
            }
            count += 1;
            if count > 3 {
                break;
            }
        }
        if avx2 && !o.f("noGrouping") {
            model = "avx2".into();
        }
        mach_name = format!("{mach_name}_{cpu_family}_{model}");
    }
    Uname {
        os_name: format!("{os}-{release}"),
        mach_descript,
        mach_name,
        mach_family_name: mach_family,
        host_name: capture("hostname", &["-f"]).chars().filter(|c| !is_ws(*c)).collect(),
    }
}

// ------------------------------------------------------------------ TargValue

#[derive(Clone)]
enum TargValue {
    Value(Option<String>), // None is Lua false
    Module { sn: String, version: Option<String> },
}

impl TargValue {
    fn val(v: impl Into<String>) -> TargValue {
        TargValue::Value(Some(v.into()))
    }
    fn display(&self, de_slash: bool) -> String {
        match self {
            TargValue::Value(v) => v.clone().unwrap_or_default(),
            // Lua errors on a module without version; settarg prints the bare name instead.
            TargValue::Module { sn, version: None } => sn.clone(),
            TargValue::Module { sn, version: Some(v) } => {
                let s = format!("{sn}/{v}");
                if de_slash { s.replace('/', "-") } else { s }
            }
        }
    }
}

// ------------------------------------------------------------------ config files

#[derive(Default)]
struct Config {
    conf_fn_a: Vec<String>,
    build_scenario_tbl: Tbl,
    host_tbl: Tbl,
    title_tbl: Tbl,
    module_tbl: Tbl,
    target_list: Vec<String>,
    settarg_dir_tmpl: Tbl,
    targ_path_loc: Option<String>,
    string_kind_tbl: BTreeMap<String, BTreeSet<String>>,
    family_tbl: BTreeSet<String>,
}

fn path_join(a: &str, b: &str) -> String {
    let mut s = [a, b].iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join("/");
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    while s.contains("/./") {
        s = s.replace("/./", "/");
    }
    if s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

/// utils.lua findFileInTree: nearest dir at or above cwd (but not "/") holding `name`.
fn find_file_in_tree(name: &str) -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors()
        .take_while(|d| d.parent().is_some())
        .find(|d| std::fs::File::open(d.join(name)).is_ok())
        .map(|d| path_join(&d.to_string_lossy(), name))
}

fn read_dot_files() -> Result<Config, i32> {
    let exec_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned())).unwrap_or_else(|| ".".into());
    let rc = var("LMOD_SETTARG_RC").ok().filter(|f| std::path::Path::new(f).is_file());
    let default_rc = path_join(&exec_dir, "settarg_rc.lua");
    let settarg_rc = rc.unwrap_or_else(|| default_rc.clone());
    let home = var("HOME").unwrap_or_default();
    let mut fns = vec![settarg_rc, path_join(&home, ".settarg.lua"), path_join(&home, ".config/settarg/settarg.lua")];
    if let Some(p) = find_file_in_tree(".settarg.lua") {
        if p != fns[1] {
            fns.push(p);
        }
    }

    let lua = new_lua();
    let g = lua.globals();
    let mut cfg = Config::default();
    let seed = "BuildScenarioTbl={} TitleTbl={} ModuleTbl={} TargetList={} NoFamilyList={} HostnameTbl={} TargPathLoc='first'";
    lua.load(seed).exec().map_err(|_| 1)?;
    let global = |name: &str| -> Tbl {
        g.get::<_, omnilua::Value>(name).ok().and_then(|v| from_lua(&v, 0)).and_then(|v| v.tbl().cloned()).unwrap_or_default()
    };
    let mut module_mstr = Tbl::new();

    for f in &fns {
        let whole = match std::fs::read(f) {
            Ok(b) => b,
            Err(_) if *f == default_rc => DEFAULT_RC.as_bytes().to_vec(),
            Err(_) => continue,
        };
        cfg.conf_fn_a.push(f.clone());
        if let Err(e) = lua.load(&whole).set_name(format!("@{f}")).exec() {
            eprint!("Error: Unable to load: {f}\n  {e}\n");
            return Err(1);
        }
        cfg.targ_path_loc = g.get::<_, omnilua::Value>("TargPathLoc").ok().and_then(|v| from_lua(&v, 0)).and_then(|v| v.str());
        cfg.settarg_dir_tmpl.extend(global("SettargDirTemplate"));
        cfg.build_scenario_tbl.extend(global("BuildScenarioTbl"));
        cfg.host_tbl.extend(global("HostnameTbl"));
        cfg.title_tbl.extend(global("TitleTbl"));
        for (k, v) in global("ModuleTbl") {
            let kind = match &k { K::S(s) => s.clone(), K::N(n) => n.to_string() };
            for s in v.tbl().map(ipairs).unwrap_or_default().into_iter().filter_map(V::str) {
                cfg.string_kind_tbl.entry(s).or_default().insert(kind.clone());
            }
            module_mstr.insert(k, v);
        }
        for k in module_mstr.keys() {
            if let K::S(s) = k {
                cfg.family_tbl.insert(s.clone());
            }
        }
        for v in ipairs(&global("NoFamilyList")).into_iter().filter_map(V::str) {
            cfg.family_tbl.remove(&v);
        }
    }
    cfg.module_tbl = module_mstr;
    cfg.target_list = ipairs(&global("TargetList")).into_iter().filter_map(V::str).collect();
    if let Ok(v) = var("LMOD_SETTARG_TARG_PATH_LOCATION") {
        cfg.targ_path_loc = Some(v);
    }
    Ok(cfg)
}

// ------------------------------------------------------------------ BuildTarget

type EnvT = BTreeMap<String, Option<String>>; // None is Lua false

struct Ctx {
    o: Opts,
    u: Uname,
    stt: Stt,
    cfg: Config,
}

impl Ctx {
    fn default_host(&self) -> String {
        let host_a: Vec<&str> = self.u.host_name.split('.').collect();
        if host_a.len() == 1 {
            return host_a[0].to_string();
        }
        let a: Vec<&str> = ipairs(&self.cfg.host_tbl)
            .into_iter()
            .filter_map(|v| v.str()?.parse::<f64>().ok())
            .filter(|&e| e >= 1.0 && e <= host_a.len() as f64)
            .map(|e| host_a[e as usize - 1])
            .collect();
        if a.is_empty() { host_a[0].to_string() } else { a.join(".") }
    }

    fn default_build_scenario(&mut self) -> Option<String> {
        let state = self.stt.build_scenario_state.clone();
        if state.as_deref() != Some("unknown") {
            return state;
        }
        let bst = &self.cfg.build_scenario_tbl;
        let get = |k: &str| bst.get(&K::S(k.into())).and_then(V::str);
        let mut hostname = self.u.host_name.as_str();
        let mut v = loop {
            if let Some(v) = get(hostname) {
                break Some(v);
            }
            match hostname.find('.') {
                Some(i) => hostname = &hostname[i + 1..],
                None => break None,
            }
        };
        v = v.or_else(|| get(&self.u.mach_name)).or_else(|| get(&self.u.mach_family_name)).or_else(|| get("default"));
        let v = v.unwrap_or_else(|| "empty".into());
        self.stt.build_scenario_state = Some(v.clone());
        Some(v)
    }

    fn build_tbl(&mut self, target_tbl: &mut BTreeMap<String, i64>) -> BTreeMap<String, TargValue> {
        let mut tbl = BTreeMap::new();
        for k in target_tbl.keys().cloned().collect::<Vec<_>>() {
            let up = k.to_uppercase();
            let key = format!("TARG_{up}");
            let v = var(&key).ok().or_else(|| match up.as_str() {
                "MACH" => Some(self.u.mach_name.clone()),
                "OS" => Some(self.u.os_name.clone()),
                "HOST" => Some(self.default_host()),
                "BUILD_SCENARIO" => self.default_build_scenario(),
                _ => None,
            });
            if let Some(v) = v {
                tbl.insert(key, TargValue::val(v));
            }
        }
        tbl.insert("TARG_MACH".into(), TargValue::val(self.u.mach_name.clone()));
        tbl.insert("TARG_MACH_DESCRIPT".into(), TargValue::val(self.u.mach_descript.clone()));
        let os_name = self.u.os_name.clone();
        tbl.insert("TARG_OS_FAMILY".into(), TargValue::val(os_name.split('-').next().unwrap()));
        tbl.insert("TARG_OS".into(), TargValue::val(os_name));
        tbl.insert("TARG_HOST".into(), TargValue::val(self.default_host()));
        for k in ["mach", "mach_descript", "os", "os_family", "host"] {
            target_tbl.insert(k.into(), -1);
        }
        // stt:clearEnv(): a false entry in tbl acts like a missing one, so remove it.
        for key in &self.stt.targ_a {
            let s = key.get(5..).unwrap_or("").to_lowercase().replace("_family", "");
            if !target_tbl.contains_key(&s) {
                tbl.remove(key);
            }
        }
        for v in ["build_scenario", "mach", "extra"] {
            if let Some(x) = target_tbl.get_mut(v) {
                *x = -1;
            }
        }
        tbl
    }

    fn exec(&mut self) -> EnvT {
        let mut env_vars = EnvT::new();
        self.cfg.target_list.push("extra".into());
        let target_list = self.cfg.target_list.clone();
        let mut target_tbl: BTreeMap<String, i64> = BTreeMap::new();
        for (i, v) in target_list.iter().enumerate() {
            target_tbl.insert(v.clone(), i as i64 + 1);
        }
        let mut tbl = self.build_tbl(&mut target_tbl);

        // l_string2Tbl
        let pargs = self.o.pargs.join(" ");
        for v in split_ws(&pargs) {
            match self.cfg.string_kind_tbl.get(v) {
                None => {
                    if !v.is_empty() {
                        self.stt.extra_t.insert(v.to_string());
                    }
                }
                Some(kinds) => {
                    for kind in kinds {
                        let k = format!("TARG_{}", kind.to_uppercase());
                        if k == "TARG_BUILD_SCENARIO" {
                            self.stt.build_scenario_state = Some(v.to_string());
                        }
                        tbl.insert(k, TargValue::val(v));
                    }
                }
            }
        }

        // processModuleTable
        if let Some(mt_string) = get_chunked("_ModuleTable") {
            let mt = load_global(&mt_string, "_ModuleTable_").unwrap_or_else(|e| {
                eprintln!("settarg: unable to load _ModuleTable_: {e}");
                V::T(Tbl::new())
            });
            let mt_t = mt.tbl().and_then(|t| t.get(&K::S("mT".into()))).and_then(V::tbl).cloned().unwrap_or_default();
            // shortcut: sorted order instead of Lua pairs() hash order; only matters when two loaded modules share a kind.
            for (sn, v) in &mt_t {
                let K::S(sn) = sn else { continue };
                let field = |f: &str| v.tbl().and_then(|t| t.get(&K::S(f.into()))).and_then(V::str);
                for key in self.cfg.string_kind_tbl.get(sn).into_iter().flatten() {
                    if field("status").as_deref() == Some("active") && target_tbl.contains_key(key) {
                        target_tbl.insert(key.clone(), -1);
                        let full = field("fullName").unwrap_or_default();
                        let rest = full.strip_prefix(sn.as_str()).map(|r| r.strip_prefix('/').unwrap_or(r)).unwrap_or(&full);
                        let version = (!rest.is_empty()).then(|| rest.to_string());
                        tbl.insert(format!("TARG_{}", key.to_uppercase()), TargValue::Module { sn: sn.clone(), version });
                    }
                }
            }
            for (k, v) in &target_tbl {
                if *v != -1 {
                    tbl.remove(&format!("TARG_{}", k.to_uppercase()));
                }
            }
        }

        tbl.insert("TARG_BUILD_SCENARIO".into(), TargValue::Value(self.stt.get_build_scenario()));
        if self.o.f("purgeFlag") {
            self.stt.extra_t.clear();
        } else {
            for r in self.o.vals.get("remOptions").into_iter().flatten() {
                self.stt.extra_t.remove(r);
            }
        }
        tbl.insert("TARG_EXTRA".into(), TargValue::val(self.stt.get_extra()));

        let mut entry_a: Vec<TargValue> = Vec::new();
        let mut a: Vec<String> = Vec::new();
        for v in &target_list {
            let k = format!("TARG_{}", v.to_uppercase());
            let kk = format!("{k}_FAMILY");
            match tbl.get(&k) {
                None => {
                    env_vars.insert(kk, None);
                }
                Some(entry) => {
                    entry_a.push(entry.clone());
                    a.push(entry.display(true));
                    if self.cfg.family_tbl.contains(v) {
                        match entry {
                            TargValue::Module { sn, .. } => env_vars.insert(kk, Some(sn.clone())),
                            TargValue::Value(_) => env_vars.remove(&kk),
                        };
                    }
                }
            }
        }
        for (k, v) in &tbl {
            env_vars.insert(k.clone(), Some(v.display(false)));
        }

        // target = concat(a,"_"):gsub("_+","_"):gsub("_$","")
        let mut target = String::new();
        for c in a.join("_").chars() {
            if !(c == '_' && target.ends_with('_')) {
                target.push(c);
            }
        }
        if target.ends_with('_') {
            target.pop();
        }
        env_vars.insert("TARG_SUMMARY".into(), Some(target.clone()));

        let mut targ: String = ipairs(&self.cfg.settarg_dir_tmpl)
            .into_iter()
            .filter_map(V::str)
            .map(|n| match n.strip_prefix('$') {
                None => n,
                Some("TARG_SUMMARY") => target.clone(),
                Some(name) => var(name).unwrap_or_default(),
            })
            .collect();
        if targ.starts_with('/') {
            targ.insert(0, '.');
        }
        env_vars.insert("TARG".into(), Some(targ));

        // Remove TARG_MACH when it is the same as the host.
        let mach = tbl["TARG_MACH"].display(false);
        if mach == self.u.mach_name {
            if let Some(i) = entry_a.iter().position(|e| e.display(false) == mach) {
                entry_a.remove(i);
            }
        }
        let aa: Vec<String> = entry_a
            .iter()
            .filter_map(|e| {
                let (name, version) = match e {
                    TargValue::Value(v) => (v.clone()?, None),
                    TargValue::Module { sn, version } => (sn.clone(), version.clone()),
                };
                let tname = self.cfg.title_tbl.get(&K::S(name.clone())).and_then(V::str).unwrap_or(name);
                Some(match version.filter(|v| !v.is_empty()) {
                    Some(v) => format!("{tname}/{v}"),
                    None => tname,
                })
            })
            .collect();
        let s = aa.join(" ").trim_matches(is_ws).to_string();
        let paren = if s.is_empty() { String::new() } else { format!("({s})") };
        env_vars.insert("TARG_TITLE_BAR".into(), Some(s));
        env_vars.insert("TARG_TITLE_BAR_PAREN".into(), Some(paren));

        if self.o.f("destroyFlag") {
            for v in env_vars.values_mut() {
                *v = Some(String::new());
            }
            env_vars.insert("TARG_TITLE_BAR_PAREN".into(), Some(" ".into()));
        }
        if env_vars["TARG_TITLE_BAR_PAREN"].as_deref() == Some("") {
            env_vars.insert("TARG_TITLE_BAR_PAREN".into(), Some(" ".into()));
        }
        for v in &self.stt.targ_a {
            env_vars.entry(v.clone()).or_insert(None);
        }

        // stt:registerVars(envVarsTbl)
        self.stt.targ_a = env_vars.iter().filter(|(_, v)| v.is_some()).map(|(k, _)| k.clone()).collect();
        let old_stt = get_chunked("_SettargTable").unwrap_or_default();
        let new_stt = self.stt.serialize(false);
        if old_stt != new_stt {
            env_vars.insert("_SettargTable_".into(), Some(new_stt));
        }
        env_vars
    }

    fn report(&self) {
        let w = |name: &str, v: V| eprint!("{}\n", serialize_tbl(name, &v, true));
        w("SettargConfigFnA", arr(self.cfg.conf_fn_a.clone()));
        w("BuildScenarioTbl", V::T(self.cfg.build_scenario_tbl.clone()));
        w("HostnameTbl", V::T(self.cfg.host_tbl.clone()));
        w("ModuleTbl", V::T(self.cfg.module_tbl.clone()));
        w("TargetList", arr(self.cfg.target_list.clone()));
        w("SettargDirTemplate", V::T(self.cfg.settarg_dir_tmpl.clone()));
        w("TitleTbl", V::T(self.cfg.title_tbl.clone()));
        eprintln!("TargPathLoc = \"{}\"", self.cfg.targ_path_loc.clone().unwrap_or_default());
    }
}

/// ModifyPath.lua: put $TARG into PATH (replacing the old $TARG).
fn modify_path(env_vars: &mut EnvT, targ_path_loc: Option<&str>) {
    let old_targ = var("TARG").unwrap_or_default();
    let targ = env_vars["TARG"].clone().unwrap_or_default();
    let loc = targ_path_loc.unwrap_or("empty");
    let mut path = var("PATH").unwrap_or_default();
    let w_path = format!(":{path}:");
    let w_old = format!(":{old_targ}:");
    let w_targ = if targ.is_empty() || loc == "empty" { ":".to_string() } else { format!(":{targ}:") };
    if w_old == "::" || !w_path.contains(&w_old) {
        path = if loc == "last" { format!("{path}{w_targ}") } else { format!("{w_targ}{path}") };
    } else {
        path = w_path.replace(&w_old, &w_targ);
    }
    if path.starts_with(':') {
        path.remove(0);
    }
    if path.ends_with(':') {
        path.pop();
    }
    env_vars.insert("PATH".into(), Some(path));
}

// ------------------------------------------------------------------ shells

#[derive(PartialEq)]
enum Shell {
    Bash,
    Csh,
    Bare,
}

/// string.multiEscaped from tools/string_utils.lua
fn multi_escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "? \\\t{}|<>!;#^$&*\"'`()~[]".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

impl Shell {
    fn expand_var(&self, out: &mut String, k: &str, v: Option<&str>) {
        match (self, v) {
            (Shell::Csh, None | Some("")) => out.push_str(&format!("unsetenv {k};\n")),
            (Shell::Csh, Some(v)) => out.push_str(&format!("setenv {k} '{v}';\n")),
            (_, None | Some("")) => out.push_str(&format!("unset {k};\n")),
            (_, Some(v)) => out.push_str(&format!("{k}={};\nexport {k};\n", multi_escaped(v))),
        }
    }

    fn expand(&self, env_vars: &EnvT) -> String {
        let mut out = String::new();
        if *self == Shell::Bare {
            // shortcut: Lua Bare.lua crashes on false (unset) values; here they are skipped.
            let rows: Vec<Vec<String>> = env_vars.iter().filter_map(|(k, v)| Some(vec![k.clone(), format!("\"{}\"", v.as_ref()?)])).collect();
            if !rows.is_empty() {
                out = format!("{}\n", beautiful_tbl(&rows, 0));
            }
            return out;
        }
        for (k, v) in env_vars {
            if k != "_SettargTable_" {
                self.expand_var(&mut out, k, v.as_deref());
                continue;
            }
            let vv = encode64(v.as_deref().unwrap_or("").as_bytes());
            let blocks: Vec<&str> = vv.as_bytes().chunks(512).map(|c| std::str::from_utf8(c).unwrap()).collect();
            for (i, b) in blocks.iter().enumerate() {
                self.expand_var(&mut out, &format!("_SettargTable{:03}_", i + 1), Some(b));
            }
            self.expand_var(&mut out, "_SettargTable_Sz_", Some(&blocks.len().to_string()));
            let nblks = (vv.len().max(1) - 1) / 512 + 1;
            for i in nblks + 1.. {
                let name = format!("_SettargTable{i:03}_");
                if var(&name).is_err() {
                    break;
                }
                let line = if *self == Shell::Csh { "unsetenv" } else { "unset" };
                out.push_str(&format!("{line} {name};\n"));
            }
        }
        out
    }
}

// ------------------------------------------------------------------ main

/// Run settarg. `args` is the full argv (args[0] is the program name).
/// Writes shell code to stdout and messages to stderr; returns the exit status.
pub fn main_with_args(args: Vec<String>) -> i32 {
    match run(args.get(1..).unwrap_or(&[])) {
        Ok(()) => 0,
        Err(rc) => rc,
    }
}

fn run(args: &[String]) -> Exit {
    let o = parse_args(args)?;
    for (i, s) in o.pargs.iter().enumerate() {
        if s.contains(is_ws) {
            eprint!("Error: Argument #{} has spaces in it: \"{s}\"\n", i + 1);
            return Err(1);
        }
    }
    if o.f("cmdHelp") {
        eprint!("Lmod settarg {VERSION_NAME}\n{}\n", build_help_msg());
        return Ok(());
    }
    if o.f("version") {
        eprint!("Lmod settarg {VERSION_NAME}\n");
        return Ok(());
    }
    let shell_name = o.vals.get("shell").and_then(|v| v.last()).map(String::as_str).unwrap_or("bash");
    let shell = match shell_name.rsplit('/').next().unwrap_or("") {
        "sh" | "bash" | "zsh" => Shell::Bash,
        "csh" | "tcsh" => Shell::Csh,
        _ => Shell::Bare,
    };

    let u = get_uname(&o);
    let stt = Stt::load()?;
    let cfg = read_dot_files()?;
    let mut ctx = Ctx { o, u, stt, cfg };
    let mut env_vars = ctx.exec();

    if ctx.o.f("report") {
        ctx.report();
        return Ok(());
    }
    if ctx.o.f("stt") {
        eprint!("{}\n", ctx.stt.serialize(true));
    }
    modify_path(&mut env_vars, ctx.cfg.targ_path_loc.as_deref());
    print!("{}", shell.expand(&env_vars));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for s in ["", "a", "ab", "abc", "_SettargTable_={x=\"?>\"}"] {
            assert_eq!(decode64(&encode64(s.as_bytes())), s);
        }
        assert_eq!(encode64(b"\xfb\xff"), "-_8=");
    }

    #[test]
    fn options() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let o = parse_args(&a(&["-s", "bash", "--generic-arch", "-r", "x", "-rp", "dbg", "-p"])).unwrap();
        assert!(o.f("genericArch") && o.f("remOptions") == false);
        assert_eq!(o.vals["remOptions"], vec!["x", "-p"]);
        assert_eq!(o.pargs, vec!["dbg", "-p"]);
    }
}
