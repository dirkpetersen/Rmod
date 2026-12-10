//! Port of src/ModuleA.lua.
//!
//! moduleA: one entry per mpath with T = sn -> {fileT, dirT, defaultT,
//! defaultA}. T has the same shape as the spider moduleT (it is copied
//! from spiderT[mpath] when the cache is used), so it stays `LTbl`.

use crate::location_t::LocationT;
use crate::lval::LTbl;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// fileA from collectFileA: blocks of entries {sn, fullName, version,
/// dotHiddenCanonVs, fn, wV, pV, mpath}.
/// shortcut: entries are `LTbl` because collection_file_a.rs owns the shape; make it a struct there.
pub type FileA = Vec<Vec<LTbl>>;

/// One moduleA element: {mpath, T, brokenA}.
#[derive(Debug, Clone, Default)]
pub struct MpathEntry {
    pub mpath: String,
    pub t: LTbl,
    pub broken_a: Option<LTbl>,
}

/// One build_availA element: {mpath, A}; A entries are
/// {fullName, pV, fn, sn, propT, provides, moduleKindT, forbiddenT}.
#[derive(Debug, Clone, Default)]
pub struct AvailEntry {
    pub mpath: String,
    pub a: Vec<LTbl>,
}

/// A defaultT value: fn -> {sn, count, fullName, weight}.
#[derive(Debug, Clone, Default)]
pub struct DefaultEntry {
    pub sn: String,
    pub count: i64,
    pub full_name: String,
    pub weight: String,
}

pub struct ModuleA {
    module_a: Vec<MpathEntry>,                    // __moduleA
    is_nvv: bool,                                 // __isNVV
    spider_built: bool,                           // __spiderBuilt
    location_t: Option<LocationT>,                // __locationT
    default_t: BTreeMap<String, DefaultEntry>,    // __defaultT
}

impl ModuleA {
    /// ModuleA:singleton{spider_cache=..., reset=..., resetFlag=...}
    pub fn singleton(_spider_cache: bool) -> Rc<RefCell<ModuleA>> {
        todo!("ModuleA.lua:singleton")
    }
    /// ModuleA:singleton{reset=true, ...}
    pub fn singleton_reset(_spider_cache: bool, _reset: bool, _reset_flag: bool) -> Rc<RefCell<ModuleA>> {
        todo!("ModuleA.lua:singleton(reset)")
    }
    /// ModuleA:__clear(t)
    pub fn clear(_testing: bool) {
        todo!("ModuleA.lua:__clear")
    }
    /// ModuleA:__new(mpathA, maxdepthT, moduleRCT, spiderT, brokenT)
    pub fn new(
        _mpath_a: &[String],
        _maxdepth_t: &BTreeMap<String, i64>,
        _module_rc_t: &LTbl,
        _spider_t: Option<&LTbl>,
        _broken_t: Option<&LTbl>,
    ) -> ModuleA {
        todo!("ModuleA.lua:__new")
    }
    /// ModuleA:applyWeights(fullNameDfltT)
    pub fn apply_weights(&mut self, _full_name_dflt_t: &LTbl) {
        todo!("ModuleA.lua:applyWeights")
    }
    /// ModuleA:__find_all_defaults()
    pub fn find_all_defaults(&mut self) {
        todo!("ModuleA.lua:__find_all_defaults")
    }
    /// ModuleA:build_availA()
    pub fn build_avail_a(&self) -> Vec<AvailEntry> {
        todo!("ModuleA.lua:build_availA")
    }
    /// ModuleA:inherited_search(search_fullName, orig_fn)
    pub fn inherited_search(&self, _search_full_name: &str, _orig_fn: &str) -> Option<String> {
        todo!("ModuleA.lua:inherited_search")
    }
    /// ModuleA:search(name): (sn, versionStr, fileA); None if not found.
    pub fn search(&mut self, _name: &str) -> Option<(String, Option<String>, FileA)> {
        todo!("ModuleA.lua:search")
    }
    /// ModuleA:update{spider_cache=...}
    pub fn update(&mut self, _spider_cache: bool) {
        todo!("ModuleA.lua:update")
    }
    /// ModuleA:moduleA()
    pub fn module_a(&self) -> &[MpathEntry] {
        &self.module_a
    }
    /// ModuleA:isNVV()
    pub fn is_nvv(&self) -> bool {
        self.is_nvv
    }
    /// ModuleA:setSpiderBuilt(value)
    pub fn set_spider_built(&mut self, value: bool) {
        self.spider_built = value;
    }
    /// ModuleA:spiderBuilt()
    pub fn spider_built(&self) -> bool {
        self.spider_built
    }
    /// ModuleA:locationT(): empty for NVV module trees.
    pub fn location_t(&mut self) -> LTbl {
        todo!("ModuleA.lua:locationT")
    }
    /// ModuleA:defaultT()
    pub fn default_t(&mut self) -> &BTreeMap<String, DefaultEntry> {
        todo!("ModuleA.lua:defaultT")
    }
}
