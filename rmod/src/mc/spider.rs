//! Port of src/MC_Spider.lua.
//!
//! Spider mode records what a modulefile does into the moduleT of the top
//! `optionTbl().moduleStack` entry.

use std::{cell::RefCell, rc::Rc};

use crate::lval::{array, tbl_len, LKey, LTbl, LVal};
use crate::main_control::{self, MainControl, McState, MRef};
use crate::mname::VersionDescription;
use crate::modfuncs::ArgT;
use crate::options::master_tbl;
use crate::tools::dbg;

/// MC_Spider object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCSpider {
    state: RefCell<McState>,
}

impl MCSpider {
    /// MC_Spider:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCSpider { state: RefCell::new(McState::new(mode)) }
    }
}

/// KeyT of Spider.lua: whatis keys copied into moduleT.
const KEY_T: &[&str] = &["Category", "Description", "Keyword", "Name", "URL", "Version"];

thread_local! {
    /// (s_patLib, s_patDir)
    static PATS: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// Field of the top moduleStack entry.
fn top<R>(f: impl FnOnce(&crate::options::ModuleStackEntry) -> R) -> R {
    let mt = master_tbl();
    let mt = mt.borrow();
    f(mt.module_stack.last().expect("moduleStack is empty"))
}
/// Edit the moduleT of the top moduleStack entry.
fn with_module_t<R>(f: impl FnOnce(&mut LTbl) -> R) -> R {
    let mt = master_tbl();
    let mut mt = mt.borrow_mut();
    f(&mut mt.module_stack.last_mut().expect("moduleStack is empty").module_t)
}
fn sub_tbl<'a>(t: &'a mut LTbl, k: &str) -> &'a mut LTbl {
    let v = t.entry(k.into()).or_insert_with(|| LVal::Tbl(LTbl::new()));
    if v.as_tbl().is_none() {
        *v = LVal::Tbl(LTbl::new());
    }
    v.as_tbl_mut().unwrap()
}
fn push(t: &mut LTbl, v: LVal) {
    let n = tbl_len(t);
    t.insert(LKey::Int(n as i64 + 1), v);
}

/// `{kind = "fixed", value = version}` etc.
fn desc_tbl(kind: &str, value: LVal) -> LTbl {
    main_control::msg_tbl(&[("kind", kind.into()), ("value", value)])
}

/// l_dep_entry_from_mname: {sn = sn, version = versionDesc}.
fn dep_entry_from_mname(m: &MRef) -> Option<LTbl> {
    let mut m = m.borrow_mut();
    let user_name = m.user_name();
    let found_sn = m.sn();
    let sn = found_sn.clone().or_else(|| user_name.split('/').next().filter(|s| !s.is_empty()).map(String::from))?;
    let fixed_or_bool = |user_name: &str, sn: &str| match crate::utils::extract_version(user_name, sn) {
        Some(v) => desc_tbl("fixed", v.into()),
        None => desc_tbl("bool", true.into()),
    };
    // Lua pcall()s get_version_description; it fails only when sn is nil
    // and the version must be extracted from the userName.
    let version = if found_sn.is_none() && !m.have_range && m.action != "latest" {
        fixed_or_bool(&user_name, &sn)
    } else {
        match m.get_version_description() {
            VersionDescription::Between(lo, hi) => {
                let mut v = LTbl::new();
                if let Some(lo) = lo {
                    v.insert(LKey::Int(1), lo.into());
                }
                if let Some(hi) = hi {
                    v.insert(LKey::Int(2), hi.into());
                }
                desc_tbl("between", LVal::Tbl(v))
            }
            VersionDescription::Fixed(v) => desc_tbl("fixed", v.into()),
            // Spider may leave sn nil; bool + versioned userName is really fixed.
            VersionDescription::Bool => fixed_or_bool(&user_name, &sn),
        }
    };
    Some(main_control::msg_tbl(&[("sn", sn.into()), ("version", LVal::Tbl(version))]))
}

/// The site patterns `^<SiteName>_.*_LIB` / `_DIR` (hook "packagebasename" may change them).
fn site_patterns() -> (String, String) {
    if let Some(p) = PATS.with(|p| p.borrow().clone()) {
        return p;
    }
    use crate::lua::bridge::to_string_opt;
    let site = crate::hook::apply("SiteName", &[]).first().and_then(to_string_opt).unwrap_or_default();
    let mut pat_lib = format!("^{site}_.*_LIB");
    let mut pat_dir = format!("^{site}_.*_DIR");
    let _ = crate::lua::sandbox::with_lua(|lua| -> omnilua::Result<()> {
        let t = lua.create_table()?;
        t.set("patDir", pat_dir.as_str())?;
        t.set("patLib", pat_lib.as_str())?;
        crate::hook::apply("packagebasename", &[omnilua::Value::Table(t.clone())]);
        pat_dir = t.get("patDir")?;
        pat_lib = t.get("patLib")?;
        Ok(())
    });
    dbg::print(&["Using s_patDir: ", &pat_dir, " s_patLib: ", &pat_lib, "\n"]);
    let p = (pat_lib, pat_dir);
    PATS.with(|c| *c.borrow_mut() = Some(p.clone()));
    p
}

#[allow(unused_variables)]
impl MainControl for MCSpider {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Spider" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "spider" }
    /// Track "<site>_.*_LIB" and "<site>_.*_DIR" variables.
    fn setenv(&self, a: &ArgT) {
        dbg::start(&["MC_Spider:setenv(argT)"]);
        let name = a.str(1).unwrap_or_default();
        let value = a.str(2).unwrap_or_default();
        crate::utils::save_set_env(&name, &value);
        let (pat_lib, pat_dir) = site_patterns();
        if crate::tools::lua_pattern::find(&name, &pat_lib, 1, false).is_some() {
            crate::spider::process_lpath(&value);
        }
        if crate::tools::lua_pattern::find(&name, &pat_dir, 1, false).is_some() {
            crate::spider::process_dir(&value);
        }
        dbg::fini("MC_Spider:setenv");
    }
    fn unsetenv(&self, a: &ArgT) {}
    fn pushenv(&self, a: &ArgT) {
        dbg::start(&["MC_Spider:pushenv(argT)"]);
        crate::utils::save_set_env(&a.str(1).unwrap_or_default(), &a.str(2).unwrap_or_default());
        dbg::fini("MC_Spider:pushenv");
    }
    fn prepend_path(&self, a: &ArgT) {
        dbg::start(&["MC_Spider:prepend_path(argT)"]);
        crate::spider::spider_append_path("prepend", a);
        dbg::fini("MC_Spider:prepend_path");
    }
    fn append_path(&self, a: &ArgT) {
        dbg::start(&["MC_Spider:append_path(argT)"]);
        crate::spider::spider_append_path("append", a);
        dbg::fini("MC_Spider:append_path");
    }
    fn remove_path(&self, a: &ArgT) {}
    fn set_alias(&self, name: &str, value: &str) {}
    fn unset_alias(&self, name: &str, value: &str) {}
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    fn add_property(&self, name: &str, value: &str) {
        dbg::start(&["MC_Spider:add_property(name=\"", name, "\", value=\"", value, "\")"]);
        with_module_t(|mt| {
            sub_tbl(sub_tbl(mt, "propT"), name).insert(value.into(), LVal::Int(1));
        });
        dbg::fini("MC_Spider:add_property");
    }
    fn remove_property(&self, name: &str, value: &str) {
        dbg::start(&["MC_Spider:remove_property(name=\"", name, "\", value=\"", value, "\")"]);
        with_module_t(|mt| {
            sub_tbl(sub_tbl(mt, "propT"), name).remove(&value.into());
        });
        dbg::fini("MC_Spider:remove_property");
    }
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn unload_usr(&self, m_a: &[MRef], force: bool) -> Vec<bool> { Vec::new() }
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// Record depends_on metadata on the spider moduleT (kept in the cache).
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> {
        dbg::start(&["MC_Spider:depends_on(mA)"]);
        let entries: Vec<LTbl> = m_a.iter().filter_map(dep_entry_from_mname).collect();
        with_module_t(|mt| {
            let dep_a = sub_tbl(sub_tbl(mt, "depT"), "depA");
            for e in entries {
                push(dep_a, LVal::Tbl(e));
            }
        });
        dbg::fini("MC_Spider:depends_on");
        Vec::new()
    }
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> {
        dbg::start(&["MC_Spider:depends_on_any(mA)"]);
        let my_doa_a = array(m_a.iter().filter_map(dep_entry_from_mname).map(LVal::Tbl));
        with_module_t(|mt| push(sub_tbl(sub_tbl(mt, "depT"), "doaA"), LVal::Tbl(my_doa_a)));
        dbg::fini("MC_Spider:depends_on_any");
        Vec::new()
    }
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> { Vec::new() }
    fn family(&self, name: &str) {
        dbg::start(&["MC_Spider:family(\"value=\"", name, "\")"]);
        with_module_t(|mt| mt.insert("family".into(), name.into()));
        dbg::fini("MC_Spider:family");
    }
    fn inherit(&self) {}
    fn whatis(&self, msg: &str) {
        dbg::start(&["MC_Spider:whatis(...)"]);
        let kv = crate::tools::lua_pattern::find(msg, "^%s*([^: ]+)%s*:%s*(.*)", 1, false)
            .map(|(_, _, caps)| (caps[0].as_str(), caps[1].as_str()));
        with_module_t(|mt| {
            if let Some((key, value)) = kv {
                if KEY_T.contains(&key.as_str()) {
                    mt.insert(key.into(), value.into());
                }
            }
            push(sub_tbl(mt, "whatis"), msg.into());
        });
        dbg::fini("MC_Spider:whatis");
    }
    fn help(&self, args: &[String]) {
        dbg::start(&["MC_Spider:help(...)"]);
        with_module_t(|mt| mt.insert("help".into(), args.concat().into()));
        dbg::fini("MC_Spider:help");
    }
    /// Copy the list of provides to moduleT.
    fn extensions(&self, args: &[String]) {
        dbg::start(&["MC_Spider:extensions(...)"]);
        let a = array(args.iter().flat_map(|b| crate::tools::string_utils::split(b, " *, *")).map(LVal::from));
        with_module_t(|mt| mt.insert("provides".into(), LVal::Tbl(a)));
        dbg::fini("MC_Spider:extensions");
    }
    fn source_sh(&self, shell_name: &str, script: &str) {}
    fn complete(&self, shell_name: &str, name: &str, args: &str) {}
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {}
    fn purge(&self, force: bool) {}
    fn message(&self, msg: &LTbl) {}
    fn msg_raw(&self, msg: &LTbl) {}
    fn color_banner(&self, color: Option<&str>) {}
    fn lmod_break(&self, msg: Option<&str>) {}
    fn have_dynamic_mpath(&self) {
        dbg::start(&["MC_Spider:haveDynamicMPATH()"]);
        crate::spider::spider_dynamic_mpath();
        dbg::fini("MC_Spider:haveDynamicMPATH");
    }
    fn export_shell_function(&self, func_name: &str) {}
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
    fn my_file_name(&self) -> Option<String> { Some(top(|e| e.fn_.clone())) }
    fn my_module_full_name(&self) -> Option<String> { Some(top(|e| e.full_name.clone())) }
    /// myModuleUsrName = M.myModuleFullName
    fn my_module_usr_name(&self) -> Option<String> { self.my_module_full_name() }
    fn my_module_usr_and_alias_name(&self) -> (Option<String>, Option<String>) {
        let f = self.my_module_full_name();
        (f.clone(), f)
    }
    fn my_module_full_name_and_alias(&self) -> (Option<String>, Option<String>) {
        let true_full_name = self.my_module_full_name();
        let alias = true_full_name.as_deref().map(crate::utils::strip_hide_prefix_from_full_name);
        (alias, true_full_name)
    }
    fn my_module_name(&self) -> Option<String> { Some(top(|e| e.sn.clone())) }
    fn my_module_version(&self) -> Option<String> {
        dbg::start(&["MC_Spider:myModuleVersion(}"]);
        let (full_name, sn) = top(|e| (e.full_name.clone(), e.sn.clone()));
        let version = crate::utils::extract_version(&full_name, &sn).unwrap_or_default();
        dbg::print(&["fullName: ", &full_name, ", sn: ", &sn, ", version: ", &version, "\n"]);
        dbg::fini("MC_Spider:myModuleVersion");
        Some(version)
    }
    fn is_spider(&self) -> bool {
        dbg::start(&["MC_Spider:is_spider()"]);
        dbg::fini("MC_Spider:is_spider");
        true
    }
    /// error = MainControl.quiet, unless check_module_tree_syntax set error_fn.
    fn error(&self, msg: &LTbl) {
        let f = self.state.borrow().error_fn;
        if let Some(f) = f {
            f(self, msg)
        }
    }
    /// report = MainControl.warning, unless error_fn is set.
    fn report(&self, msg: &LTbl) {
        let f = self.state.borrow().error_fn;
        match f {
            Some(f) => f(self, msg),
            None => main_control::warning(self, msg),
        }
    }
}
