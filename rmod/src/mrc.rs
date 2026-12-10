//! Port of src/MRC.lua.
//!
//! Module RC data: aliases, version maps, hidden and forbidden rules from
//! the LMOD_MODULERC files (global) and from .modulerc files (per mpath,
//! `__mpathT`). The per-mpath and rule tables are free-form and go through
//! the spider cache (export/import), so they stay `LTbl`.

use crate::lval::{LTbl, LVal};
use crate::module_a::FileA;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// moduleKindT: { kind = "normal"|"hidden"|"soft"|"hard", hidden_loaded = bool }.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModuleKindT {
    pub kind: String,
    pub hidden_loaded: bool,
}

/// Result of MRC:isForbidden() (stored as forbiddenT in MT entries).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForbiddenT {
    pub forbidden_state: String, // forbiddenState: "normal"|"forbid"|"nearly"
    pub message: Option<String>,
    pub nearlymessage: Option<String>,
    pub after: Option<String>,
}

/// The modT argument of isVisible/isForbidden.
#[derive(Debug, Clone, Default)]
pub struct ModT {
    pub full_name: String,
    pub sn: String,
    pub fn_: Option<String>,
    pub mpath: Option<String>,
    pub mpath_a: Option<Vec<String>>,
    /// visibleT: kind -> true (e.g. soft, hidden).
    pub visible_t: BTreeMap<String, bool>,
}

/// Result of MRC:isVisible().
#[derive(Debug, Clone, Default)]
pub struct VisibleResult {
    pub is_visible: bool,
    pub count: bool,
    pub module_kind_t: ModuleKindT,
}

pub struct MRC {
    mpath_t: LTbl,                           // __mpathT: mpath -> tblName -> key -> value
    version2mod_t: BTreeMap<String, String>, // __version2modT
    alias2mod_t: BTreeMap<String, String>,   // __alias2modT
    virtual2mod_t: BTreeMap<String, String>, // __virtual2modT
    full_name_dflt_t: LTbl,                  // __fullNameDfltT: tree of {weight, tree}
    default_t: BTreeMap<String, String>,     // __defaultT
    forbidden_t: LTbl,                       // __forbiddenT
    forbidden_rx_t: LTbl,                    // __forbiddenRxT
    hidden_t: LTbl,                          // __hiddenT
    hidden_rx_t: LTbl,                       // __hiddenRxT
    mod2version_t: Option<BTreeMap<String, String>>,      // __mod2versionT
    full2aliases_t: Option<BTreeMap<String, Vec<String>>>, // __full2aliasesT
}

/// One file of getModuleRCT(): (path, weight "s" or "u").
pub type RcFile = (String, String);

impl MRC {
    /// l_new(self, fnA)
    fn new(_fn_a: Option<&[RcFile]>) -> MRC {
        todo!("MRC.lua:l_new")
    }
    /// MRC:singleton(fnA); fnA defaults to getModuleRCT().
    pub fn singleton() -> Rc<RefCell<MRC>> {
        todo!("MRC.lua:singleton")
    }
    /// MRC:singleton(fnA) with explicit RC files (first call only).
    pub fn singleton_with(_fn_a: &[RcFile]) -> Rc<RefCell<MRC>> {
        todo!("MRC.lua:singleton(fnA)")
    }
    /// MRC:__clear()
    pub fn clear() {
        todo!("MRC.lua:__clear")
    }
    /// MRC:parseModA(modA, weight)
    pub fn parse_mod_a(&mut self, _mod_a: &[LTbl], _weight: &str) {
        todo!("MRC.lua:parseModA")
    }
    /// MRC:pairsForMRC_aliases(mpathA): sorted (alias, target).
    pub fn pairs_for_mrc_aliases(&self, _mpath_a: &[String]) -> Vec<(String, Option<String>)> {
        todo!("MRC.lua:pairsForMRC_aliases")
    }
    /// MRC:isModuleVirtual(name)
    pub fn is_module_virtual(&self, _name: &str) -> bool {
        todo!("MRC.lua:isModuleVirtual")
    }
    /// MRC:pairsForMRC_virtual_at_mpath(mpath): sorted (virtual, impl).
    pub fn pairs_for_mrc_virtual_at_mpath(&self, _mpath: &str) -> Vec<(String, String)> {
        todo!("MRC.lua:pairsForMRC_virtual_at_mpath")
    }
    /// MRC:resolve(mpathA, name)
    pub fn resolve(&self, _mpath_a: &[String], _name: &str) -> String {
        todo!("MRC.lua:resolve")
    }
    /// MRC:search_mapT(tbl_kind, mpath, key): mod2versionT -> Str,
    /// full2aliasesT -> Tbl (array of strings).
    pub fn search_map_t(&mut self, _tbl_kind: &str, _mpath: &str, _key: &str) -> Option<LVal> {
        todo!("MRC.lua:search_mapT")
    }
    /// MRC:parseModA_for_moduleA(name, mpath, modA): the default version.
    pub fn parse_mod_a_for_module_a(&mut self, _name: &str, _mpath: &str, _mod_a: &[LTbl]) -> Option<String> {
        todo!("MRC.lua:parseModA_for_moduleA")
    }
    /// MRC:fullNameDfltT()
    pub fn full_name_dflt_t(&self) -> &LTbl {
        &self.full_name_dflt_t
    }
    /// MRC:mrcMpathT()
    pub fn mrc_mpath_t(&self) -> &LTbl {
        &self.mpath_t
    }
    /// MRC:extract(): ({hiddenT, version2modT, alias2modT}, mrcMpathT).
    pub fn extract(&self) -> (LTbl, LTbl) {
        todo!("MRC.lua:extract")
    }
    /// MRC:export(): serializeTbl of mrcMpathT.
    pub fn export(&self) -> String {
        todo!("MRC.lua:export")
    }
    /// MRC:import(mrcMpathT)
    pub fn import(&mut self, _mrc_mpath_t: &LTbl) {
        todo!("MRC.lua:import")
    }
    /// MRC:isVisible(modT). Reads the FrameStk mt; the mname/mt it puts in
    /// modT are only for hooks, so they are not part of `ModT`.
    pub fn is_visible(&self, _mod_t: &ModT) -> VisibleResult {
        todo!("MRC.lua:isVisible")
    }
    /// MRC:isForbidden(modT): None unless a forbid rule matches.
    pub fn is_forbidden(&self, _mod_t: &ModT) -> Option<ForbiddenT> {
        todo!("MRC.lua:isForbidden")
    }
    /// MRC:update(fnA)
    pub fn update(&mut self, _fn_a: Option<&[RcFile]>) {
        todo!("MRC.lua:update")
    }
    /// MRC:find_wght_for_fullName(fullName, wV)
    pub fn find_wght_for_full_name(&self, _full_name: Option<&str>, _wv: &str) -> String {
        todo!("MRC.lua:find_wght_for_fullName")
    }
    /// MRC:applyWeights(sn, fileA)
    pub fn apply_weights(&self, _sn: Option<&str>, _file_a: &mut FileA) {
        todo!("MRC.lua:applyWeights")
    }
    /// MRC:set_display_mode(kind)
    pub fn set_display_mode(_kind: &str) {
        todo!("MRC.lua:set_display_mode")
    }
    /// MRC:sane_show_hidden(): set of show-hidden modes.
    pub fn sane_show_hidden(&self) -> BTreeMap<String, bool> {
        todo!("MRC.lua:sane_show_hidden")
    }
    /// MRC:show_hidden() (class function).
    pub fn show_hidden() -> bool {
        todo!("MRC.lua:show_hidden")
    }
}

