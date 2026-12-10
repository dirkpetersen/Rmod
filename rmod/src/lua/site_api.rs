//! The rest of the Lua-visible Lmod API for site Lua (SitePackage.lua, hook
//! files, lmodrc): the globals and `require` names that Lmod has loaded by
//! the time SitePackage.lua runs (utils.lua, myGlobals.lua, tools/*.lua),
//! more luaposix / LuaFileSystem, and `package.preload` entries for every
//! Lmod module name, so `require("X")` never falls through to an Lmod Lua
//! source file. Classes rmod does not expose to Lua (Hub, Cache, ...) load
//! as tables that raise a clear error when a site uses them.
//! The list is in RMOD_DESIGN.md ("Site Lua API").

use crate::lua::bridge::{arg_str, lua_error, to_string_opt};
use crate::lval::LVal;
use omnilua::{Function, Lua, Result, Table, Value, Variadic};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};

type Args = Variadic<Value>;

fn none() -> Result<Args> {
    Ok(Args::new())
}

fn one(v: Value) -> Result<Args> {
    Ok(Variadic::from_iter([v]))
}

fn s(lua: &Lua, v: &str) -> Result<Value> {
    Ok(Value::String(lua.create_string(crate::tools::bytes::encode(v))?))
}

fn opt_s(lua: &Lua, v: Option<String>) -> Result<Args> {
    match v {
        Some(v) => one(s(lua, &v)?),
        None => none(),
    }
}

fn func<F>(lua: &Lua, f: F) -> Result<Function>
where
    F: Fn(&Lua, Args) -> Result<Args> + 'static,
{
    lua.create_function(f)
}

fn truthy(v: Option<&Value>) -> bool {
    !matches!(v, None | Some(Value::Nil) | Some(Value::Boolean(false)))
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        Value::String(_) => to_string_opt(v).and_then(|s| s.trim().parse().ok()),
        _ => None,
    }
}

/// The strings of a Lua array.
fn str_array(t: &Table) -> Vec<String> {
    (1..=t.len().unwrap_or(0)).map(|i| t.get::<_, Value>(i).ok().and_then(|v| to_string_opt(&v)).unwrap_or_default()).collect()
}

extern "C" {
    fn getuid() -> u32;
    fn geteuid() -> u32;
    fn getgid() -> u32;
    fn getegid() -> u32;
    fn getppid() -> i32;
    fn getpgrp() -> i32;
    fn openlog(ident: *const std::ffi::c_char, option: i32, facility: i32);
    fn syslog(priority: i32, format: *const std::ffi::c_char, ...);
    fn closelog();
    fn getlogin() -> *const std::ffi::c_char;
    fn getpwuid(uid: u32) -> *const Passwd;
    fn glob(pattern: *const std::ffi::c_char, flags: i32, errfunc: *const std::ffi::c_void, pglob: *mut GlobT) -> i32;
    fn globfree(pglob: *mut GlobT);
}

/// struct passwd (glibc and musl share this layout).
#[repr(C)]
struct Passwd {
    pw_name: *const std::ffi::c_char,
    pw_passwd: *const std::ffi::c_char,
    pw_uid: u32,
    pw_gid: u32,
    pw_gecos: *const std::ffi::c_char,
    pw_dir: *const std::ffi::c_char,
    pw_shell: *const std::ffi::c_char,
}

/// glob_t: gl_pathc and gl_pathv come first in glibc and musl; the rest is
/// padding big enough for either.
#[repr(C)]
struct GlobT {
    gl_pathc: usize,
    gl_pathv: *const *const std::ffi::c_char,
    _rest: [usize; 14],
}

fn c_str(p: *const std::ffi::c_char) -> Option<String> {
    // SAFETY: p is null or a NUL-terminated string owned by libc.
    (!p.is_null()).then(|| crate::tools::bytes::decode(unsafe { std::ffi::CStr::from_ptr(p) }.to_bytes()))
}

/// luaposix failure: nil, "<path>: <strerror>", errno.
fn fail(lua: &Lua, path: &str, e: std::io::Error) -> Result<Args> {
    let msg = e.to_string();
    let msg = msg.split(" (os error").next().unwrap_or(&msg);
    Ok(Variadic::from_iter([Value::Nil, s(lua, &format!("{path}: {msg}"))?, Value::Integer(e.raw_os_error().unwrap_or(0) as i64)]))
}

/// POSIX basename(3) / dirname(3) (libgen).
fn base_dir(p: &str) -> (String, String) {
    let t = p.trim_end_matches('/');
    if t.is_empty() {
        let r = if p.is_empty() { "." } else { "/" };
        return (r.into(), r.into());
    }
    match t.rfind('/') {
        None => (t.into(), ".".into()),
        Some(i) => {
            let d = t[..i].trim_end_matches('/');
            // glibc keeps a leading "//" (POSIX leaves it implementation-defined).
            let root = if t.starts_with("//") && !t.starts_with("///") { "//" } else { "/" };
            (t[i + 1..].into(), if d.is_empty() { root.into() } else { d.into() })
        }
    }
}

/// Lmod module names (src/*.lua, tools/*.lua, shells/*.lua) a site may
/// require. A class with no real shim loads as an "unported" table, the
/// others as `true` (their globals are already set), never Lmod's Lua source.
const CLASS_MODULES: &[&str] = &[
    "Banner", "BeautifulTbl", "CTimer", "Cache", "ColumnTable", "Configuration", "DirTree", "Exec", "HookArray", "Hub",
    "LocationT", "MC_Access", "MC_CheckSyntax", "MC_ComputeHash", "MC_Load", "MC_MgrLoad", "MC_Quiet", "MC_Refresh",
    "MC_Show", "MC_Spider", "MC_Unload", "MF_Base", "MF_Lua", "MF_TCL", "MN_Between", "MN_Exact", "MN_Latest", "MN_Match",
    "MRC", "MT", "MainControl", "MarkdownDetector", "MarkdownProcessor", "ModuleA", "Optiks", "Optiks_Option", "Options",
    "PkgTACC", "ReadLmodRC", "Spider", "Stack", "Timer", "Var", "Version", "base64", "convertSh2MF", "json", "replaceStr",
    "BaseShell", "Bash", "Bare", "CMake", "Csh", "Fish", "Json", "Ksh", "Lisp", "Nushell", "Perl", "Python", "R", "Rc", "Sh",
    "Zsh",
];
const GLOBAL_MODULES: &[&str] = &[
    "TermWidth", "collectionFileA", "colorize", "deepcopy", "haveTermSupport", "inherits", "loadModuleFile", "modfuncs",
    "mrc_funcs", "mrc_load", "mrc_sandbox", "myConfig", "parseVersion", "printEnvT", "cmdfuncs",
];

/// Lua part: small reimplementations of tools/*.lua helpers and the class
/// wrappers. `R` holds the Rust functions.
const PRELUDE: &str = r#"
local R = ...
local sort = table.sort

-- tools/deepcopy.lua
function deepcopy(t)
   if (type(t) ~= 'table') then return t end
   local r = {}
   for k, v in pairs(t) do
      if (type(v) == 'table' and k ~= '__index') then v = deepcopy(v) end
      r[k] = v
   end
   return setmetatable(r, getmetatable(t))
end

-- tools/inherits.lua
function inheritsFrom(baseClass)
   local new_class = {}
   local class_mt  = { __index = new_class }
   function new_class:create() return setmetatable({}, class_mt) end
   if baseClass then setmetatable(new_class, { __index = baseClass }) end
   return new_class
end

-- tools/pairsByKeys.lua: booleans, then numbers, then strings, each sorted.
function pairsByKeys(t, f)
   local numA, strA, a = {}, {}, {}
   for k in pairs(t) do
      local kind = type(k)
      if (kind == "boolean") then a[#a+1] = k
      elseif (kind == "number") then numA[#numA+1] = k
      else strA[#strA+1] = k end
   end
   sort(numA, f); sort(strA, f)
   for i = 1, #numA do a[#a+1] = numA[i] end
   for i = 1, #strA do a[#a+1] = strA[i] end
   local i = 0
   return function()
      i = i + 1
      if a[i] == nil then return nil end
      return a[i], t[a[i]]
   end
end

-- src/HookArray.lua (global ExitHookA); works called with . or :
ExitHookA = {
   register = function(a, b) R.exit_register(b or a) end,
   apply    = function() R.exit_apply() end,
}

-- A class rmod keeps in Rust only: require works, any use is a clear error.
local function unported(name)
   return setmetatable({}, { __index = function(_, k)
      error("rmod: " .. name .. "." .. tostring(k) .. " is not available to site Lua", 2)
   end })
end

local function class(name, newF)
   local M = {}
   M.__index = M
   function M.new(self, t)
      local o = newF(t)
      return setmetatable(o, self)
   end
   return M
end

-- tools/BeautifulTbl.lua, tools/ColumnTable.lua
local BeautifulTbl = class("BeautifulTbl", function(t) return { t = t } end)
function BeautifulTbl.build_tbl(self) return R.beautiful_tbl(self.t) end
local ColumnTable = class("ColumnTable", function(t) return { t = t } end)
function ColumnTable.build_tbl(self) return R.column_table(self.t) end

-- tools/Banner.lua
local s_banner = { width = function() return R.term_width() end,
                   border = function(self, n) return R.border(n or 0) end,
                   bannerStr = function(self, str) return R.banner_str(str) end }
local Banner = { singleton = function() return s_banner end }

-- tools/json.lua (encode only)
local json = { encode = function(v) return R.json_encode(v) end,
         decode = function() error("rmod: json.decode is not available to site Lua", 2) end }

-- MT (the module table of the frame stack)
local MT = { singleton = function() return R.mt() end }

-- MainControl objects: the context queries (mcp:name(), mcp:mode(), ...).
local function mc(which)
   return setmetatable({}, { __index = function(_, k)
      return function(self, ...) return R.mc(which, k, ...) end
   end })
end
mcp = mc("mcp")
MCP = mc("MCP")

-- BaseShell object
Shell = setmetatable({}, { __index = function(_, k)
   return function(self, ...) return R.shell(k, ...) end
end })

local preload = package.preload
local realT = {
   MT = MT, json = json, BeautifulTbl = BeautifulTbl, ColumnTable = ColumnTable,
   Banner = Banner, HookArray = ExitHookA,
}
for _, n in ipairs(R.classes) do
   if (not preload[n]) then
      local v = realT[n] or unported(n)
      preload[n] = function() return v end
   end
end
for _, n in ipairs(R.globals) do
   preload[n] = preload[n] or function() return true end
end
preload.PkgBase = preload.PkgBase or function() require("StandardPackage"); return PkgBase end
Hub = require("Hub")
"#;

/// Install the site API into the VM. Runs after shims::install.
pub fn install(lua: &Lua) -> Result<()> {
    let g = lua.globals();
    g.set("epoch", func(lua, |_, _| one(Value::Number(crate::utils::epoch())))?)?;
    g.set("parseVersion", func(lua, |lua, a| one(s(lua, &crate::parse_version::parse_version(&arg_str(&a, 0).unwrap_or_default()))?))?)?;
    g.set("TermWidth", func(lua, |_, _| one(Value::Integer(crate::tools::term_width::term_width() as i64)))?)?;
    g.set("haveTermSupport", func(lua, |_, _| one(Value::Boolean(crate::tools::term_width::have_term_support())))?)?;
    g.set("connected2Term", func(lua, |_, _| one(Value::Boolean(crate::tools::term_width::connected2_term())))?)?;
    let master: Value = g.get("masterTbl")?;
    g.set("optionTbl", master)?;
    // utils.lua: the env value or nil.
    g.set("quiet", func(lua, |lua, _| opt_s(lua, std::env::var("LMOD_QUIET").or_else(|_| std::env::var("LMOD_EXPERT")).ok()))?)?;
    g.set("expert", func(lua, |lua, _| opt_s(lua, std::env::var("LMOD_EXPERT").ok()))?)?;
    g.set("cmdDir", func(lua, |lua, _| one(s(lua, &crate::my_globals::cmd_dir())?))?)?;
    g.set("usrCacheDir", crate::my_globals::usr_cache_dir())?;
    g.set("getMT", func(lua, |lua, _| match crate::utils::get_mt() {
        Some(v) => one(s(lua, &v)?),
        None => one(Value::Boolean(false)),
    })?)?;
    g.set("LmodErrorExit", func(lua, |_, a| crate::modfuncs::lmod_error_exit(arg_str(&a, 0).as_deref()))?)?;
    g.set("length", func(lua, |_, a| one(Value::Integer(crate::tools::column_table::length(&arg_str(&a, 0).unwrap_or_default()) as i64)))?)?;
    g.set("build_fullName", func(lua, |lua, a| one(s(lua, &crate::utils::build_full_name(&arg_str(&a, 0).unwrap_or_default(), arg_str(&a, 1).as_deref()))?))?)?;
    g.set("path2pathA", func(lua, |lua, a| {
        let delim = arg_str(&a, 1).unwrap_or_else(|| ":".into());
        let v = crate::utils::path2path_a(arg_str(&a, 0).as_deref(), &delim, truthy(a.get(2)));
        let t = lua.create_table()?;
        for (i, p) in v.into_iter().enumerate() {
            t.raw_set(i as i64 + 1, p)?;
        }
        one(Value::Table(t))
    })?)?;
    g.set("loadModuleFile",func(lua, |_, a| {
        let Some(Value::Table(t)) = a.first() else { return Err(lua_error("loadModuleFile: table expected")) };
        let args = crate::load_module_file::LoadArgs {
            file: t.get::<_, Option<String>>("file")?.unwrap_or_default(),
            shell: t.get::<_, Option<String>>("shell")?.unwrap_or_else(|| "bash".into()),
            m_list: t.get("mList")?,
            help: truthy(Some(&t.get("help")?)),
            report_err: truthy(Some(&t.get("reportErr")?)),
            forbidden_t: match t.get::<_, Value>("forbiddenT")? {
                Value::Table(f) => crate::lua::bridge::table_to_ltbl(&f),
                _ => Default::default(),
            },
        };
        one(Value::Boolean(crate::load_module_file::load_module_file(&args)))
    })?)?;

    let posix = posix_extra(lua)?;
    g.set("posix", posix)?; // luaposix before 34 set this global; Lmod's contrib/ SitePackages use it.
    let lfs: Table = lua.load("return require('lfs')").eval()?;
    lfs_extra(lua, &lfs)?;
    g.set("lfs", lfs)?;

    let r = rust_helpers(lua)?;
    lua.load(PRELUDE).set_name("=rmod_site_api").into_function()?.call::<_, ()>(r)?;
    Ok(())
}

/// The `R` table of PRELUDE.
fn rust_helpers(lua: &Lua) -> Result<Table> {
    use crate::hook::{HookArray, HookFn};
    let r = lua.create_table()?;
    for (key, list) in [("classes", CLASS_MODULES), ("globals", GLOBAL_MODULES)] {
        let mods = lua.create_table()?;
        for (i, n) in list.iter().enumerate() {
            mods.raw_set(i as i64 + 1, *n)?;
        }
        r.set(key, mods)?;
    }
    r.set("exit_register", func(lua, |_, a| {
        let Some(Value::Function(f)) = a.first().cloned() else { return Err(lua_error("ExitHookA.register: function expected")) };
        HookArray::exit_hook_a().borrow_mut().register(HookFn::Lua(f));
        none()
    })?)?;
    r.set("exit_apply", func(lua, |_, _| {
        let h = HookArray::exit_hook_a();
        let fns = h.borrow().hook_a.clone();
        for f in fns {
            f.call(&[]);
        }
        none()
    })?)?;
    r.set("term_width", func(lua, |_, _| one(Value::Integer(crate::tools::banner::Banner::singleton().borrow().width() as i64)))?)?;
    r.set("border", func(lua, |lua, a| {
        let n = a.first().and_then(num).unwrap_or(0.0) as usize;
        one(s(lua, &crate::tools::banner::Banner::singleton().borrow_mut().border(n))?)
    })?)?;
    r.set("banner_str", func(lua, |lua, a| one(s(lua, &crate::tools::banner::Banner::singleton().borrow().banner_str(&arg_str(&a, 0).unwrap_or_default()))?))?)?;
    r.set("json_encode", func(lua, |lua, a| {
        let v = a.first().and_then(crate::lua::bridge::to_lval).unwrap_or(LVal::Bool(false));
        one(s(lua, &crate::tools::json::encode(&v))?)
    })?)?;
    r.set("beautiful_tbl", func(lua, |lua, a| {
        use crate::tools::column_table::{length, lua_len, LenFn};
        let Some(Value::Table(t)) = a.first() else { return none() };
        let (tbl, o) = table_and_opts(t)?;
        let rows: Vec<Vec<String>> = (1..=tbl.len()?).filter_map(|i| tbl.get::<_, Option<Table>>(i).ok().flatten()).map(|r| str_array(&r)).collect();
        let justify = match o.get::<_, Option<String>>("justify")? {
            Some(j) => j,
            None => o.get::<_, Option<Table>>("justifyT")?.map(|j| str_array(&j).concat()).unwrap_or_default(),
        };
        let column = o.get::<_, Value>("column").ok().as_ref().and_then(num).unwrap_or(0.0) as i64;
        let len: LenFn = if truthy(Some(&o.get("len")?)) { length } else { lua_len };
        let r = crate::tools::beautiful_tbl::beautiful_tbl(&rows, &justify, column, truthy(Some(&o.get("wrapped")?)), len);
        opt_s(lua, r)
    })?)?;
    r.set("column_table", func(lua, |lua, a| {
        use crate::tools::column_table::{ColumnTable, ColumnTableArgs, CtTbl};
        let Some(Value::Table(t)) = a.first() else { return none() };
        let (tbl, o) = table_and_opts(t)?;
        let ct = if matches!(tbl.get::<_, Value>(1)?, Value::Table(_)) {
            CtTbl::D2((1..=tbl.len()?).filter_map(|i| tbl.get::<_, Option<Table>>(i).ok().flatten()).map(|r| str_array(&r)).collect())
        } else {
            CtTbl::D1(str_array(&tbl))
        };
        let gap = o.get::<_, Value>("gap").ok().as_ref().and_then(num).unwrap_or(3.0) as usize;
        let width = o.get::<_, Value>("width").ok().as_ref().and_then(num).map(|w| w as usize);
        let args = ColumnTableArgs { tbl: ct, gap, width, color_len: truthy(Some(&o.get("len")?)) };
        one(s(lua, &ColumnTable::new(args).build_tbl())?)
    })?)?;
    r.set("mt", lua.create_function(|lua, _: Args| lua.create_userdata(crate::lua::shims::LuaMT(crate::mt::MT::singleton(false))))?)?;
    r.set("mc", func(lua, |lua, a| {
        use crate::main_control as mc;
        let obj = if arg_str(&a, 0).as_deref() == Some("MCP") { mc::MCP() } else { mc::mcp() };
        let m: &dyn mc::MainControl = &*obj;
        match arg_str(&a, 1).unwrap_or_default().as_str() {
            "name" => one(s(lua, m.name())?),
            "mode" => one(s(lua, &m.mode())?),
            "tcl_mode" => one(s(lua, m.tcl_mode())?),
            "myShellName" => one(s(lua, &mc::my_shell_name(m))?),
            "myShellType" => one(s(lua, &mc::my_shell_type(m))?),
            "myFileName" => opt_s(lua, mc::my_file_name(m)),
            "myModuleFullName" => opt_s(lua, mc::my_module_full_name(m)),
            "myModuleUsrName" => opt_s(lua, mc::my_module_usr_name(m)),
            "myModuleName" => opt_s(lua, mc::my_module_name(m)),
            "myModuleVersion" => opt_s(lua, mc::my_module_version(m)),
            k => Err(lua_error(format!("rmod: mcp:{k}() is not available to site Lua; call the modulefile function {k}() instead"))),
        }
    })?)?;
    r.set("shell", func(lua, |lua, a| {
        let Some(sh) = crate::shells::base_shell::shell_opt() else { return none() };
        match arg_str(&a, 0).unwrap_or_default().as_str() {
            "name" => one(s(lua, &sh.name())?),
            "type" => one(s(lua, &sh.type_())?),
            "real_shell" => one(Value::Boolean(sh.real_shell())),
            "isActive" => one(Value::Boolean(sh.is_active())),
            k => Err(lua_error(format!("rmod: Shell:{k}() is not available to site Lua"))),
        }
    })?)?;
    Ok(r)
}

/// `ctor{tbl = rows, opt = ...}` or `ctor(rows)`: the rows and the option table.
fn table_and_opts(t: &Table) -> Result<(Table, Table)> {
    Ok(match t.get::<_, Value>("tbl")? {
        Value::Table(rows) => (rows, t.clone()),
        _ => (t.clone(), t.clone()),
    })
}

/// "rwxr-xr-x" of a mode.
fn mode_str(mode: u32) -> String {
    let mut o = String::new();
    for shift in [6, 3, 0] {
        let b = (mode >> shift) & 7;
        o.push(if b & 4 != 0 { 'r' } else { '-' });
        o.push(if b & 2 != 0 { 'w' } else { '-' });
        o.push(if b & 1 != 0 { 'x' } else { '-' });
    }
    o
}

/// luaposix 36 `posix.stat` type names.
fn type_name(ft: std::fs::FileType) -> &'static str {
    if ft.is_symlink() {
        "link"
    } else if ft.is_dir() {
        "directory"
    } else if ft.is_file() {
        "regular"
    } else if ft.is_char_device() {
        "character device"
    } else if ft.is_block_device() {
        "block device"
    } else if ft.is_fifo() {
        "fifo"
    } else {
        "socket"
    }
}

/// `posix.stat(path, field)` (legacy luaposix API).
fn posix_stat(lua: &Lua, md: &std::fs::Metadata, field: Option<String>) -> Result<Args> {
    let t = lua.create_table()?;
    t.set("type", type_name(md.file_type()))?;
    t.set("mode", mode_str(md.permissions().mode()))?;
    for (k, v) in [
        ("size", md.size() as i64),
        ("uid", md.uid() as i64),
        ("gid", md.gid() as i64),
        ("mtime", md.mtime()),
        ("atime", md.atime()),
        ("ctime", md.ctime()),
        ("nlink", md.nlink() as i64),
        ("ino", md.ino() as i64),
        ("dev", md.dev() as i64),
    ] {
        t.set(k, v)?;
    }
    match field {
        Some(f) => one(t.get(f)?),
        None => one(Value::Table(t)),
    }
}

/// `posix.sys.stat.stat(path)`: a table with the st_* fields.
fn sys_stat(lua: &Lua, md: &std::fs::Metadata) -> Result<Args> {
    let t = lua.create_table()?;
    for (k, v) in [
        ("st_mode", md.mode() as i64),
        ("st_size", md.size() as i64),
        ("st_uid", md.uid() as i64),
        ("st_gid", md.gid() as i64),
        ("st_mtime", md.mtime()),
        ("st_atime", md.atime()),
        ("st_ctime", md.ctime()),
        ("st_nlink", md.nlink() as i64),
        ("st_ino", md.ino() as i64),
        ("st_dev", md.dev() as i64),
    ] {
        t.set(k, v)?;
    }
    one(Value::Table(t))
}

fn int(i: i64) -> Result<Args> {
    one(Value::Integer(i))
}

/// Add luaposix functions to the shim's posix table and register the
/// `posix.unistd`, `posix.sys.stat`, `posix.syslog` submodules.
fn posix_extra(lua: &Lua) -> Result<Table> {
    let posix: Table = lua.load("return require('posix')").eval()?;
    let unistd = lua.create_table()?;
    let getpid = func(lua, |lua, a| {
        let t = lua.create_table()?;
        t.set("pid", std::process::id() as i64)?;
        // SAFETY: plain libc getters without arguments.
        t.set("ppid", unsafe { getppid() } as i64)?;
        t.set("pgrp", unsafe { getpgrp() } as i64)?;
        match arg_str(&a, 0) {
            Some(f) => one(t.get(f)?),
            None => one(Value::Table(t)),
        }
    })?;
    // SAFETY (all four): libc getters without arguments.
    unistd.set("getuid", func(lua, |_, _| int(unsafe { getuid() } as i64))?)?;
    unistd.set("geteuid", func(lua, |_, _| int(unsafe { geteuid() } as i64))?)?;
    unistd.set("getgid", func(lua, |_, _| int(unsafe { getgid() } as i64))?)?;
    unistd.set("getegid", func(lua, |_, _| int(unsafe { getegid() } as i64))?)?;
    unistd.set("getppid", func(lua, |_, _| int(unsafe { getppid() } as i64))?)?;
    unistd.set("getcwd", func(lua, |lua, _| opt_s(lua, std::env::current_dir().ok().map(crate::tools::bytes::decode_os)))?)?;
    unistd.set("readlink", func(lua, |lua, a| {
        opt_s(lua, arg_str(&a, 0).and_then(|p| std::fs::read_link(crate::tools::bytes::path(p)).ok()).map(crate::tools::bytes::decode_os))
    })?)?;
    let access: Value = posix.get("access")?;
    unistd.set("access", access)?;
    for k in ["getuid", "geteuid", "getgid", "getegid", "getppid", "getcwd", "readlink"] {
        let v: Value = unistd.get(k)?;
        posix.set(k, v)?;
    }
    posix.set("getpid", getpid)?;
    unistd.set("getpid", func(lua, |_, _| int(std::process::id() as i64))?)?;

    let stat = lua.create_table()?;
    // legacy posix.stat gives no value for a missing file (luaposix 36); sys.stat gives nil, msg, errno.
    posix.set("stat", func(lua, |lua, a| match arg_str(&a, 0).and_then(|p| std::fs::metadata(crate::tools::bytes::path(p)).ok()) {
        Some(md) => posix_stat(lua, &md, arg_str(&a, 1)),
        None => none(),
    })?)?;
    stat.set("stat", func(lua, |lua, a| {
        let p = arg_str(&a, 0).unwrap_or_default();
        match std::fs::metadata(crate::tools::bytes::path(&p)) {
            Ok(md) => sys_stat(lua, &md),
            Err(e) => fail(lua, &p, e),
        }
    })?)?;
    stat.set("lstat", func(lua, |lua, a| {
        let p = arg_str(&a, 0).unwrap_or_default();
        match std::fs::symlink_metadata(crate::tools::bytes::path(&p)) {
            Ok(md) => sys_stat(lua, &md),
            Err(e) => fail(lua, &p, e),
        }
    })?)?;
    let mkdir = func(lua, |lua, a| {
        use std::os::unix::fs::DirBuilderExt;
        let p = arg_str(&a, 0).unwrap_or_default();
        let mode = a.get(1).and_then(num).unwrap_or(0o777 as f64) as u32;
        match std::fs::DirBuilder::new().mode(mode).create(crate::tools::bytes::path(&p)) {
            Ok(()) => int(0),
            Err(e) => fail(lua, &p, e),
        }
    })?;
    stat.set("mkdir", mkdir.clone())?;
    posix.set("mkdir", mkdir)?;

    // SAFETY: getlogin returns null or a static string.
    unistd.set("getlogin", func(lua, |lua, _| opt_s(lua, c_str(unsafe { getlogin() })))?)?;
    let pwd = lua.create_table()?;
    pwd.set("getpwuid", func(lua, |lua, a| {
        let uid = a.first().and_then(num).map_or_else(|| unsafe { getuid() }, |n| n as u32);
        // SAFETY: getpwuid returns null or a pointer to a static struct passwd.
        let Some(pw) = (unsafe { getpwuid(uid).as_ref() }) else { return none() };
        let t = lua.create_table()?;
        t.set("pw_name", c_str(pw.pw_name))?;
        t.set("pw_dir", c_str(pw.pw_dir))?;
        t.set("pw_shell", c_str(pw.pw_shell))?;
        t.set("pw_gecos", c_str(pw.pw_gecos))?;
        t.set("pw_uid", pw.pw_uid as i64)?;
        t.set("pw_gid", pw.pw_gid as i64)?;
        one(Value::Table(t))
    })?)?;
    let time_t = lua.create_table()?;
    let gettimeofday = func(lua, |lua, _| {
        let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let t = lua.create_table()?;
        // tv_* is posix.sys.time; sec/usec is the legacy posix.gettimeofday table.
        for (k, v) in [("tv_sec", d.as_secs() as i64), ("tv_usec", d.subsec_micros() as i64), ("sec", d.as_secs() as i64), ("usec", d.subsec_micros() as i64)] {
            t.set(k, v)?;
        }
        one(Value::Table(t))
    })?;
    time_t.set("gettimeofday", gettimeofday.clone())?;
    posix.set("gettimeofday", gettimeofday)?;
    let libgen = lua.create_table()?;
    libgen.set("basename", func(lua, |lua, a| one(s(lua, &base_dir(&arg_str(&a, 0).unwrap_or_default()).0)?))?)?;
    libgen.set("dirname", func(lua, |lua, a| one(s(lua, &base_dir(&arg_str(&a, 0).unwrap_or_default()).1)?))?)?;
    let glob_t = lua.create_table()?;
    glob_t.set("glob", func(lua, |lua, a| {
        let pat = std::ffi::CString::new(arg_str(&a, 0).unwrap_or_else(|| "*".into())).unwrap_or_default();
        let mut g = GlobT { gl_pathc: 0, gl_pathv: std::ptr::null(), _rest: [0; 14] };
        // SAFETY: pat is NUL-terminated; g is zeroed and large enough; globfree releases it.
        let rc = unsafe { glob(pat.as_ptr(), 0, std::ptr::null(), &mut g) };
        let v: Vec<String> = (0..if rc == 0 { g.gl_pathc } else { 0 }).filter_map(|i| c_str(unsafe { *g.gl_pathv.add(i) })).collect();
        unsafe { globfree(&mut g) };
        if rc != 0 {
            return Ok(Variadic::from_iter([Value::Nil, Value::Integer(rc as i64)])); // GLOB_NOMATCH = 3
        }
        let t = lua.create_table()?;
        for (i, p) in v.into_iter().enumerate() {
            t.set(i as i64 + 1, p)?;
        }
        one(Value::Table(t))
    })?)?;
    for (k, t) in [("basename", &libgen), ("dirname", &libgen), ("glob", &glob_t), ("getlogin", &unistd)] {
        let v: Value = t.get(k)?;
        posix.set(k, v)?;
    }
    posix.set("getpwuid", pwd.get::<_, Value>("getpwuid")?)?;
    for (name, bits) in [("S_ISDIR", 0o040000u32), ("S_ISREG", 0o100000), ("S_ISLNK", 0o120000)] {
        stat.set(name, func(lua, move |_, a| int((a.first().and_then(num).unwrap_or(0.0) as u32 & 0o170000 == bits) as i64))?)?;
    }

    let syslog_t = lua.create_table()?;
    syslog_t.set("openlog", func(lua, |_, a| {
        // openlog keeps the ident pointer until closelog: leak it (one per call, sites call it once).
        let ident = std::ffi::CString::new(arg_str(&a, 0).unwrap_or_default()).unwrap_or_default();
        let opt = a.get(1).and_then(num).unwrap_or(0.0) as i32;
        let fac = a.get(2).and_then(num).unwrap_or(8.0) as i32; // LOG_USER
        // SAFETY: ident lives forever (leaked); option/facility are plain ints.
        unsafe { openlog(Box::leak(ident.into_boxed_c_str()).as_ptr(), opt, fac) };
        int(0)
    })?)?;
    syslog_t.set("syslog", func(lua, |_, a| {
        let pri = a.first().and_then(num).unwrap_or(6.0) as i32;
        let msg = std::ffi::CString::new(arg_str(&a, 1).unwrap_or_default().replace('\0', "")).unwrap_or_default();
        // SAFETY: "%s" with one valid C string.
        unsafe { syslog(pri, c"%s".as_ptr(), msg.as_ptr()) };
        int(0)
    })?)?;
    syslog_t.set("closelog", func(lua, |_, _| {
        // SAFETY: no arguments.
        unsafe { closelog() };
        int(0)
    })?)?;
    for (k, v) in [
        ("LOG_EMERG", 0), ("LOG_ALERT", 1), ("LOG_CRIT", 2), ("LOG_ERR", 3), ("LOG_WARNING", 4), ("LOG_NOTICE", 5),
        ("LOG_INFO", 6), ("LOG_DEBUG", 7), ("LOG_USER", 8), ("LOG_LOCAL0", 128), ("LOG_LOCAL1", 136), ("LOG_LOCAL2", 144),
        ("LOG_LOCAL3", 152), ("LOG_LOCAL4", 160), ("LOG_LOCAL5", 168), ("LOG_LOCAL6", 176), ("LOG_LOCAL7", 184),
        ("LOG_PID", 1), ("LOG_CONS", 2), ("LOG_NDELAY", 8),
    ] {
        syslog_t.set(k, v)?;
    }
    for k in ["openlog", "closelog"] {
        let v: Value = syslog_t.get(k)?;
        posix.set(k, v)?;
    }
    // luaposix 36: posix.syslog is the submodule table (contrib checks for that).
    posix.set("syslog", syslog_t.clone())?;
    let sys = lua.create_table()?;
    sys.set("stat", stat.clone())?;
    sys.set("time", time_t.clone())?;
    posix.set("unistd", unistd.clone())?;
    posix.set("sys", sys)?;
    posix.set("pwd", pwd.clone())?;
    posix.set("libgen", libgen.clone())?;

    let preload: Table = lua.globals().get::<_, Table>("package")?.get("preload")?;
    for (name, t) in [("posix.unistd", unistd), ("posix.sys.stat", stat), ("posix.syslog", syslog_t), ("posix.pwd", pwd),
        ("posix.sys.time", time_t), ("posix.libgen", libgen), ("posix.glob", glob_t)]
    {
        preload.set(name, lua.create_function(move |_, _: Args| Ok(t.clone()))?)?;
    }
    Ok(posix)
}

/// lfs.symlinkattributes, touch, rmdir, chdir; `permissions` in attributes.
fn lfs_extra(lua: &Lua, lfs: &Table) -> Result<()> {
    let attributes: Function = lfs.get("attributes")?;
    let wrap = |follow: bool| {
        let attributes = attributes.clone();
        func(lua, move |lua, a| {
            let p = arg_str(&a, 0).unwrap_or_default();
            let md = if follow { std::fs::metadata(crate::tools::bytes::path(&p)) } else { std::fs::symlink_metadata(crate::tools::bytes::path(&p)) };
            let Ok(md) = md else {
                return Ok(Variadic::from_iter([Value::Nil, s(lua, &format!("cannot obtain information from file '{p}'"))?]));
            };
            let t: Table = match attributes.call::<_, Value>(p.as_str())? {
                Value::Table(t) => t,
                _ => lua.create_table()?,
            };
            if md.file_type().is_symlink() {
                t.set("mode", "link")?;
                t.set("target", std::fs::read_link(crate::tools::bytes::path(&p)).map(crate::tools::bytes::decode_os).unwrap_or_default())?;
            }
            t.set("permissions", mode_str(md.permissions().mode()))?;
            t.set("ino", md.ino() as i64)?;
            t.set("dev", md.dev() as i64)?;
            t.set("nlink", md.nlink() as i64)?;
            match arg_str(&a, 1) {
                Some(f) => one(t.get(f)?),
                None => one(Value::Table(t)),
            }
        })
    };
    lfs.set("attributes", wrap(true)?)?;
    lfs.set("symlinkattributes", wrap(false)?)?;
    let res = |lua: &Lua, r: std::io::Result<()>| -> Result<Args> {
        match r {
            Ok(()) => one(Value::Boolean(true)),
            Err(e) => Ok(Variadic::from_iter([Value::Nil, s(lua, &e.to_string())?])),
        }
    };
    lfs.set("rmdir", func(lua, move |lua, a| res(lua, std::fs::remove_dir(crate::tools::bytes::path(arg_str(&a, 0).unwrap_or_default()))))?)?;
    lfs.set("chdir", func(lua, move |lua, a| res(lua, std::env::set_current_dir(crate::tools::bytes::path(arg_str(&a, 0).unwrap_or_default()))))?)?;
    lfs.set("touch", func(lua, move |lua, a| {
        let p = arg_str(&a, 0).unwrap_or_default();
        let at = a.get(1).and_then(num).map(|t| std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(t));
        let mt = a.get(2).and_then(num).map(|t| std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(t)).or(at);
        let r = std::fs::OpenOptions::new().write(true).open(crate::tools::bytes::path(&p)).and_then(|f| {
            let now = std::time::SystemTime::now();
            f.set_times(std::fs::FileTimes::new().set_accessed(at.unwrap_or(now)).set_modified(mt.unwrap_or(now)))
        });
        res(lua, r)
    })?)?;
    Ok(())
}
