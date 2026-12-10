//! Port of src/MName.lua.
//!
//! User-facing module name, resolved lazily (l_lazyEval) on the first call
//! of sn()/fn()/version()/... That is why those getters take `&mut self`.
//!
//! The Lua subclasses MN_Exact/MN_Match/MN_Latest/MN_Between only change
//! `steps()`, `show()` and `prereq()`. Rust keeps one struct with an
//! `MnKind` tag; the methods dispatch to the mn_* modules with a `match`.
//! (A trait would need `Box<dyn>` in MT/FrameStk and buys nothing here.)

use crate::module_a::FileA;
use crate::mrc::{ForbiddenT, ModuleKindT};
use crate::mt::MT;
use crate::lval::LTbl;
use crate::collection_file_a::FileEntry;
use crate::frame_stk::FrameStk;
use crate::module_a::ModuleA;
use crate::mrc::{ModT, MRC};
use crate::parse_version::parse_version;
use crate::tools::{cosmic, dbg, lua_pattern};
use crate::utils::{build_full_name, extract_version, is_marked, version_prefix_match};
use std::collections::BTreeMap;


/// Which MN_* "class" this MName is (s_findT[action]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MnKind {
    Exact,
    Match,
    Latest,
    /// between, atleast, atmost
    Between,
}

/// One of `s_rangeFuncT`: `<=` or `<`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeOp {
    Le,
    Lt,
}

/// Table argument of MName:new("entryT"|"inherit", t) and MT mnameA entries.
#[derive(Debug, Clone, Default)]
pub struct EntryT {
    pub sn: String,
    pub fn_: String,
    pub version: Option<String>,
    pub user_name: String,
    pub wv: Option<String>,
}

/// A successful step result (`found == true` return values of find_*).
#[derive(Debug, Clone, Default)]
pub struct StepHit {
    pub fn_: String,
    pub version: Option<String>,
    pub wv: Option<String>,
    pub module_kind_t: ModuleKindT,
    pub mpath: Option<String>,
}

/// A search step (MName.find_exact_match, find_latest, ...).
pub type Step = fn(&mut MName, &mut FileA) -> Option<StepHit>;

/// MName:get_version_description(): {kind = "between"|"fixed"|"bool", value}.
#[derive(Debug, Clone, PartialEq)]
pub enum VersionDescription {
    Between(Option<String>, Option<String>),
    Fixed(String),
    Bool,
}

/// An element of the argT that MName:buildA takes: a name or an MName
/// built by between()/latest()/atleast()/atmost().
#[derive(Debug, Clone)]
pub enum MNameArg {
    Name(String),
    MName(MName),
}

#[derive(Debug, Clone)]
pub struct MName {
    pub(crate) kind: MnKind,
    pub(crate) action: String,          // __action
    pub(crate) s_type: String,          // __sType: "load"|"mt"|"entryT"|"inherit"
    pub(crate) evaluated: bool,         // __evaluated
    pub(crate) is_orig: Option<String>, // __isOrig
    pub(crate) ie_orig: Option<String>, // __ieOrig
    pub(crate) is: Option<String>,      // __is
    pub(crate) ie: Option<String>,      // __ie
    pub(crate) have_range: bool,        // __have_range
    pub(crate) range: [String; 2],      // __range (parsed versions)
    pub(crate) range_fn_a: [RangeOp; 2], // __range_fnA
    pub(crate) show_range: [Option<String>; 2], // __show_range
    pub(crate) user_name: String,       // __userName
    pub(crate) orig_user_name: Option<String>, // __origUserName
    pub(crate) sn: Option<String>,      // __sn
    /// __sn is false (sn found, no version matched), not nil (no such sn).
    pub(crate) sn_false: bool,
    pub(crate) version: Option<String>, // __version
    pub(crate) fn_: Option<String>,     // __fn
    pub(crate) version_str: Option<String>, // __versionStr
    pub(crate) logical_version_for_user_name: Option<String>,
    pub(crate) dot_hidden_alias_load: bool,
    pub(crate) depends_on: bool,        // __dependsOn
    pub(crate) module_kind_t: Option<ModuleKindT>,
    pub(crate) forbidden_t: Option<ForbiddenT>,
    pub(crate) ref_count: Option<i64>,
    pub(crate) depends_on_any_a: Option<Vec<String>>,
    pub(crate) wv: Option<String>,      // __wV
    pub(crate) stack_depth: Option<i64>,
    pub(crate) mpath: Option<String>,
    pub(crate) full_name: Option<String>, // __fullName (inherit only)
    pub(crate) inherit_t: Option<EntryT>, // __t (inherit only)
}

/// build_fullName(sn, version) for a possibly missing sn.
fn full(sn: Option<&str>, version: Option<&str>) -> Option<String> {
    sn.map(|s| build_full_name(s, version))
}

/// FileEntry keeps a nil version (meta module) as "".
fn entry_version(e: &FileEntry) -> Option<String> {
    Some(e.version.clone()).filter(|v| !v.is_empty())
}

fn visible_t(kinds: &[&str]) -> BTreeMap<String, bool> {
    kinds.iter().map(|k| (k.to_string(), true)).collect()
}

fn entry_mod_t(e: &FileEntry, kinds: &[&str]) -> ModT {
    ModT {
        full_name: e.full_name.clone(),
        sn: e.sn.clone(),
        fn_: Some(e.fn_.clone()),
        mpath: Some(e.mpath.clone()),
        mpath_a: None,
        visible_t: visible_t(kinds),
    }
}

/// s_rangeFuncT[op].func(a, b)
fn range_fn(op: RangeOp, a: &str, b: &str) -> bool {
    match op {
        RangeOp::Le => a <= b,
        RangeOp::Lt => a < b,
    }
}

/// `^([^/]+)/(.*)$`
fn split_sn_version(s: &str) -> Option<(&str, &str)> {
    s.split_once('/').filter(|(a, _)| !a.is_empty())
}

/// mt status of `sn` is "active" or "pending".
fn sn_status(mt: &MT, sn: Option<&str>) -> bool {
    matches!(sn.and_then(|s| mt.status(s)).as_deref(), Some("active") | Some("pending"))
}

fn frame_mt() -> std::rc::Rc<std::cell::RefCell<MT>> {
    FrameStk::singleton().borrow().mt()
}

impl MName {
    /// The fields MName:new sets for every sType.
    fn base(s_type: &str, action: Option<&str>, is: Option<&str>, ie: Option<&str>) -> MName {
        let exact_match = cosmic::value("LMOD_EXACT_MATCH");
        let default_action = if exact_match.as_deref() == Some("yes") { "exact" } else { "match" };
        let action = match action {
            Some(a) => a.to_string(),
            None => if crate::options::master_tbl().borrow().latest { "latest" } else { default_action }.to_string(),
        };
        let kind = match action.as_str() {
            "exact" => MnKind::Exact,
            "match" => MnKind::Match,
            "latest" => MnKind::Latest,
            "between" | "atleast" | "atmost" => MnKind::Between,
            a => panic!("MName:new: unknown action: {a}"),
        };
        let mut range_fn_a = [RangeOp::Le, RangeOp::Le];
        let mut is_s = is.map(str::to_string);
        let mut ie_s = ie.map(str::to_string);
        if let Some(v) = is {
            if v.starts_with('<') || v.ends_with('<') {
                range_fn_a[0] = RangeOp::Lt;
                is_s = Some(v.replace('<', ""));
            } else if v.starts_with('>') || v.ends_with('>') {
                range_fn_a[0] = RangeOp::Lt;
                is_s = Some(v.replace('>', ""));
            }
        }
        if let Some(v) = ie {
            if v.starts_with('<') || v.ends_with('<') {
                range_fn_a[1] = RangeOp::Lt;
                ie_s = Some(v.replace('<', ""));
            }
        }
        let range = [
            is_s.as_deref().map_or(" ".to_string(), parse_version),
            ie_s.as_deref().map_or("~".to_string(), parse_version),
        ];
        MName {
            kind,
            action,
            s_type: s_type.to_string(),
            evaluated: false,
            is_orig: is.map(str::to_string),
            ie_orig: ie.map(str::to_string),
            have_range: is_s.is_some() || ie_s.is_some(),
            is: is_s,
            ie: ie_s,
            range,
            range_fn_a,
            show_range: [is.map(str::to_string), ie.map(str::to_string)],
            user_name: String::new(),
            orig_user_name: None,
            sn: None,
            sn_false: false,
            version: None,
            fn_: None,
            version_str: None,
            logical_version_for_user_name: None,
            dot_hidden_alias_load: false,
            depends_on: false,
            module_kind_t: None,
            forbidden_t: None,
            ref_count: None,
            depends_on_any_a: None,
            wv: None,
            stack_depth: None,
            mpath: None,
            full_name: None,
            inherit_t: None,
        }
    }
    /// MName:new(sType, name, action, is, ie) for sType "load" or "mt".
    pub fn new(s_type: &str, name: &str, action: Option<&str>, is: Option<&str>, ie: Option<&str>) -> MName {
        if dbg::active() {
            dbg::start(&["MName:new(", s_type, ", name: ", name, ", action: ", action.unwrap_or("false"), ")"]);
        }
        let mut o = Self::base(s_type, action, is, ie);
        // remove any trailing '/'s and any trailing .lua$
        o.user_name = lua_pattern::gsub(&lua_pattern::gsub(&crate::tools::string_utils::trim(name), "/+$", ""), "%.lua$", "");
        dbg::fini("MName:new");
        o
    }
    /// MName:new("entryT"|"inherit", t)
    pub fn new_from_entry(s_type: &str, t: EntryT) -> MName {
        if dbg::active() {
            dbg::start(&["MName:new(", s_type, ", name: ", &t.user_name, ", action: false)"]);
        }
        let mut o = Self::base(s_type, None, None, None);
        if s_type == "entryT" {
            o.sn = Some(t.sn);
            o.version = t.version;
            o.user_name = t.user_name;
            o.fn_ = Some(t.fn_);
            o.evaluated = true;
        } else {
            o.full_name = Some(build_full_name(&t.sn, t.version.as_deref()));
            o.inherit_t = Some(t);
        }
        dbg::fini("MName:new");
        o
    }
    /// MName:buildA(sType, argT)
    pub fn build_a(s_type: &str, arg_a: Vec<MNameArg>) -> Vec<MName> {
        arg_a
            .into_iter()
            .map(|v| match v {
                MNameArg::Name(s) => MName::new(s_type, &crate::tools::string_utils::trim(&s), None, None, None),
                // l_overRide_sType(v, sType)
                MNameArg::MName(mut m) => {
                    m.s_type = s_type.to_string();
                    m
                }
            })
            .collect()
    }
    /// MName:className() (my_name of the MN_* class).
    pub fn class_name(&self) -> &'static str {
        match self.kind {
            MnKind::Exact => crate::mn_exact::MY_NAME,
            MnKind::Match => crate::mn_match::MY_NAME,
            MnKind::Latest => crate::mn_latest::MY_NAME,
            MnKind::Between => crate::mn_between::MY_NAME,
        }
    }
    /// self:steps() of the MN_* class.
    pub fn steps(&self) -> &'static [Step] {
        match self.kind {
            MnKind::Exact => crate::mn_exact::steps(),
            MnKind::Match => crate::mn_match::steps(),
            MnKind::Latest => crate::mn_latest::steps(),
            MnKind::Between => crate::mn_between::steps(),
        }
    }

    /// The step loops of l_lazyEval. `first` is the main search (it resets
    /// the dot-hidden state and prefers the logical version for userName).
    fn run_steps(&mut self, file_a: &mut FileA, first: bool) -> Option<StepHit> {
        for step in self.steps() {
            if first {
                self.logical_version_for_user_name = None;
                self.dot_hidden_alias_load = false;
            }
            if let Some(hit) = step(self, file_a) {
                self.fn_ = Some(hit.fn_.clone());
                self.version = hit.version.clone();
                self.wv = hit.wv.clone();
                self.module_kind_t = Some(hit.module_kind_t.clone());
                self.mpath = hit.mpath.clone();
                if self.action == "latest" || self.sn.as_deref() != Some(self.user_name.as_str()) {
                    // Prefer the matched entry's version for userName so extended
                    // defaults and NVV paths expand (e.g. gcc/11 -> gcc/11.4).
                    let uv = if first {
                        self.logical_version_for_user_name.clone().or_else(|| hit.version.clone()).or_else(|| self.version_str.clone())
                    } else {
                        hit.version.clone()
                    };
                    self.user_name = build_full_name(self.sn.as_deref().unwrap_or(""), uv.as_deref());
                }
                return Some(hit);
            }
        }
        None
    }

    /// l_apply_virtual_display(self, origUserName, mrc)
    fn apply_virtual_display(&mut self, orig_user_name: &str, mrc: &MRC) {
        if self.module_kind_t.as_ref().map(|t| t.kind.as_str()) != Some("hidden") {
            return;
        }
        if let Some(o) = &self.orig_user_name {
            if let Some((osn, over)) = split_sn_version(o) {
                if Some(osn) == self.sn.as_deref() {
                    self.version = Some(over.to_string());
                }
            }
            return;
        }
        let Some(mpath) = self.mpath.clone() else { return };
        if Some(orig_user_name) != self.sn.as_deref() {
            return;
        }
        for (virtual_name, _) in mrc.pairs_for_mrc_virtual_at_mpath(&mpath) {
            if lua_pattern::find(&virtual_name, &format!("^{orig_user_name}/"), 1, false).is_some() {
                let wv = mrc.find_wght_for_full_name(Some(&virtual_name), " ");
                if is_marked(&wv) {
                    if let Some((osn, over)) = split_sn_version(&virtual_name) {
                        if Some(osn) == self.sn.as_deref() {
                            self.version = Some(over.to_string());
                        }
                    }
                    self.orig_user_name = Some(virtual_name);
                    break;
                }
            }
        }
    }

    /// l_lazyEval(self)
    fn lazy_eval(&mut self) {
        dbg::start(&["l_lazyEval(", &self.user_name, ")"]);
        self.evaluated = true;
        self.sn_false = false;
        if self.s_type == "mt" {
            let mt = frame_mt();
            let mt = mt.borrow();
            if let Some(sn) = mt.lookup_w_user_name(&self.user_name) {
                self.fn_ = mt.fn_(&sn);
                self.version = mt.version(&sn);
                self.stack_depth = mt.stack_depth(&sn);
                self.wv = mt.wv(&sn);
                self.ref_count = mt.get_ref_count(&sn);
                self.depends_on_any_a = mt.get_depends_on_any_a(&sn);
                self.sn = Some(sn);
            }
            dbg::fini("l_lazyEval via mt");
            return;
        }

        let cached_loads = cosmic::value("LMOD_CACHED_LOADS");
        let module_a = ModuleA::singleton(cached_loads.as_deref() != Some("no"));
        if self.s_type == "inherit" {
            let t = self.inherit_t.clone().unwrap_or_default();
            let found = module_a.borrow().inherited_search(self.full_name.as_deref().unwrap_or(""), &t.fn_);
            if let Some(f) = found {
                self.fn_ = Some(f);
                self.user_name = build_full_name(&t.sn, t.version.as_deref());
                self.sn = Some(t.sn);
                self.version = t.version;
                self.wv = t.wv;
            }
            dbg::fini("l_lazyEval via inherit");
            return;
        }

        assert!(self.s_type == "load", "unknown sType: {}", self.s_type);
        // The ModuleA borrow ends before any step runs (steps may run hook Lua).
        let search = |name: &str| match module_a.borrow_mut().search(name) {
            Some((sn, v, f)) => (Some(sn), v, f),
            None => (None, None, FileA::new()),
        };
        let mrc = MRC::singleton();
        let frame_stk = FrameStk::singleton();
        let mpath_a = frame_stk.borrow().mt().borrow().module_path_a().to_vec();
        let orig_user_name = self.user_name.clone();
        let user_name = mrc.borrow().resolve(&mpath_a, &orig_user_name);
        let (sn, version_str, mut file_a) = search(&user_name);
        if dbg::active() {
            dbg::print(&["l_lazyEval: orig: ", &orig_user_name, ", userName: ", &user_name, ", sn: ", sn.as_deref().unwrap_or("nil"), ", versionStr: ", version_str.as_deref().unwrap_or("nil"), "\n"]);
        }
        mrc.borrow().apply_weights(sn.as_deref(), &mut file_a);
        if orig_user_name != user_name {
            self.orig_user_name = Some(orig_user_name.clone());
        }
        self.user_name = user_name;
        self.sn = sn.clone();
        self.version_str = version_str.clone();
        if self.stack_depth.is_none() {
            self.stack_depth = Some(frame_stk.borrow().stack_depth());
        }
        let Some(sn) = sn else {
            dbg::fini("l_lazyEval via no sn");
            return;
        };

        let mut hit = self.run_steps(&mut file_a, true);
        if hit.is_none() && orig_user_name == sn && version_str.as_deref().is_none_or(str::is_empty) {
            let virtual_name = l_find_highest_virtual(&mrc.borrow(), &mpath_a, &sn);
            if let Some(virtual_name) = virtual_name {
                self.orig_user_name = Some(virtual_name.clone());
                let user_name = mrc.borrow().resolve(&mpath_a, &virtual_name);
                let (sn2, version_str2, mut file_a2) = search(&user_name);
                mrc.borrow().apply_weights(sn2.as_deref(), &mut file_a2);
                self.user_name = user_name;
                self.version_str = version_str2;
                hit = self.run_steps(&mut file_a2, false);
            }
        }

        // If found then check to see if this MName object is forbidden
        if let Some(hit) = hit {
            let mod_t = ModT {
                full_name: build_full_name(&sn, hit.version.as_deref()),
                sn: sn.clone(),
                fn_: self.fn_.clone(),
                mpath: self.mpath.clone(),
                ..Default::default()
            };
            let mrc = mrc.borrow();
            self.forbidden_t = mrc.is_forbidden(&mod_t);
            self.apply_virtual_display(&orig_user_name, &mrc);
        } else {
            dbg::print(&["clearing __sn etc\n"]);
            self.sn = None;
            self.sn_false = true;
            self.version = None;
            self.fn_ = None;
            self.wv = None;
        }
        dbg::fini("l_lazyEval");
    }
    /// MName:valid(): the fn if found.
    pub fn valid(&mut self) -> Option<String> {
        if !self.evaluated {
            self.lazy_eval();
        }
        self.fn_.clone()
    }
    /// MName:moduleKindT(): None for normal modules.
    pub fn module_kind_t(&self) -> Option<ModuleKindT> {
        self.module_kind_t.clone().filter(|t| t.kind != "normal")
    }
    /// MName:isVisible()
    pub fn is_visible(&self) -> bool {
        self.module_kind_t.as_ref().map_or(true, |t| t.kind == "normal")
    }
    /// MName:userName()
    pub fn user_name(&self) -> String {
        self.user_name.clone()
    }
    /// MName:origUserName()
    pub fn orig_user_name(&self) -> Option<String> {
        self.orig_user_name.clone()
    }
    /// MName:sn(): re-evaluates while sn is not found (like Lmod).
    pub fn sn(&mut self) -> Option<String> {
        if self.sn.is_none() {
            dbg::start(&["Mname:sn()"]);
            self.lazy_eval();
            dbg::fini("Mname:sn");
        }
        self.sn.clone()
    }
    /// MName:fn()
    pub fn fn_(&mut self) -> Option<String> {
        self.valid()
    }
    /// MName:version()
    pub fn version(&mut self) -> Option<String> {
        if !self.evaluated {
            self.lazy_eval();
        }
        self.version.clone()
    }
    /// MName:wV()
    pub fn wv(&mut self) -> Option<String> {
        if !self.evaluated {
            self.lazy_eval();
        }
        self.wv.clone()
    }
    /// MName:stackDepth()
    pub fn stack_depth(&mut self) -> i64 {
        if !self.evaluated {
            self.lazy_eval();
        }
        self.stack_depth.unwrap_or(0)
    }
    /// MName:setStackDepth(depth)
    pub fn set_stack_depth(&mut self, depth: i64) {
        self.stack_depth = Some(depth);
    }
    /// MName:set_ref_count(count)
    pub fn set_ref_count(&mut self, count: Option<i64>) {
        self.ref_count = count;
    }
    /// MName:set_depends_on_anyA(depends_on_anyA)
    pub fn set_depends_on_any_a(&mut self, a: Option<Vec<String>>) {
        self.depends_on_any_a = a;
    }
    /// MName:get_depends_on_anyA()
    pub fn get_depends_on_any_a(&mut self) -> Option<Vec<String>> {
        if !self.evaluated {
            self.lazy_eval();
        }
        self.depends_on_any_a.clone()
    }
    /// MName:ref_count()
    pub fn ref_count(&mut self) -> Option<i64> {
        if !self.evaluated {
            self.lazy_eval();
        }
        self.ref_count
    }
    /// MName:fullName()
    pub fn full_name(&mut self) -> Option<String> {
        if !self.evaluated {
            self.lazy_eval();
            self.fn_.as_ref()?;
        }
        full(self.sn.as_deref(), self.version.as_deref())
    }
    /// MName:dotHiddenAliasLoad()
    pub fn dot_hidden_alias_load(&mut self) -> bool {
        if !self.evaluated {
            self.lazy_eval();
        }
        self.dot_hidden_alias_load
    }

    /// l_find_exact_match(self, must_have_version, fileA)
    fn l_find_exact_match(&mut self, must_have_version: bool, file_a: &mut FileA) -> Option<StepHit> {
        dbg::start(&["MName l_find_exact_match(must_have_version:,", if must_have_version { "true" } else { "false" }, ",fileA)"]);
        let version_str = self.version_str.clone();
        if must_have_version && version_str.is_none() {
            dbg::fini("MName l_find_exact_match");
            return None;
        }
        let mrc = MRC::singleton();
        let mrc = mrc.borrow();
        let mut p_v = " ".to_string();
        let mut hit = None;
        'outer: for block_a in file_a.iter() {
            for entry in block_a {
                if entry_version(entry) == version_str && entry.p_v > p_v {
                    let result_t = mrc.is_visible(&entry_mod_t(entry, &["soft", "hidden"]));
                    if result_t.is_visible {
                        p_v = entry.p_v.clone();
                        let version = match &entry.dot_hidden_canon_vs {
                            Some(canon) => {
                                self.logical_version_for_user_name = entry_version(entry);
                                self.dot_hidden_alias_load = true;
                                Some(canon.clone())
                            }
                            None => {
                                self.logical_version_for_user_name = None;
                                self.dot_hidden_alias_load = false;
                                entry_version(entry)
                            }
                        };
                        hit = Some(StepHit { fn_: entry.fn_.clone(), version, wv: Some(entry.w_v.clone()), module_kind_t: result_t.module_kind_t, mpath: Some(entry.mpath.clone()) });
                        self.range = [p_v.clone(), p_v.clone()];
                        break 'outer;
                    }
                }
            }
        }
        dbg::fini("MName l_find_exact_match");
        hit
    }

    /// MName.find_exact_match (step)
    pub fn find_exact_match(&mut self, file_a: &mut FileA) -> Option<StepHit> {
        self.l_find_exact_match(true, file_a)
    }
    /// MName.find_exact_match_meta_module (step): modules without versions.
    pub fn find_exact_match_meta_module(&mut self, file_a: &mut FileA) -> Option<StepHit> {
        self.l_find_exact_match(false, file_a)
    }

    /// l_find_highest_by_key(self, key, fileA); key is "pV" or "wV".
    fn l_find_highest_by_key(&mut self, key: &str, file_a: &mut FileA) -> Option<StepHit> {
        dbg::start(&["MName: l_find_highest_by_key(key:\"", key, "\",fileA)"]);
        let by = |e: &FileEntry| if key == "pV" { e.p_v.clone() } else { e.w_v.clone() };
        let mrc = MRC::singleton();
        let mrc = mrc.borrow();
        let version_str = self.version_str.clone();
        let mut found: Option<(FileEntry, ModuleKindT)> = None;
        for block_a in file_a.iter_mut() {
            block_a.sort_by(|a, b| by(b).cmp(&by(a)));
            for entry in block_a.iter() {
                let result_t = mrc.is_visible(&entry_mod_t(entry, &["soft"]));
                if is_marked(&by(entry)) || result_t.is_visible {
                    found = Some((entry.clone(), result_t.module_kind_t));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((entry, module_kind_t)) = found else {
            dbg::fini("MName: l_find_highest_by_key");
            return None;
        };
        self.range = [entry.p_v.clone(), entry.p_v.clone()];
        let version = entry_version(&entry);
        if let Some(vs) = version_str.as_deref().filter(|v| !v.is_empty() && *v != "default") {
            // version:find(versionStr:escape()) is a plain substring search.
            if !version.as_deref().is_some_and(|v| v == vs || v.contains(vs)) {
                dbg::fini("MName: l_find_highest_by_key");
                return None;
            }
        }
        dbg::fini("MName: l_find_highest_by_key");
        Some(StepHit { fn_: entry.fn_, version, wv: Some(entry.w_v), module_kind_t, mpath: Some(entry.mpath) })
    }
    /// MName.find_highest (step): highest by weight wV.
    pub fn find_highest(&mut self, file_a: &mut FileA) -> Option<StepHit> {
        self.l_find_highest_by_key("wV", file_a)
    }
    /// MName.find_latest (step): highest by version pV.
    pub fn find_latest(&mut self, file_a: &mut FileA) -> Option<StepHit> {
        self.l_find_highest_by_key("pV", file_a)
    }
    /// MName.find_between (step)
    pub fn find_between(&mut self, file_a: &mut FileA) -> Option<StepHit> {
        let block_a = file_a.get_mut(0)?;
        block_a.sort_by(|x, y| y.w_v.cmp(&x.w_v));
        let mrc = MRC::singleton();
        let mrc = mrc.borrow();
        let [lower, upper] = self.range.clone();
        for entry in block_a.iter() {
            if range_fn(self.range_fn_a[0], &lower, &entry.p_v) && range_fn(self.range_fn_a[1], &entry.p_v, &upper) {
                let result_t = mrc.is_visible(&entry_mod_t(entry, &["soft"]));
                if is_marked(&entry.w_v) || result_t.is_visible {
                    let version = entry_version(entry);
                    self.user_name = build_full_name(self.sn.as_deref().unwrap_or(""), version.as_deref());
                    return Some(StepHit { fn_: entry.fn_.clone(), version, wv: Some(entry.w_v.clone()), module_kind_t: result_t.module_kind_t, mpath: Some(entry.mpath.clone()) });
                }
            }
        }
        None
    }

    /// l_rangeCk(self, version, result_if_found, result_if_not_found) -> (have_range, result)
    fn range_ck<R>(&self, version: Option<&str>, if_found: R, if_not_found: R) -> (bool, R) {
        if !self.have_range {
            return (false, if_not_found);
        }
        let p_v = parse_version(version.unwrap_or(""));
        if range_fn(self.range_fn_a[0], &self.range[0], &p_v) && range_fn(self.range_fn_a[1], &p_v, &self.range[1]) {
            (true, if_found)
        } else {
            (true, if_not_found)
        }
    }

    /// MName:isloaded()
    pub fn isloaded(&mut self) -> bool {
        let sn = self.sn();
        let mt = frame_mt();
        let mt = mt.borrow();
        if !sn_status(&mt, sn.as_deref()) {
            return false;
        }
        let sn = sn.unwrap_or_default();
        let (have_range, result) = self.range_ck(mt.version(&sn).as_deref(), true, false);
        if have_range {
            return result;
        }
        let user_name = self.user_name.clone();
        if user_name == sn || Some(&user_name) == mt.user_name(&sn).as_ref() || Some(&user_name) == mt.full_name(&sn).as_ref() {
            return true;
        }
        let req_version = extract_version(&user_name, &sn);
        req_version.is_some() && version_prefix_match(req_version.as_deref(), mt.version(&sn).as_deref())
    }
    /// MName:isPending()
    pub fn is_pending(&mut self) -> bool {
        let Some(sn) = self.sn() else { return false };
        let mt = frame_mt();
        let mt = mt.borrow();
        let sn_pending = mt.have(&sn, "pending");
        if self.user_name == sn || Some(&self.user_name) == mt.full_name(&sn).as_ref() {
            return sn_pending;
        }
        false
    }
    /// MName:defaultKind(): "marked"|"system"|"user"|"none".
    pub fn default_kind(&mut self) -> String {
        let wv = self.wv().unwrap_or_default();
        let last = wv.rsplit('/').next().unwrap_or("");
        match last.chars().next() {
            Some('^') => "marked",
            Some('s') => "system",
            Some('u') => "user",
            _ => "none",
        }
        .to_string()
    }
    /// self:prereq(): the missing name to report, or None if satisfied.
    pub fn prereq(&mut self) -> Option<String> {
        match self.kind {
            MnKind::Latest => crate::mn_latest::prereq(self),
            MnKind::Between => crate::mn_between::prereq(self),
            _ => self.prereq_base(),
        }
    }
    /// MName:prereq() (base class version)
    pub fn prereq_base(&mut self) -> Option<String> {
        let sn = self.sn();
        let user_name = self.user_name.clone();
        let mt = frame_mt();
        let mt = mt.borrow();
        if !sn_status(&mt, sn.as_deref()) {
            // The sn is not active or pending -> did not meet prereq
            return Some(user_name);
        }
        let sn = sn.unwrap_or_default();
        let full_name = mt.full_name(&sn).unwrap_or_default();
        let (have_range, result) = self.range_ck(mt.version(&sn).as_deref(), None, Some(user_name.clone()));
        if have_range {
            return result;
        }
        if user_name == sn || user_name == full_name {
            return None;
        }
        // fullName:find(userName) treats userName as a Lua pattern.
        if let Some((i, j, _)) = lua_pattern::find(&full_name, &user_name, 1, false) {
            if i == 1 && full_name.as_bytes().get(j) == Some(&b'/') {
                return None;
            }
        }
        // userName did not match.
        Some(user_name)
    }
    /// MName:conflictCk(mt): userName (or fullName) in conflict.
    pub fn conflict_ck(&mut self, mt: &MT) -> Option<String> {
        dbg::start(&["MName:conflictCk(mt)"]);
        let Some(sn) = self.sn().filter(|sn| mt.have(sn, "active")) else {
            dbg::fini("MName:conflictCk");
            return None;
        };
        let (have_range, result) = self.range_ck(mt.version(&sn).as_deref(), mt.full_name(&sn), None);
        if have_range {
            dbg::fini("MName:conflictCk");
            return result;
        }
        let self_user_name = self.user_name.clone();
        let r = (self_user_name == sn || extract_version(&self_user_name, &sn) == mt.version(&sn)).then_some(self_user_name);
        dbg::fini("MName:conflictCk");
        r
    }
    /// MName:downstreamConflictCk(mnameIn)
    pub fn downstream_conflict_ck(&mut self, mname_in: &mut MName) -> Option<String> {
        let sn_in = mname_in.sn();
        dbg::start(&["MName:downstreamConflictCk(snIn:", sn_in.as_deref().unwrap_or("nil"), ")"]);
        let version_in = mname_in.version();
        let (have_range, result) = self.range_ck(version_in.as_deref(), Some(mname_in.user_name()), None);
        if have_range {
            dbg::fini("MName:downstreamConflictCk");
            return result;
        }
        let r = sn_in.filter(|s| self.user_name == *s || extract_version(&self.user_name, s) == version_in);
        dbg::fini("MName:downstreamConflictCk");
        r
    }
    /// MName:forbiddenT()
    pub fn forbidden_t(&self) -> Option<ForbiddenT> {
        self.forbidden_t.clone()
    }
    /// MName:set_depends_on_flag(value): number > 0 or true.
    pub fn set_depends_on_flag(&mut self, value: bool) -> &mut Self {
        self.depends_on = value;
        self
    }
    /// MName:get_depends_on_flag()
    pub fn get_depends_on_flag(&self) -> bool {
        self.depends_on
    }
    /// MName:reset(): force a new l_lazyEval.
    pub fn reset(&mut self) {
        self.sn = None;
        self.sn_false = false;
        self.fn_ = None;
        self.version = None;
        self.stack_depth = None;
        self.evaluated = false;
    }
    /// MName:actionName()
    pub fn action_name(&self) -> &str {
        &self.action
    }
    /// self:show()
    pub fn show(&mut self) -> String {
        match self.kind {
            MnKind::Latest => crate::mn_latest::show(self),
            MnKind::Between => crate::mn_between::show(self),
            _ => self.show_base(),
        }
    }
    /// MName:show() (base class version)
    pub fn show_base(&self) -> String {
        format!("\"{}\"", self.user_name)
    }
    /// MName:print(): {sType, userName, action, is, ie} for MT conflictT.
    pub fn print(&self) -> LTbl {
        use crate::lval::{LKey, LVal};
        let b = |v: &Option<String>| v.clone().map_or(LVal::Bool(false), LVal::Str);
        LTbl::from([
            (LKey::from("sType"), LVal::from(self.s_type.as_str())),
            (LKey::from("userName"), LVal::from(self.user_name.as_str())),
            (LKey::from("action"), LVal::from(self.action.as_str())),
            (LKey::from("is"), b(&self.is_orig)),
            (LKey::from("ie"), b(&self.ie_orig)),
        ])
    }
    /// MName:get_version_description()
    pub fn get_version_description(&mut self) -> VersionDescription {
        let t = if self.have_range {
            VersionDescription::Between(self.is_orig.clone(), self.ie_orig.clone())
        } else {
            let version = if self.action == "latest" {
                self.version.clone()
            } else {
                self.sn.as_deref().and_then(|sn| extract_version(&self.user_name, sn))
            };
            version.map_or(VersionDescription::Bool, VersionDescription::Fixed)
        };
        if dbg::active() {
            let sn = self.sn().unwrap_or_default();
            dbg::print(&["MName:get_version_description(): sn: ", &sn, ", version: ", &format!("{t:?}"), "\n"]);
        }
        t
    }
}

/// l_find_highest_virtual(mrc, mpathA, sn)
fn l_find_highest_virtual(mrc: &MRC, mpath_a: &[String], sn: &str) -> Option<String> {
    let mut best_name = None;
    let mut best_pv = " ".to_string();
    for mpath in mpath_a {
        for (virtual_name, _) in mrc.pairs_for_mrc_virtual_at_mpath(mpath) {
            let Some((vsn, ver)) = split_sn_version(&virtual_name) else { continue };
            if vsn != sn {
                continue;
            }
            let mod_t = ModT { full_name: virtual_name.clone(), sn: sn.to_string(), mpath: Some(mpath.clone()), ..Default::default() };
            if mrc.is_visible(&mod_t).count {
                let p_v = parse_version(ver);
                if p_v > best_pv {
                    best_pv = p_v;
                    best_name = Some(virtual_name.clone());
                }
            }
        }
    }
    best_name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_trims_name_and_picks_class() {
        crate::my_globals::init_cosmic();
        let m = MName::new("load", "  gcc/9.1.lua// ", None, None, None);
        assert_eq!(m.user_name(), "gcc/9.1");
        assert_eq!(MName::new("load", "gcc/9.1.lua", None, None, None).user_name(), "gcc/9.1");
        assert_eq!(m.class_name(), "match");
        assert_eq!(m.show_base(), "\"gcc/9.1\"");
        assert_eq!(m.print().get(&"is".into()), Some(&crate::lval::LVal::Bool(false)));
        let mut e = MName::new("mt", "gcc", Some("exact"), None, None);
        assert_eq!(e.class_name(), "exact");
        assert_eq!(e.get_version_description(), VersionDescription::Bool);
        let a = MName::build_a("mt", vec![MNameArg::Name(" A ".into()), MNameArg::MName(MName::new("load", "B", Some("latest"), None, None))]);
        assert_eq!((a[0].user_name(), a[1].s_type.as_str(), a[1].class_name()), ("A".to_string(), "mt", "latest"));
        let t = MName::new_from_entry("entryT", EntryT { sn: "A".into(), fn_: "/a/A/1.lua".into(), version: Some("1".into()), user_name: "A".into(), wv: None });
        assert!(t.evaluated);
    }
}
