//! Port of src/MC_Access.lua.

#[allow(unused_imports)]
use std::{cell::RefCell, rc::Rc};

#[allow(unused_imports)]
use crate::{lval::LTbl, main_control::{self, MainControl, McState, MRef}, modfuncs::ArgT};

/// MC_Access object. Methods not listed in the impl keep the MainControl
/// (load) meaning. Bodies that only return an empty value are MainControl.quiet.
pub struct MCAccess {
    state: RefCell<McState>,
}

impl MCAccess {
    /// MC_Access:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCAccess { state: RefCell::new(McState::new(mode)) }
    }
}

#[allow(unused_variables)]
impl MainControl for MCAccess {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Access" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "display" }
    /// setenv = MainControl.setenv_env
    fn setenv(&self, a: &ArgT) { main_control::setenv_env(self, a) }
    /// unsetenv = MainControl.quiet
    fn unsetenv(&self, a: &ArgT) {}
    /// pushenv = MainControl.setenv_env
    fn pushenv(&self, a: &ArgT) { main_control::setenv_env(self, a) }
    /// prepend_path = MainControl.quiet
    fn prepend_path(&self, a: &ArgT) {}
    /// append_path = MainControl.quiet
    fn append_path(&self, a: &ArgT) {}
    /// remove_path = MainControl.quiet
    fn remove_path(&self, a: &ArgT) {}
    /// set_alias = MainControl.quiet
    fn set_alias(&self, name: &str, value: &str) {}
    /// set_shell_function = MainControl.quiet
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    /// unset_shell_function = MainControl.quiet
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {}
    /// add_property = MainControl.quiet
    fn add_property(&self, name: &str, value: &str) {}
    /// remove_property = MainControl.quiet
    fn remove_property(&self, name: &str, value: &str) {}
    /// load = MainControl.quiet
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// load_usr = MainControl.quiet
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// load_any = MainControl.quiet
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// try_load = MainControl.quiet
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// unload = MainControl.quiet
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// unload_usr = MainControl.quiet
    fn unload_usr(&self, m_a: &[MRef], force: bool) -> Vec<bool> { Vec::new() }
    /// always_load = MainControl.quiet
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// always_unload = MainControl.quiet
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// depends_on = MainControl.quiet
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// depends_on_any = MainControl.quiet
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// prereq = MainControl.quiet
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// prereq_any = MainControl.quiet
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// conflict = MainControl.quiet
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { Vec::new() }
    /// mgrload = MainControl.quiet
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> { Vec::new() }
    /// family = MainControl.quiet
    fn family(&self, name: &str) {}
    /// whatis = own MC_Access.whatis
    fn whatis(&self, msg: &str) {
        if !access_t().whatis {
            return;
        }
        let processed = if crate::markdown_detector::is_markdown(msg) {
            crate::markdown_processor::to_terminal(msg)
        } else {
            msg.to_string()
        };
        let nm = main_control::full_name_global().unwrap_or_default();
        let l = nm.len();
        let nblnks = if l < 20 { 20 - l } else { l + 2 };
        main_control::show_results_push(format!("{nm}{}: ", " ".repeat(nblnks)));
        main_control::show_results_push(processed);
        main_control::show_results_push("\n".into());
    }
    /// help = own MC_Access.help
    fn help(&self, args: &[String]) {
        if !access_t().help {
            return;
        }
        for content in args {
            let c = if crate::markdown_detector::is_markdown(content) {
                crate::markdown_processor::to_terminal(content)
            } else {
                content.clone()
            };
            main_control::show_results_push(c);
        }
        main_control::show_results_push("\n".into());
    }
    /// source_sh = MainControl.quiet
    fn source_sh(&self, shell_name: &str, script: &str) {}
    /// complete = MainControl.quiet
    fn complete(&self, shell_name: &str, name: &str, args: &str) {}
    /// uncomplete = MainControl.quiet
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {}
    /// purge = MainControl.quiet
    fn purge(&self, force: bool) {}
    /// error = MainControl.quiet
    fn error(&self, msg: &LTbl) {}
    /// message = MainControl.quiet
    fn message(&self, msg: &LTbl) {}
    /// msg_raw = MainControl.quiet
    fn msg_raw(&self, msg: &LTbl) {}
    /// report = MainControl.warning
    fn report(&self, msg: &LTbl) { main_control::warning(self, msg) }
    /// color_banner = MainControl.quiet
    fn color_banner(&self, color: Option<&str>) {}
    /// LmodBreak = MainControl.quiet
    fn lmod_break(&self, msg: Option<&str>) {}
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}

/// MC_Access.accessT: which of help/whatis is active. Class-level in Lua,
/// so shared by all MCAccess objects.
#[derive(Debug, Default, Clone, Copy)]
pub struct AccessT {
    pub help: bool,
    pub whatis: bool,
}

thread_local! {
    static ACCESS_T: RefCell<AccessT> = RefCell::new(AccessT::default());
}

/// MC_Access:setAccessMode(mode, value); mode is "help" or "whatis".
pub fn set_access_mode(mode: &str, value: bool) {
    ACCESS_T.with(|a| match mode {
        "help" => a.borrow_mut().help = value,
        "whatis" => a.borrow_mut().whatis = value,
        _ => {}
    })
}

/// Current MC_Access.accessT.
pub fn access_t() -> AccessT {
    ACCESS_T.with(|a| *a.borrow())
}
