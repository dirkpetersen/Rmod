//! Port of src/ModuleA.lua.
//!
//! moduleA: one entry per mpath with T = sn -> {fileT, dirT, defaultT,
//! defaultA}. T has the same shape as the spider moduleT (it is copied
//! from spiderT[mpath] when the cache is used), so it stays `LTbl`.

use crate::cache::{Cache, CacheOpts, CacheTbls};
use crate::collection_file_a::{collect_file_a, FileEntry};
use crate::dir_tree::{DirEntry, DirTree};
use crate::frame_stk::FrameStk;
use crate::location_t::LocationT;
use crate::lval::{LKey, LTbl, LVal};
use crate::mrc::{ModT, MRC};
use crate::parse_version::parse_version;
use crate::tools::file_ops::{barefilename, is_dir, path_join};
use crate::tools::lua_pattern::{find, gsub, lmatch};
use crate::tools::string_utils::escape;
use crate::tools::{cosmic, dbg};
use crate::utils::{case_independent_cmp, extract_full_name, is_marked, path2path_a, regular_cmp};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// fileA from collectFileA: one block of entries per matching moduleT entry.
pub type FileA = Vec<Vec<FileEntry>>;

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

thread_local! {
    static S_MODULE_A: RefCell<Option<Rc<RefCell<ModuleA>>>> = const { RefCell::new(None) };
}

// ---- LTbl helpers for moduleT nodes ----

/// `t[k]` as a table.
pub(crate) fn tget<'a>(t: &'a LTbl, k: &str) -> Option<&'a LTbl> {
    t.get(&LKey::from(k)).and_then(LVal::as_tbl)
}
pub(crate) fn tget_mut<'a>(t: &'a mut LTbl, k: &str) -> Option<&'a mut LTbl> {
    t.get_mut(&LKey::from(k)).and_then(LVal::as_tbl_mut)
}
/// `next(t[k]) ~= nil`
pub(crate) fn has(t: &LTbl, k: &str) -> bool {
    tget(t, k).is_some_and(|x| !x.is_empty())
}
/// `t[k]` as a string.
pub(crate) fn sget<'a>(t: &'a LTbl, k: &str) -> Option<&'a str> {
    t.get(&LKey::from(k)).and_then(LVal::as_str)
}
/// String keys and table values of `t[k]` (pairs over fileT/dirT).
pub(crate) fn entries<'a>(t: &'a LTbl, k: &str) -> impl Iterator<Item = (&'a str, &'a LTbl)> {
    tget(t, k).into_iter().flatten().filter_map(|(k, v)| match (k, v) {
        (LKey::Str(k), LVal::Tbl(v)) => Some((k.as_str(), v)),
        _ => None,
    })
}
fn set(t: &mut LTbl, k: &str, v: impl Into<LVal>) {
    t.insert(k.into(), v.into());
}
/// `s:sub(2,-1)`
fn tail(s: &str) -> &str {
    s.get(1..).unwrap_or("")
}

/// Cache:singleton{quiet=terse, buildCache=true}:build()
fn cache_build() -> Option<CacheTbls> {
    let quiet = crate::options::master_tbl().borrow().terse;
    let cache = Cache::singleton(CacheOpts { quiet, build_cache: true, ..Default::default() });
    Cache::build(&cache, false)
}

/// The current MT's (modulePathA, maxDepthT).
fn mt_mpath() -> (Vec<String>, BTreeMap<String, i64>) {
    let mt = FrameStk::singleton().borrow().mt();
    let mt = mt.borrow();
    (mt.module_path_a().to_vec(), mt.max_depth_t().clone())
}

/// l_addPV(sn, v, pV, wV): add parsed (pV) and weighted (wV) version strings.
/// The penalty chars: '*' words, [0-9] numbers, 'M' meta modules, '^' marked
/// defaults, 's' system rc, 'u' user rc, '~' above all files.
fn add_pv(sn: &str, v: &mut LTbl, pv: &str, wv: &str) {
    let value = tget(v, "defaultT").filter(|d| !d.is_empty()).and_then(|d| d.get(&"value".into())).cloned();
    let is_default = |bn: &str, full: &str| matches!(&value, Some(LVal::Str(s)) if s == bn || s == full);
    let join = |a: &str, b: &str| if a.is_empty() { b.to_string() } else { format!("{a}/{b}") };

    if let Some(file_t) = tget_mut(v, "fileT") {
        for (k, vv) in file_t.iter_mut() {
            let (LKey::Str(full_name), LVal::Tbl(vv)) = (k, vv) else { continue };
            let bn = barefilename(full_name);
            let pv1 = parse_version(&bn);
            let wv1 = if is_default(&bn, full_name) { format!("^{}", tail(&pv1)) } else { pv1.clone() };
            set(vv, "pV", join(pv, &pv1));
            set(vv, "wV", join(wv, &wv1));
        }
    }
    if let Some(dir_t) = tget_mut(v, "dirT") {
        for (k, vv) in dir_t.iter_mut() {
            let (LKey::Str(full_name), LVal::Tbl(vv)) = (k, vv) else { continue };
            let dir_n = barefilename(full_name);
            let pv1 = gsub(&parse_version(&dir_n), "%.%*zfinal$", "");
            let wv1 = if is_default(&dir_n, full_name) { format!("^{}", tail(&pv1)) } else { pv1.clone() };
            add_pv(sn, vv, &join(pv, &pv1), &join(wv, &wv1));
        }
    }
}

/// l_GroupIntoModules(self, level, maxdepth, mpath, dirT, T)
fn group_into_modules(is_nvv: &mut bool, level: i64, maxdepth: i64, mpath: &str, dir_t: &LTbl, t: &mut LTbl) {
    let dflt_t = tget(dir_t, "defaultT").cloned().unwrap_or_default();
    for (full_name, v) in entries(dir_t, "fileT") {
        let default_t = if sget(&dflt_t, "value") == Some(full_name) { dflt_t.clone() } else { LTbl::new() };
        let default_a = tget(dir_t, "defaultA").cloned().unwrap_or_default();
        let mut e = LTbl::new();
        set(&mut e, "Version", false);
        set(&mut e, "canonical", "");
        for k in ["fn", "luaExt", "propT"] {
            if let Some(x) = v.get(&k.into()) {
                e.insert(k.into(), x.clone());
            }
        }
        set(&mut e, "mpath", mpath);
        set(&mut e, "pV", "M.*zfinal");
        set(&mut e, "wV", "M.*zfinal");
        let mut file_t = LTbl::new();
        set(&mut file_t, full_name, e);
        let mut node = LTbl::new();
        set(&mut node, "fileT", file_t);
        set(&mut node, "defaultT", default_t);
        set(&mut node, "defaultA", default_a);
        set(&mut node, "dirT", LTbl::new());
        set(t, full_name, node);
    }
    for (path, v) in entries(dir_t, "dirT") {
        let prefix = extract_full_name(mpath, path);
        if has(v, "defaultT") || !has(v, "dirT") || level == maxdepth {
            if has(v, "dirT") {
                *is_nvv = true;
            }
            let mut v = v.clone();
            add_pv(&prefix, &mut v, "", "");
            set(t, &prefix, v);
        } else {
            group_into_modules(is_nvv, level + 1, maxdepth, mpath, v, t);
        }
    }
}

/// l_build(self, maxdepthT, dirA)
fn build(is_nvv: &mut bool, maxdepth_t: &BTreeMap<String, i64>, dir_a: &[DirEntry]) -> Vec<MpathEntry> {
    dbg::start(&["ModuleA l_build()"]);
    let mut module_a = Vec::new();
    for d in dir_a {
        dbg::print(&["mpath: ", &d.mpath, "\n"]);
        let mut t = LTbl::new();
        let maxdepth = maxdepth_t.get(&d.mpath).copied().unwrap_or(-1);
        group_into_modules(is_nvv, 1, maxdepth, &d.mpath, &d.dir_t, &mut t);
        let broken_a = d.broken_a.as_ref().map(|b| crate::lval::array(b.iter().cloned().map(LVal::Tbl)));
        module_a.push(MpathEntry { mpath: d.mpath.clone(), t, broken_a });
    }
    dbg::fini("ModuleA l_build");
    module_a
}

/// l_check_depth(searchA, idx, fileT, dirT) -> found
fn check_depth(search_a: &[(String, Option<String>)], idx: usize, file_t: Option<&LTbl>, dir_t: Option<&LTbl>) -> bool {
    dbg::print(&["ModuleA l_check_depth: idx: ", &idx.to_string(), "\n"]);
    let Some(dir_t) = dir_t.filter(|d| idx >= 1 && !d.is_empty()) else { return true };
    let name = search_a[idx - 1].0.as_str();
    let empty = LTbl::new();
    let file_t = file_t.unwrap_or(&empty);
    let dot_alias = cosmic::value("LMOD_DOT_HIDDEN_LOAD_ALIAS").as_deref() == Some("yes") && !name.contains('/');

    // Lua looks up dirT.fileT/dirT.dirT here (keys of the dirT map, not of the entry).
    if dir_t.contains_key(&LKey::from(name)) {
        return check_depth(search_a, idx - 1, tget(dir_t, "fileT"), tget(dir_t, "dirT"));
    }
    if dot_alias {
        if let Some(vv) = tget(dir_t, &format!(".{name}")) {
            return check_depth(search_a, idx - 1, tget(vv, "fileT"), tget(vv, "dirT"));
        }
    }
    if file_t.contains_key(&LKey::from(name)) {
        return true;
    }
    if dot_alias && file_t.contains_key(&LKey::from(format!(".{name}"))) {
        return true;
    }
    let last = &name[name.len().saturating_sub(1)..];
    let extra = if find(last, "[-+_.=a-zA-Z]", 1, false).is_none() { "[-+_.=]" } else { "" };
    let key_patt = format!("{}{extra}.*", escape(name));
    file_t.keys().any(|k| matches!(k, LKey::Str(k) if find(k, &key_patt, 1, false).is_some()))
}

/// A moduleT node by position: moduleA[i].T[sn], optionally .dirT[key].
fn node<'a>(module_a: &'a [MpathEntry], sn: &str, (i, key): &(usize, Option<String>)) -> Option<&'a LTbl> {
    let v = tget(&module_a[*i].t, sn)?;
    match key {
        Some(k) => tget(tget(v, "dirT")?, k),
        None => Some(v),
    }
}

/// l_find_vA(name, moduleA) -> (sn, versionStr, indices i of moduleA[i].T[sn])
fn find_va(name: &str, module_a: &[MpathEntry]) -> Option<(String, Option<String>, Vec<usize>)> {
    dbg::start(&["ModuleA: l_find_vA(name:\"", name, "\", moduleA"]);
    // "intel/arm64/17" -> {"intel/arm64/17",false}, {"intel/arm64","17"}, {"intel","arm64/17"}
    let mut search_a: Vec<(String, Option<String>)> = vec![(name.to_string(), None)];
    let mut sn = name.to_string();
    while let Some(c) = lmatch(&sn, "(.*/).*", 1) {
        let s = c[0].as_str();
        sn = s[..s.len() - 1].to_string();
        search_a.push((sn.clone(), Some(name.get(sn.len() + 1..).unwrap_or("").to_string())));
    }

    let mut va = Vec::new();
    let mut version_str = None;
    for j in (1..=search_a.len()).rev() {
        sn = search_a[j - 1].0.clone();
        for (i, e) in module_a.iter().enumerate() {
            if let Some(v) = tget(&e.t, &sn) {
                version_str = search_a[j - 1].1.clone();
                if check_depth(&search_a, j - 1, tget(v, "fileT"), tget(v, "dirT")) {
                    va.push(i);
                }
            }
        }
        if !va.is_empty() {
            break;
        }
    }
    dbg::fini("l_find_vA");
    (!va.is_empty()).then_some((sn, version_str, va))
}

/// l_find_vB(sn, versionStr, vA) -> (fullStr, vB). A vB entry is
/// (moduleA index, key in its dirT); Lua only looks one level deep here.
fn find_vb(sn: &str, version_str: Option<&str>, va: &[usize], module_a: &[MpathEntry]) -> Vec<(usize, Option<String>)> {
    let mut vb = Vec::new();
    for &i in va {
        let vv = tget(&module_a[i].t, sn).expect("vA entry");
        let mut found: Option<String> = None;
        if let Some(version_str) = version_str {
            let mut jdx = 0;
            loop {
                let (v_str, done) = match version_str[jdx..].find('/') {
                    None => (version_str, true),
                    Some(p) => {
                        jdx += p + 1;
                        (&version_str[..jdx - 1], false)
                    }
                };
                let key = path_join(&[sn, v_str]);
                if tget(vv, "dirT").is_some_and(|d| d.contains_key(&LKey::from(key.as_str()))) {
                    found = Some(key);
                } else {
                    break;
                }
                if done {
                    break;
                }
            }
        }
        vb.push((i, found));
    }
    vb
}

/// l_search(name, moduleA)
fn search(name: &str, module_a: &[MpathEntry]) -> Option<(String, Option<String>, FileA)> {
    dbg::start(&["ModuleA l_search(\"", name, "\", moduleA)"]);
    let (sn, version_str, va) = find_va(name, module_a)?;
    let vb = find_vb(&sn, version_str.as_deref(), &va, module_a);
    let extended_default = cosmic::value("LMOD_EXTENDED_DEFAULT").unwrap_or_default();
    let mut file_a = Vec::new();
    for p in &vb {
        let mut block = Vec::new();
        if let Some(v) = node(module_a, &sn, p) {
            collect_file_a(&sn, version_str.as_deref(), &extended_default, v, &mut block);
        }
        file_a.push(block);
    }
    dbg::fini("ModuleA l_search");
    Some((sn, version_str, file_a))
}

/// l_checkforNV(T): no entry has a dirT.
fn check_for_nv(t: &LTbl) -> bool {
    t.values().all(|vv| !vv.as_tbl().is_some_and(|vv| has(vv, "dirT")))
}

/// l_build_from_spiderT(spiderT, brokenT) -> (moduleA, isNVV)
fn build_from_spider_t(spider_t: &LTbl, broken_t: Option<&LTbl>) -> (Vec<MpathEntry>, bool) {
    dbg::start(&["ModuleA l_build_from_spiderT(spiderT)"]);
    let mut is_nv = cosmic::value("LMOD_TMOD_FIND_FIRST").as_deref() == Some("no");
    let (mpath_a, _) = mt_mpath();
    let mut module_a = Vec::new();
    for mpath in &mpath_a {
        if !is_dir(mpath) {
            continue;
        }
        let broken_a = broken_t.filter(|b| !b.is_empty()).and_then(|b| tget(b, mpath)).cloned();
        if let Some(t) = tget(spider_t, mpath).filter(|t| !t.is_empty()) {
            dbg::print(&["found mpath: ", mpath, "in spiderT\n"]);
            module_a.push(MpathEntry { mpath: mpath.clone(), t: t.clone(), broken_a });
            if is_nv {
                is_nv = check_for_nv(t);
            }
        }
    }
    dbg::fini("ModuleA l_build_from_spiderT");
    (module_a, !is_nv)
}

impl ModuleA {
    /// ModuleA:singleton{spider_cache=..., reset=..., resetFlag=...}
    pub fn singleton(spider_cache: bool) -> Rc<RefCell<ModuleA>> {
        Self::singleton_reset(spider_cache, false, false)
    }
    /// ModuleA:singleton{reset=true, ...}
    pub fn singleton_reset(spider_cache: bool, reset: bool, reset_flag: bool) -> Rc<RefCell<ModuleA>> {
        dbg::start(&["ModuleA:singleton(t)"]);
        let mut reset_flag = reset_flag;
        let cur = S_MODULE_A.with(|s| s.borrow().clone());
        if reset || cur.is_some_and(|m| m.borrow().spider_built()) {
            dbg::print(&["Wiping out old value of s_moduleA\n"]);
            reset_flag = true;
            Self::clear(reset);
        }
        if let Some(m) = S_MODULE_A.with(|s| s.borrow().clone()) {
            dbg::fini("ModuleA:singleton");
            return m;
        }
        let (mpath_a, maxdepth_t) = mt_mpath();
        let tbls = if spider_cache { cache_build() } else { None };
        let spider_t = tbls.as_ref().map(|t| t.spider_t.borrow());
        let broken_t = tbls.as_ref().map(|t| t.broken_t.borrow());
        let mut m = ModuleA::new(&mpath_a, &maxdepth_t, &LTbl::new(), spider_t.as_deref(), broken_t.as_deref());
        drop((spider_t, broken_t));
        if reset_flag {
            m.set_spider_built(false);
        }
        let m = Rc::new(RefCell::new(m));
        S_MODULE_A.with(|s| *s.borrow_mut() = Some(m.clone()));
        dbg::fini("ModuleA:singleton");
        m
    }
    /// ModuleA:__clear(t)
    pub fn clear(testing: bool) {
        dbg::start(&["ModuleA:__clear()"]);
        S_MODULE_A.with(|s| *s.borrow_mut() = None);
        if testing {
            FrameStk::clear(true);
            Cache::clear();
        }
        crate::mt::MT::clear_mt(true);
        dbg::fini("ModuleA:__clear");
    }
    /// ModuleA:__new(mpathA, maxdepthT, moduleRCT, spiderT, brokenT).
    /// moduleRCT is unused (as in Lua).
    pub fn new(
        mpath_a: &[String],
        maxdepth_t: &BTreeMap<String, i64>,
        _module_rc_t: &LTbl,
        spider_t: Option<&LTbl>,
        broken_t: Option<&LTbl>,
    ) -> ModuleA {
        dbg::start(&["ModuleA:__new()"]);
        let mut is_nvv = cosmic::value("LMOD_TMOD_FIND_FIRST").as_deref() != Some("no");
        let (module_a, spider_built) = match spider_t.filter(|t| !t.is_empty()) {
            Some(spider_t) => {
                dbg::print(&["calling l_build_from_spiderT()\n"]);
                let (module_a, nvv) = build_from_spider_t(spider_t, broken_t);
                is_nvv = nvv;
                (module_a, true)
            }
            None => {
                dbg::print(&["calling DirTree:new()\n"]);
                let dir_tree = DirTree::new(mpath_a);
                (build(&mut is_nvv, maxdepth_t, dir_tree.dir_a()), false)
            }
        };
        dbg::fini("ModuleA:__new");
        ModuleA { module_a, is_nvv, spider_built, location_t: None, default_t: BTreeMap::new() }
    }
    /// ModuleA:applyWeights(fullNameDfltT): fullName -> weight char.
    pub fn apply_weights(&mut self, full_name_dflt_t: &LTbl) {
        dbg::start(&["ModuleA:applyWeights(fullNameDfltT)"]);
        for (k, weight) in full_name_dflt_t {
            let LKey::Str(full_name) = k else { continue };
            let weight = weight.to_lua_string();
            let Some((sn, full_str, va)) = find_va(full_name, &self.module_a) else { continue };
            let Some(full_str) = full_str else { continue };
            let key = path_join(&[&sn, &full_str]);
            for (i, dkey) in find_vb(&sn, Some(&full_str), &va, &self.module_a) {
                let Some(v) = tget_mut(&mut self.module_a[i].t, &sn) else { continue };
                let v = match &dkey {
                    Some(d) => tget_mut(v, "dirT").and_then(|x| tget_mut(x, d)),
                    None => Some(v),
                };
                let Some(vv) = v.and_then(|v| tget_mut(v, "fileT")).and_then(|f| tget_mut(f, &key)) else { continue };
                let wv = sget(vv, "wV").unwrap_or("").to_string();
                let new_wv = match wv.rfind('/') {
                    Some(p) => format!("{}{weight}{}", &wv[..=p], wv.get(p + 2..).unwrap_or("")),
                    None => format!("{weight}{}", tail(&wv)),
                };
                set(vv, "wV", new_wv);
            }
        }
        dbg::fini("ModuleA:applyWeights");
    }
    /// ModuleA:__find_all_defaults()
    pub fn find_all_defaults(&mut self) {
        dbg::start(&["ModuleA:__find_all_defaults()"]);
        struct Dflt {
            weight: String,
            full_name: String,
            fn_: String,
            count: i64,
        }
        let mrc = MRC::singleton();
        let show_hidden = MRC::show_hidden();
        let mut default_t: BTreeMap<String, Dflt> = BTreeMap::new();

        #[allow(clippy::too_many_arguments)]
        fn helper(
            default_t: &mut BTreeMap<String, Dflt>,
            mrc: &Rc<RefCell<MRC>>,
            show_hidden: bool,
            level: i64,
            is_nvv: bool,
            mpath: &str,
            sn: &str,
            v: &LTbl,
        ) {
            let (mut weight, mut count, keep_looking) = match default_t.get(sn) {
                Some(d) => (d.weight.clone(), d.count, !(level == 1 && is_nvv)),
                None => (" ".to_string(), 0, true),
            };
            if keep_looking && has(v, "fileT") {
                let mut found: Option<(String, String)> = None;
                for (full_name, vv) in entries(v, "fileT") {
                    let wv = mrc.borrow().find_wght_for_full_name(Some(full_name), sget(vv, "wV").unwrap_or(""));
                    let mod_t = ModT {
                        full_name: full_name.to_string(),
                        sn: sn.to_string(),
                        fn_: sget(vv, "fn").map(str::to_string),
                        mpath: sget(vv, "mpath").map(str::to_string),
                        visible_t: [("soft".to_string(), true)].into(),
                        ..Default::default()
                    };
                    let result_t = mrc.borrow().is_visible(&mod_t);
                    let vis = result_t.is_visible || is_marked(&wv);
                    dbg::print(&["l_find_all_defaults_helper: fullName: ", full_name, ", vis: ", &vis.to_string(), "\n"]);
                    // Hidden modules count when shown, but only visible (or marked) ones can be the default.
                    if show_hidden || vis {
                        count += result_t.count as i64;
                        if vis && wv > weight && (result_t.module_kind_t.kind != "hidden" || is_marked(&wv)) {
                            let ext = if vv.contains_key(&"luaExt".into()) { ".lua" } else { "" };
                            found = Some((full_name.to_string(), path_join(&[mpath, &format!("{full_name}{ext}")])));
                            weight = wv;
                        }
                    }
                }
                if let Some((full_name, fn_)) = found {
                    default_t.insert(sn.to_string(), Dflt { weight, full_name, fn_, count });
                }
                if let Some(d) = default_t.get_mut(sn) {
                    d.count = count;
                }
            }
            for (_, vv) in entries(v, "dirT") {
                helper(default_t, mrc, show_hidden, level + 1, is_nvv, mpath, sn, vv);
            }
        }

        for e in &self.module_a {
            for (sn, v) in &e.t {
                let (LKey::Str(sn), LVal::Tbl(v)) = (sn, v) else { continue };
                helper(&mut default_t, &mrc, show_hidden, 1, self.is_nvv, &e.mpath, sn, v);
            }
        }
        self.default_t = default_t
            .into_iter()
            .map(|(sn, d)| (d.fn_, DefaultEntry { sn, count: d.count, full_name: d.full_name, weight: d.weight }))
            .collect();
        dbg::fini("ModuleA:__find_all_defaults");
    }
    /// ModuleA:build_availA()
    pub fn build_avail_a(&self) -> Vec<AvailEntry> {
        dbg::start(&["ModuleA:build_availA()"]);
        let mrc = MRC::singleton();

        fn helper(mrc: &Rc<RefCell<MRC>>, sn: &str, v: &LTbl, a: &mut Vec<LTbl>) {
            for (full_name, vv) in entries(v, "fileT") {
                dbg::print(&["fullName: ", full_name, "\n"]);
                let mod_t = ModT {
                    full_name: full_name.to_string(),
                    sn: sn.to_string(),
                    fn_: sget(vv, "fn").map(str::to_string),
                    mpath: sget(vv, "mpath").map(str::to_string),
                    ..Default::default()
                };
                let result_t = mrc.borrow().is_visible(&mod_t);
                if !result_t.is_visible {
                    continue;
                }
                let mut e = LTbl::new();
                set(&mut e, "fullName", full_name);
                set(&mut e, "pV", path_join(&[sn, sget(vv, "pV").unwrap_or("")]));
                if let Some(f) = vv.get(&"fn".into()) {
                    e.insert("fn".into(), f.clone());
                }
                set(&mut e, "sn", sn);
                for k in ["propT", "provides"] {
                    if let Some(x) = vv.get(&k.into()) {
                        e.insert(k.into(), x.clone());
                    }
                }
                let mut kind_t = LTbl::new();
                set(&mut kind_t, "kind", result_t.module_kind_t.kind.as_str());
                if result_t.module_kind_t.hidden_loaded {
                    set(&mut kind_t, "hidden_loaded", true);
                }
                set(&mut e, "moduleKindT", kind_t);
                if let Some(f) = mrc.borrow().is_forbidden(&mod_t) {
                    let mut ft = LTbl::new();
                    set(&mut ft, "forbiddenState", f.forbidden_state);
                    for (k, x) in [("message", f.message), ("nearlymessage", f.nearlymessage), ("after", f.after)] {
                        if let Some(x) = x {
                            set(&mut ft, k, x);
                        }
                    }
                    set(&mut e, "forbiddenT", ft);
                }
                a.push(e);
            }
            for (_, vv) in entries(v, "dirT") {
                helper(mrc, sn, vv, a);
            }
        }

        let cmp: fn(&str, &str) -> bool =
            if cosmic::yes("LMOD_CASE_INDEPENDENT_SORTING") { case_independent_cmp } else { regular_cmp };
        let pv = |t: &LTbl| sget(t, "pV").unwrap_or("").to_string();
        let mut avail_a = Vec::new();
        for e in &self.module_a {
            let mut a = Vec::new();
            for (sn, v) in &e.t {
                let (LKey::Str(sn), LVal::Tbl(v)) = (sn, v) else { continue };
                helper(&mrc, sn, v, &mut a);
            }
            a.sort_by(|x, y| {
                let (x, y) = (pv(x), pv(y));
                if cmp(&x, &y) {
                    std::cmp::Ordering::Less
                } else if cmp(&y, &x) {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            });
            avail_a.push(AvailEntry { mpath: e.mpath.clone(), a });
        }
        dbg::fini("ModuleA:build_availA");
        avail_a
    }
    /// ModuleA:inherited_search(search_fullName, orig_fn): the next modulefile
    /// with the same fullName after orig_fn.
    pub fn inherited_search(&self, search_full_name: &str, orig_fn: &str) -> Option<String> {
        fn helper(search: &str, orig_fn: &str, count: &mut i32, v: &LTbl) -> Option<String> {
            if let Some(entry_t) = tget(v, "fileT").and_then(|f| tget(f, search)) {
                let efn = sget(entry_t, "fn").map(str::to_string);
                if *count == 0 {
                    if efn.as_deref() == Some(orig_fn) {
                        *count = 1;
                        return efn;
                    }
                } else if *count == 1 {
                    *count = 2;
                    return efn;
                }
                return None;
            }
            for (_, vv) in entries(v, "dirT") {
                let f = helper(search, orig_fn, count, vv);
                if f.is_some() {
                    return f;
                }
            }
            None
        }

        let mut count = 0;
        let mut fn_ = None;
        for e in &self.module_a {
            for v in e.t.values().filter_map(LVal::as_tbl) {
                fn_ = helper(search_full_name, orig_fn, &mut count, v);
                if count == 2 {
                    return fn_;
                }
            }
        }
        fn_
    }
    /// ModuleA:search(name): (sn, versionStr, fileA); None if not found.
    pub fn search(&mut self, name: &str) -> Option<(String, Option<String>, FileA)> {
        dbg::start(&["ModuleA:search(\"", name, "\")"]);
        let r = if self.is_nvv {
            search(name, &self.module_a)
        } else {
            let module_a = &self.module_a;
            self.location_t.get_or_insert_with(|| LocationT::new(module_a)).search(name)
        };
        dbg::fini("ModuleA:search");
        r
    }
    /// ModuleA:update{spider_cache=...}: rebuild moduleA for a new MODULEPATH,
    /// reusing the entries of mpaths seen before.
    pub fn update(&mut self, spider_cache: bool) {
        let var_t = FrameStk::singleton().borrow().var_t();
        let current_mpath = var_t
            .borrow()
            .get(crate::my_globals::MODULE_PATH)
            .and_then(|v| v.expand().0.as_str().map(str::to_string));
        self.update_mpath(spider_cache, current_mpath);
    }
    /// `update` with `varT[ModulePath]:expand()` given by the caller: a Var
    /// method that changes MODULEPATH holds the varT borrow.
    pub fn update_mpath(&mut self, spider_cache: bool, current_mpath: Option<String>) {
        dbg::start(&["ModuleA:update(spider_cache = ", &spider_cache.to_string(), ")"]);
        let mt = FrameStk::singleton().borrow().mt();
        let mpath_a = path2path_a(current_mpath.as_deref(), ":", true);
        let maxdepth_t = mt.borrow().max_depth_t().clone();

        let mut old_t: BTreeMap<String, LTbl> =
            std::mem::take(&mut self.module_a).into_iter().map(|e| (e.mpath, e.t)).collect();

        let mut module_a = Vec::new();
        for mpath in &mpath_a {
            if !is_dir(mpath) {
                continue;
            }
            if let Some(t) = old_t.remove(mpath) {
                module_a.push(MpathEntry { mpath: mpath.clone(), t, broken_a: None });
                continue;
            }
            let tbls = if spider_cache { cache_build() } else { None };
            let spider_t = tbls.as_ref().map(|t| t.spider_t.borrow().clone()).unwrap_or_default();
            let one = std::slice::from_ref(mpath);
            let mut ma_obj = ModuleA::new(one, &maxdepth_t, &LTbl::new(), Some(&spider_t), None);
            let mut idx = ma_obj.module_a.iter().position(|e| &e.mpath == mpath);
            if idx.is_none() && !spider_t.is_empty() {
                // The mpath is not in the cache (MODULEPATH changed after it was built): walk it.
                dbg::print(&["mpath not in cache, rebuilding: ", mpath, "\n"]);
                // Lua indexes the first (cache) moduleA with this idx; we use the rebuilt one.
                ma_obj = ModuleA::new(one, &maxdepth_t, &LTbl::new(), Some(&LTbl::new()), None);
                idx = ma_obj.module_a.iter().position(|e| &e.mpath == mpath);
            }
            let Some(idx) = idx else {
                let spider_used = if spider_t.is_empty() { "no" } else { "yes" };
                let err_msg = format!(
                    "Did not find mpath '{mpath}' in moduleA data (spider_cache={spider_used}). This may indicate a filesystem issue or invalid MODULEPATH entry."
                );
                let msg = crate::tools::i18n::msg_args(&[("msg", "e_Unable_2_Load".into()), ("name", err_msg.into())]);
                crate::main_control::mcp().error(&msg);
                continue;
            };
            let e = ma_obj.module_a.swap_remove(idx);
            module_a.push(MpathEntry { mpath: e.mpath, t: e.t, broken_a: None });
            // must transfer isNVV state over from new mpath entry.
            if !self.is_nvv {
                self.is_nvv = ma_obj.is_nvv;
            }
        }
        self.default_t.clear();
        self.location_t = None;
        self.module_a = module_a;
        mt.borrow_mut().update_mpath_a(mpath_a);
        dbg::fini("ModuleA:update");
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
        if self.is_nvv {
            return LTbl::new();
        }
        let module_a = &self.module_a;
        self.location_t.get_or_insert_with(|| LocationT::new(module_a)).location_t().clone()
    }
    /// ModuleA:defaultT()
    pub fn default_t(&mut self) -> &BTreeMap<String, DefaultEntry> {
        if cosmic::value("LMOD_EXACT_MATCH").as_deref() != Some("yes") && self.default_t.is_empty() {
            self.find_all_defaults();
        }
        &self.default_t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::serialize_tbl::{serialize_tbl, Opts};

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

    fn lua_dump(mpath: &str, names: &[&str]) -> Option<String> {
        let out = std::process::Command::new("lua")
            .arg("rmod/tests_lua/dump_module_tree.lua")
            .arg(mpath)
            .args(names)
            .current_dir(ROOT)
            .output()
            .ok()?;
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn tbl(kv: Vec<(&str, Option<LVal>)>) -> LVal {
        LVal::Tbl(kv.into_iter().filter_map(|(k, v)| Some((LKey::from(k), v?))).collect())
    }

    fn rust_dump(mpath: &str, names: &[&str]) -> String {
        crate::my_globals::init_cosmic();
        let o = |name: &str, v: LVal| {
            serialize_tbl(&Opts { name: Some(name.into()), indent: Some(String::new()), ..Default::default() }, &v)
        };
        let mpath_a = path2path_a(Some(mpath), ":", true);
        let dir_tree = DirTree::new(&mpath_a);
        let dir_a = dir_tree.dir_a().iter().map(|d| {
            tbl(vec![
                ("mpath", Some(d.mpath.as_str().into())),
                ("dirT", Some(d.dir_t.clone().into())),
                ("brokenA", d.broken_a.clone().map(|b| crate::lval::array(b.into_iter().map(LVal::Tbl)).into())),
            ])
        });
        let mut s = o("dirA", crate::lval::array(dir_a).into());
        let mut ma = ModuleA::new(&mpath_a, &BTreeMap::new(), &LTbl::new(), None, None);
        let module_a = ma.module_a().iter().map(|e| {
            tbl(vec![
                ("mpath", Some(e.mpath.as_str().into())),
                ("T", Some(e.t.clone().into())),
                ("brokenA", e.broken_a.clone().map(LVal::Tbl)),
            ])
        });
        s += &o("moduleA", crate::lval::array(module_a).into());
        s += &o("isNVV", ma.is_nvv().into());
        s += &o("locationT", LocationT::new(ma.module_a()).location_t().clone().into());
        for name in names {
            let r = ma.search(name).map(|(sn, version_str, file_a)| {
                let file_a = file_a.into_iter().map(|mut b| {
                    b.sort_by(|x, y| x.full_name.cmp(&y.full_name));
                    LVal::Tbl(crate::lval::array(b.into_iter().map(|f| {
                        tbl(vec![
                            ("sn", Some(f.sn.into())),
                            ("fullName", Some(f.full_name.into())),
                            // Lua extractVersion gives false for a meta module.
                            ("version", Some(if f.version.is_empty() { false.into() } else { f.version.into() })),
                            ("fn", Some(f.fn_.into())),
                            ("wV", Some(f.w_v.into())),
                            ("pV", Some(f.p_v.into())),
                            ("mpath", Some(f.mpath.into())),
                            ("dotHiddenCanonVs", f.dot_hidden_canon_vs.map(LVal::Str)),
                        ])
                    })))
                });
                tbl(vec![
                    ("sn", Some(sn.into())),
                    ("versionStr", Some(version_str.map(LVal::Str).unwrap_or(LVal::Bool(false)))),
                    ("fileA", Some(crate::lval::array(file_a).into())),
                ])
            });
            s += &o("search", r.unwrap_or(LVal::Tbl(LTbl::new())));
        }
        s
    }

    /// DirTree, ModuleA, LocationT and search compared with Lua Lmod on rt trees.
    #[test]
    #[ignore = "needs the WP2/WP7 bodies (MRC, mrc_load, utils, fileOps, parseVersion, collectFileA); run with --ignored after the merge"]
    fn module_tree_matches_lua() {
        let cases: &[(&str, &[&str])] = &[
            ("rt/nvv/mf6", &["vasp", "vasp/6.4.3", "vasp/6.4.3/normal", "nothere"]),
            ("rt/nvv/mf8", &["qiime"]),
            ("rt/funny_files/mf", &[]),
            ("rt/dot_hidden/mf", &["itk"]),
            ("rt/cached_loads/mf2", &["toolchain", "templates/compiler", "gcc"]),
            (
                "rt/conflict/mf:rt/dot_hidden/mf_api:rt/dot_hidden/mf_dup:rt/always/mf",
                &["a", "d", "d/1.0", "itk", "itk/1.2", "hello/2.0", "x/y/z"],
            ),
            ("rt/nvv/mf6:rt/funny_files/mf:rt/nvv/mf8", &["a/3.1", "qiime"]),
            // .version / .modulerc trees (need MRC + mrc_load)
            ("rt/nvv/mf", &["vasp", "vasp/5.4.1"]),
            ("rt/lnk_same_dir/mf", &["a", "b", "c/8.2", "git"]),
            ("rt/extended_dflt/mf/Core", &["gcc", "gcc/7"]),
            ("rt/ck_mtree_syntax/mf", &["A"]),
        ];
        for (mpath, names) in cases {
            let mpath = mpath.split(':').map(|p| format!("{ROOT}/{p}")).collect::<Vec<_>>().join(":");
            let mpath = crate::tools::file_ops::path_regularize(&mpath, false);
            let Some(want) = lua_dump(&mpath, names) else { return };
            assert_eq!(rust_dump(&mpath, names), want, "mpath {mpath}");
        }
    }
}
