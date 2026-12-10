//! Port of src/Cache.lua.

use crate::lval::LTbl;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Shared Lua-like table: Cache:build hands out the same tables it keeps.
pub type SharedTbl = Rc<RefCell<LTbl>>;

/// Option table of `Cache:singleton{...}`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheOpts {
    pub dont_write: bool,
    pub no_mrc: bool,
    pub quiet: bool,
    pub build_cache: bool,
    pub build_fresh: bool,
}

/// One entry of systemDirA / usrSpiderTFnA: candidate cache files.
#[derive(Debug, Clone)]
pub struct CacheDirEntry {
    pub file_a: Vec<String>,
    pub timestamp: f64,
    /// "system" or "your".
    pub file_t: String,
}

/// Result of Cache:build: (spiderT, dbT, brokenT, mpathMapT, providedByT).
#[derive(Debug, Clone)]
pub struct CacheTbls {
    pub spider_t: SharedTbl,
    pub db_t: SharedTbl,
    pub broken_t: SharedTbl,
    pub mpath_map_t: SharedTbl,
    pub provided_by_t: SharedTbl,
}

/// Cache singleton.
#[derive(Debug)]
pub struct Cache {
    pub usr_cache_dir: String,
    pub usr_cache_invalid_fn: String,
    pub usr_spider_t_fn_a: Vec<CacheDirEntry>,
    pub usr_spider_t_fn: String,
    pub system_dir_a: Vec<CacheDirEntry>,
    pub dont_write: bool,
    pub no_mrc: bool,
    pub build_cache: bool,
    pub build_fresh: bool,
    pub quiet: bool,
    pub module_dir_a: Vec<String>,
    /// mpath -> time read (-1 = not yet).
    pub m_d_t: BTreeMap<String, f64>,
    /// mpath -> walk time (None = not walked yet).
    pub spider_dir_t: BTreeMap<String, Option<f64>>,
    pub tbls: CacheTbls,
}

impl Cache {
    /// Cache:singleton(t): build once, merge quiet/buildCache/buildFresh, add
    /// new MODULEPATH dirs to mDT/spiderDirT.
    pub fn singleton(_t: CacheOpts) -> Rc<RefCell<Cache>> {
        todo!("Cache.lua:singleton")
    }

    /// Cache:build(fast): read or build the spider cache. `None` when
    /// buildCache is off (Lua returns five falses). Takes the Rc so it can
    /// drop its borrow while modulefiles run (they may re-enter Cache).
    pub fn build(_this: &Rc<RefCell<Cache>>, _fast: bool) -> Option<CacheTbls> {
        todo!("Cache.lua:build")
    }

    /// Cache:__clear()
    pub fn clear() {
        todo!("Cache.lua:__clear")
    }
}
