//! Port of src/Pkg.lua, src/PkgBase.lua, src/PkgTACC.lua, src/StandardPackage.lua.
//!
//! Modulefiles use it from Lua:
//! `local pkg = Pkg:new{Category=..., level=1}; pkg:setStandardPaths("BIN","LIB")`.
//! `lua_module` builds that Lua-visible class (exposed as `Pkg` and in the sandbox).
//! A Lua pkg object is a table with the ctor keys plus `_pkgName`, `_pkgVersion`,
//! `_pkgNameVer`, `_display_name`, `_pkgRoot`, `_pkgBase`; its metatable
//! `__index` is the class table, whose methods are Rust closures.

use crate::lua::bridge::{lua_error, table_to_ltbl, to_string_opt};
use crate::lval::{LTbl, LVal};
use crate::main_control::mcp;
use crate::tools::file_ops::path_join;
use crate::tools::lua_pattern::{gsub, match1};
use omnilua::{Lua, Table, Value, Variadic};
use std::rc::Rc;

/// Which subclass of PkgBase (they differ in `name` and `_build_pkgBase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkgKind {
    /// Pkg.lua: base under `pkgRoot` plus the hierarchy levels.
    Pkg,
    /// PkgTACC.lua: base next to the modulefile directory.
    PkgTACC,
}

/// A package object (PkgBase:new(t)).
#[derive(Debug, Clone)]
pub struct Pkg {
    pub kind: PkgKind,
    /// All keys of `t` (`Category`, `Description`, `URL`, `Keywords`,
    /// `License`, `help`, `display_name`, `pkgRoot`, `level`, `digit_rule`, ...).
    pub t: LTbl,
    /// `_pkgName` = myModuleName()
    pub pkg_name: String,
    /// `_pkgVersion` = myModuleVersion()
    pub pkg_version: String,
    /// `_pkgNameVer` = myModuleFullName()
    pub pkg_name_ver: String,
    /// `_display_name` = t.display_name or pkg_name
    pub display_name: String,
    /// `_pkgRoot` = t.pkgRoot or SITE_PACKAGE_ROOT (default /opt/apps)
    pub pkg_root: String,
    /// `_pkgBase`
    pub pkg_base: String,
    /// `level` (default 0)
    pub level: i64,
    /// `digit_rule` (default 2)
    pub digit_rule: i64,
}

fn tget(t: &LTbl, k: &str) -> Option<String> {
    t.get(&k.into()).map(LVal::to_lua_string)
}

fn tnum(t: &LTbl, k: &str, dflt: i64) -> i64 {
    match t.get(&k.into()) {
        Some(LVal::Int(i)) => *i,
        Some(LVal::Num(n)) => *n as i64,
        Some(LVal::Str(s)) => s.trim().parse().unwrap_or(dflt),
        _ => dflt,
    }
}

impl Pkg {
    /// PkgBase.build(name): "Pkg" or "PkgTACC" class.
    pub fn build(name: &str) -> PkgKind {
        match name {
            "PkgTACC" => PkgKind::PkgTACC,
            _ => PkgKind::Pkg,
        }
    }

    /// PkgBase:new(t): read the module name from the frame stack, compute
    /// pkgBase, then setPkgInfo (whatis/help calls).
    pub fn new(kind: PkgKind, t: &LTbl) -> Pkg {
        crate::tools::dbg::start(&["PkgBase:new()"]);
        let mc = mcp();
        let pkg_name = mc.my_module_name().unwrap_or_default();
        let mut o = Pkg {
            kind,
            t: t.clone(),
            pkg_version: mc.my_module_version().unwrap_or_default(),
            pkg_name_ver: mc.my_module_full_name().unwrap_or_default(),
            display_name: tget(t, "display_name").unwrap_or_else(|| pkg_name.clone()),
            pkg_root: tget(t, "pkgRoot").unwrap_or_else(|| crate::tools::bytes::var("SITE_PACKAGE_ROOT").unwrap_or_else(|_| "/opt/apps".into())),
            pkg_name,
            pkg_base: String::new(),
            level: tnum(t, "level", 0),
            digit_rule: tnum(t, "digit_rule", 2),
        };
        o.pkg_base = o.build_pkg_base(o.level);
        o.set_pkg_info();
        crate::tools::dbg::fini("PkgBase:new");
        o
    }

    /// Pkg:name() / PkgTACC:name()
    pub fn name(&self) -> &'static str {
        match self.kind {
            PkgKind::Pkg => "Pkg",
            PkgKind::PkgTACC => "PkgTACC",
        }
    }

    /// PkgBase:pkgBaseName()
    pub fn pkg_base_name(&self) -> &'static str {
        "PkgBase"
    }

    /// Pkg:_build_pkgBase(level) / PkgTACC:_build_pkgBase(level)
    pub fn build_pkg_base(&self, level: i64) -> String {
        match self.kind {
            PkgKind::Pkg => {
                let mut a = vec![self.pkg_root.clone()];
                if level > 0 {
                    let hier_a = crate::modfuncs::hierarchy_a_vec(&self.pkg_name_ver, level);
                    for i in (0..level as usize).rev() {
                        a.push(gsub(&gsub(hier_a.get(i).map(String::as_str).unwrap_or(""), "/", "-"), "%.", "_"));
                    }
                }
                a.push(self.pkg_name_ver.clone());
                path_join(&a.iter().map(String::as_str).collect::<Vec<_>>())
            }
            PkgKind::PkgTACC => {
                let dir = match1(&mcp().my_file_name().unwrap_or_default(), "(.*)/modulefile").unwrap_or_default();
                path_join(&[&dir, &self.pkg_name_ver])
            }
        }
    }

    /// PkgBase:setPkgInfo(): whatis Name/Version/Category/... and help.
    pub fn set_pkg_info(&self) {
        let mc = mcp();
        mc.whatis(&format!("Name: {}", self.display_name));
        mc.whatis(&format!("Version: {}", self.pkg_version));
        for k in ["Category", "Description", "URL", "Keywords", "License"] {
            if let Some(LVal::Str(v)) = self.t.get(&k.into()) {
                mc.whatis(&format!("{k}: {v}"));
            }
        }
        if let Some(h) = self.t.get(&"help".into()).filter(|v| v.truthy()) {
            mc.help(&[h.to_lua_string(), format!("\nVersion {}\n", self.pkg_version)]);
        }
    }

    /// PkgBase:setStandardPaths(...): keys DIR, BIN, LIB, INC, DOC, MAN
    /// -> setenv <SITE>_<PKG>_<KEY>, prepend PATH/MANPATH.
    pub fn set_standard_paths(&self, keys: &[String]) {
        let site_name = crate::hook::apply("SiteName", &[]).first().and_then(to_string_opt).unwrap_or_default().to_uppercase();
        let pkg_name_u = self.display_name.to_uppercase();
        for key in keys {
            let v = key.to_uppercase();
            let pp = match v.as_str() {
                "DIR" => "",
                "BIN" => "bin",
                "LIB" => "lib",
                "INC" => "include",
                "DOC" => "doc",
                "MAN" => "man",
                _ => {
                    mcp().error(&crate::tools::i18n::msg_args(&[("msg", "e_setStandardPaths".into()), ("key", key.as_str().into())]));
                    continue;
                }
            };
            let name = format!("{site_name}_{pkg_name_u}_{v}");
            let path = path_join(&[&self.pkg_base, pp]);
            // Through the modulefile functions, like the Lua code (argument checks, mode choice).
            crate::lua::sandbox::with_lua(|lua| -> omnilua::Result<()> {
                let s = |x: &str| lua.create_string(crate::tools::bytes::encode(x)).map(Value::String);
                crate::modfuncs::setenv(lua, Variadic::from_iter([s(&name)?, s(&path)?]))?;
                let var = match v.as_str() {
                    "BIN" => Some("PATH"),
                    "MAN" => Some("MANPATH"),
                    _ => None,
                };
                if let Some(var) = var {
                    crate::modfuncs::prepend_path(lua, Variadic::from_iter([s(var)?, s(&path)?]))?;
                }
                Ok(())
            })
            .expect("setStandardPaths");
        }
    }

    /// Pkg:moduleDir(): MODULEPATH_ROOT/Compiler|MPI/<hier>/<name>/<version per digit_rule>.
    pub fn module_dir(&self) -> String {
        let level = self.level;
        let mut a: Vec<String> = Vec::new();
        a.extend(crate::tools::bytes::var("MODULEPATH_ROOT").ok());
        match level {
            0 => a.push("Compiler".into()),
            1 => a.push("MPI".into()),
            _ => {}
        }
        if level > 0 {
            let hier_a = crate::modfuncs::hierarchy_a_vec(&self.pkg_name_ver, level);
            for i in (0..level as usize).rev() {
                a.extend(hier_a.get(i).cloned());
            }
        }
        // l_digit_rule_pattern: "(%d+%.%d+)%.?" for digit_rule 2
        let patt = format!("({}%d+)%.?", "%d+%.".repeat((self.digit_rule - 1).max(0) as usize));
        let pkg_v = match1(&self.pkg_version, &patt);
        a.push(path_join(&[&self.pkg_name, pkg_v.as_deref().unwrap_or("")]));
        path_join(&a.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// PkgBase:pkgName()
    pub fn pkg_name(&self) -> &str {
        &self.pkg_name
    }

    /// PkgBase:pkgDisplayName()
    pub fn pkg_display_name(&self) -> &str {
        &self.display_name
    }

    /// PkgBase:pkgVersion()
    pub fn pkg_version(&self) -> &str {
        &self.pkg_version
    }

    /// PkgBase:pkgBase()
    pub fn pkg_base(&self) -> &str {
        &self.pkg_base
    }

    /// The Pkg back from a Lua object table.
    fn from_table(kind: PkgKind, o: &Table) -> Pkg {
        let t = table_to_ltbl(o);
        let s = |k: &str| tget(&t, k).unwrap_or_default();
        Pkg {
            kind,
            pkg_name: s("_pkgName"),
            pkg_version: s("_pkgVersion"),
            pkg_name_ver: s("_pkgNameVer"),
            display_name: s("_display_name"),
            pkg_root: s("_pkgRoot"),
            pkg_base: s("_pkgBase"),
            level: tnum(&t, "level", 0),
            digit_rule: tnum(&t, "digit_rule", 2),
            t,
        }
    }
}

fn self_tbl(a: &Variadic<Value>) -> omnilua::Result<Table> {
    match a.first() {
        Some(Value::Table(t)) => Ok(t.clone()),
        _ => Err(lua_error("Pkg method called without self (use pkg:method())")),
    }
}

/// The class table of one PkgBase subclass.
fn class_table(lua: &Lua, kind: PkgKind) -> omnilua::Result<Table> {
    let class = lua.create_table()?;
    let mt = lua.create_table()?;
    mt.set("__index", class.clone())?;
    let mt = Rc::new(mt);
    let m = mt.clone();
    class.set(
        "new",
        lua.create_function(move |lua, a: Variadic<Value>| {
            let t = match a.get(1) {
                Some(Value::Table(t)) => t.clone(),
                _ => lua.create_table()?,
            };
            let p = Pkg::new(kind, &table_to_ltbl(&t));
            let o = lua.create_table()?;
            for (k, v) in t.raw_pairs()? {
                o.raw_set(k, v)?;
            }
            for (k, v) in [
                ("_pkgName", &p.pkg_name),
                ("_pkgVersion", &p.pkg_version),
                ("_pkgNameVer", &p.pkg_name_ver),
                ("_display_name", &p.display_name),
                ("_pkgRoot", &p.pkg_root),
                ("_pkgBase", &p.pkg_base),
            ] {
                o.raw_set(k, v.as_str())?;
            }
            o.set_metatable(Some(&m))?;
            Ok(o)
        })?,
    )?;
    let getter = |f: fn(&Pkg) -> String| {
        lua.create_function(move |_, a: Variadic<Value>| Ok(f(&Pkg::from_table(kind, &self_tbl(&a)?))))
    };
    class.set("name", getter(|p| p.name().into())?)?;
    class.set("pkgBaseName", getter(|p| p.pkg_base_name().into())?)?;
    class.set("pkgName", getter(|p| p.pkg_name.clone())?)?;
    class.set("pkgDisplayName", getter(|p| p.display_name.clone())?)?;
    class.set("pkgVersion", getter(|p| p.pkg_version.clone())?)?;
    class.set("pkgBase", getter(|p| p.pkg_base.clone())?)?;
    class.set("moduleDir", getter(|p| p.module_dir())?)?;
    class.set("setPkgInfo", lua.create_function(move |_, a: Variadic<Value>| {
        Pkg::from_table(kind, &self_tbl(&a)?).set_pkg_info();
        Ok(())
    })?)?;
    class.set("setStandardPaths", lua.create_function(move |_, a: Variadic<Value>| {
        let keys: Vec<String> = a.iter().skip(1).map(|v| to_string_opt(v).unwrap_or_default()).collect();
        Pkg::from_table(kind, &self_tbl(&a)?).set_standard_paths(&keys);
        Ok(())
    })?)?;
    class.set("_build_pkgBase", lua.create_function(move |_, a: Variadic<Value>| {
        let level = a.get(1).and_then(to_string_opt).and_then(|s| s.parse().ok()).unwrap_or(0);
        Ok(Pkg::from_table(kind, &self_tbl(&a)?).build_pkg_base(level))
    })?)?;
    Ok(class)
}

/// Build the Lua-visible `Pkg` class table (`Pkg:new{...}` and the methods above).
pub fn lua_module(lua: &Lua) -> omnilua::Result<Table> {
    class_table(lua, PkgKind::Pkg)
}

/// StandardPackage.lua: register the default SiteName, msgHook, groupName and
/// reverseMapPathFilter hooks and `sandbox_registration{Pkg = Pkg}`.
pub fn standard_package(lua: &Lua) -> omnilua::Result<()> {
    use crate::hook::{register, HookFn};
    use crate::lua::sandbox::with_lua;
    use crate::tools::cosmic;
    let lstr = |s: String| with_lua(|lua| lua.create_string(crate::tools::bytes::encode(&s)).map(Value::String)).unwrap_or(Value::Nil);

    // PkgBase = require("PkgBase"); Pkg = PkgBase.build("Pkg")
    let pkg = lua_module(lua)?;
    let pkg_base = lua.create_table()?;
    pkg_base.set("build", lua.create_function(|lua, name: Option<String>| class_table(lua, Pkg::build(name.as_deref().unwrap_or("Pkg"))))?)?;
    lua.globals().set("PkgBase", pkg_base)?;
    lua.globals().set("Pkg", pkg.clone())?;

    register("SiteName", HookFn::Rust(Rc::new(move |_| vec![lstr(cosmic::value("LMOD_SITE_NAME").unwrap_or_else(|| "LMOD".into()))])), None);

    // l_msg(kind, a): append the fill-worded message lines to a.
    register(
        "msgHook",
        HookFn::Rust(Rc::new(move |args: &[Value]| {
            let kind = args.first().and_then(to_string_opt).unwrap_or_default();
            let Some(Value::Table(a)) = args.get(1).cloned() else { return Vec::new() };
            let twidth = crate::tools::term_width::term_width();
            let s = crate::tools::i18n::i18n(&kind, &LTbl::new()).unwrap_or_default();
            let mut add: Vec<String> = Vec::new();
            if !s.is_empty() {
                for line in crate::tools::string_utils::split(&s, "\n") {
                    add.push("\n".into());
                    add.push(crate::tools::string_utils::fill_words(&line, "", twidth));
                }
                add.push("\n".into());
            }
            add.push("\n".into());
            let n = a.len().unwrap_or(0);
            for (i, x) in add.into_iter().enumerate() {
                let _ = a.raw_set(n as i64 + 1 + i as i64, lstr(x));
            }
            vec![Value::Table(a)]
        })),
        None,
    );

    register(
        "groupName",
        HookFn::Rust(Rc::new(move |args: &[Value]| {
            use crate::tools::file_ops::{extname, remove_ext};
            let f = args.first().and_then(to_string_opt).unwrap_or_default();
            let os_name = std::fs::read_to_string(crate::tools::bytes::path("/proc/sys/kernel/ostype")).map(|s| s.trim().to_string()).unwrap_or_else(|_| "Linux".into());
            let sname = cosmic::value("LMOD_SYSTEM_NAME").map(|s| s + "_").unwrap_or_default();
            vec![lstr(format!("{}.{sname}{}_{os_name}{}", remove_ext(&f), std::env::consts::ARCH, extname(&f)))]
        })),
        None,
    );

    register(
        "reverseMapPathFilter",
        HookFn::Rust(Rc::new(|_| {
            with_lua(|lua| -> omnilua::Result<Vec<Value>> {
                let ignore = ["/bin", "/sbin", "/usr/bin", "/usr/sbin", "/usr/local/share/bin", "/usr/lib", "/opt/local/bin"];
                let ia = lua.create_table()?;
                for (i, d) in ignore.iter().enumerate() {
                    ia.raw_set(i as i64 + 1, *d)?;
                }
                Ok(vec![Value::Table(lua.create_table()?), Value::Table(ia)])
            })
            .unwrap_or_default()
        })),
        None,
    );

    let t = lua.create_table()?;
    t.set("Pkg", pkg)?;
    crate::lua::sandbox::sandbox_registration(lua, Value::Table(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digit_rule_pattern() {
        // Pkg.lua l_digit_rule_pattern(2) = "(%d+%.%d+)%.?"
        assert_eq!(match1("3.0.4", "(%d+%.%d+)%.?").as_deref(), Some("3.0"));
        assert_eq!(Pkg::build("PkgTACC"), PkgKind::PkgTACC);
    }
}
