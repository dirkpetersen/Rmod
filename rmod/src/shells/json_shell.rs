//! Port of shells/JsonShell.lua.

use super::base_shell::{out, shell_func, BaseShell, ExpandT, ShellBase};
use crate::lval::{tbl_len, LKey, LTbl, LVal};
use crate::tools::json;
use std::cell::RefCell;

/// JsonShell.lua class.
pub struct Json {
    pub base: ShellBase,
    /// Json.js: the {alias, env, shellFunc, unset} document built up during expand.
    pub js: RefCell<LTbl>,
}

impl Json {
    /// JsonShell:create()
    pub fn new() -> Self {
        Json { base: ShellBase::new("json", Some("json")), js: Default::default() }
    }

    fn put(&self, part: &str, k: LKey, v: LVal) {
        let mut js = self.js.borrow_mut();
        if let LVal::Tbl(t) = js.entry(part.into()).or_insert_with(|| LVal::Tbl(LTbl::new())) {
            t.insert(k, v);
        }
    }
}

impl BaseShell for Json {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// JsonShell:initialize()
    fn initialize(&self) {
        *self.js.borrow_mut() = ["alias", "env", "shellFunc", "unset"].iter().map(|k| ((*k).into(), LVal::Tbl(LTbl::new()))).collect();
    }

    /// JsonShell:set_alias()
    fn set_alias(&self, k: &str, t: &ExpandT) {
        self.put("alias", k.into(), t.vstr_str().map_or(LVal::Bool(false), LVal::from));
    }

    /// JsonShell:set_shell_function()
    fn set_shell_function(&self, k: &str, t: &ExpandT) {
        let v = shell_func(t).map_or(LVal::Bool(false), |(b, c)| LVal::Tbl(crate::lval::array([b.into(), c.into()])));
        self.put("shellFunc", k.into(), v);
    }

    /// JsonShell:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        self.put("env", k.into(), v.into());
    }

    /// JsonShell:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        let n = self.js.borrow().get(&"unset".into()).and_then(LVal::as_tbl).map_or(0, tbl_len);
        self.put("unset", LKey::Int(n as i64 + 1), k.into());
    }

    /// JsonShell:echo(): to stderr.
    fn echo(&self, args: &[&str]) {
        self.echo_stderr(args);
    }

    /// JsonShell:report_failure()
    fn report_failure(&self) {
        out("{\"_mlstatus\":false}");
    }

    /// JsonShell:report_success(): the whole document. Keys are sorted
    /// (tools/json.lua uses Lua hash order, which is random in Lua 5.3+).
    fn report_success(&self) {
        let mut js = self.js.borrow().clone();
        for k in ["alias", "env", "shellFunc", "unset"] {
            js.entry(k.into()).or_insert_with(|| LVal::Tbl(LTbl::new()));
        }
        js.insert("_mlstatus".into(), LVal::Bool(true));
        out(&json::encode(&LVal::Tbl(js)));
    }
}
