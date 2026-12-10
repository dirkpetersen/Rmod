//! Port of src/Pkg.lua, src/PkgBase.lua, src/PkgTACC.lua, src/StandardPackage.lua.
//!
//! Modulefiles use it from Lua:
//! `local pkg = Pkg:new{Category=..., level=1}; pkg:setStandardPaths("BIN","LIB")`.
//! `lua_module` builds that Lua-visible class (exposed as `Pkg` and in the sandbox).

use crate::lval::LTbl;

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

impl Pkg {
    /// PkgBase.build(name): "Pkg" or "PkgTACC" class.
    pub fn build(_name: &str) -> PkgKind {
        todo!("PkgBase.lua:build")
    }

    /// PkgBase:new(t): read the module name from the frame stack, compute
    /// pkgBase, then setPkgInfo (whatis/help calls).
    pub fn new(_kind: PkgKind, _t: &LTbl) -> Pkg {
        todo!("PkgBase.lua:new")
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
    pub fn build_pkg_base(&self, _level: i64) -> String {
        todo!("Pkg.lua:_build_pkgBase")
    }

    /// PkgBase:setPkgInfo(): whatis Name/Version/Category/... and help.
    pub fn set_pkg_info(&self) {
        todo!("PkgBase.lua:setPkgInfo")
    }

    /// PkgBase:setStandardPaths(...): keys DIR, BIN, LIB, INC, DOC, MAN
    /// -> setenv <SITE>_<PKG>_<KEY>, prepend PATH/MANPATH.
    pub fn set_standard_paths(&self, _keys: &[String]) {
        todo!("PkgBase.lua:setStandardPaths")
    }

    /// Pkg:moduleDir(): MODULEPATH_ROOT/Compiler|MPI/<hier>/<name>/<version per digit_rule>.
    pub fn module_dir(&self) -> String {
        todo!("Pkg.lua:moduleDir")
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
}

/// Build the Lua-visible `Pkg` class table (`Pkg:new{...}` and the methods above).
pub fn lua_module(_lua: &omnilua::Lua) -> omnilua::Result<omnilua::Table> {
    todo!("Pkg.lua:(Lua class)")
}

/// StandardPackage.lua: register the default SiteName, msgHook, groupName and
/// reverseMapPathFilter hooks and `sandbox_registration{Pkg = Pkg}`.
pub fn standard_package(_lua: &omnilua::Lua) -> omnilua::Result<()> {
    todo!("StandardPackage.lua")
}
