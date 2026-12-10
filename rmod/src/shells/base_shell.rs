//! Port of shells/BaseShell.lua.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Write;
use std::rc::Rc;

use crate::lval::{LKey, LVal};
use crate::tools::{cosmic, dbg};
use crate::var::{Var, VarValue};

/// varT: variable name -> Var (FrameStk varT, MainControl output set).
pub type VarT = BTreeMap<String, Rc<RefCell<Var>>>;

/// Var:expandT() record that BaseShell:expand passes to the set_* methods.
#[derive(Clone, Debug, Default)]
pub struct ExpandT {
    /// Value: a string, a {bash_func, csh_func} table (shell_function), or None (unset).
    pub vstr: Option<LVal>,
    /// Var type: "var", "path", "alias", "shell_function", "complete", ...
    pub v_type: String,
    /// Method that BaseShell:expand dispatches to (self[t.funcName]).
    pub func_name: String,
    /// Priority path vars (__LMOD_Priority_*): None means unset.
    pub priority_str_t: BTreeMap<String, Option<String>>,
    /// Ref count vars (__LMOD_REF_COUNT_*): None means unset.
    pub ref_count_t: BTreeMap<String, Option<String>>,
}

impl ExpandT {
    /// `t.vstr` as a string (None for unset or a table).
    pub fn vstr_str(&self) -> Option<&str> {
        self.vstr.as_ref().and_then(LVal::as_str)
    }

    /// `Var:expandT()`
    pub fn from_var(var: &Var) -> ExpandT {
        let ((value, v_type, priority_str_t, ref_count_t), func_name) = var.expand_t();
        let vstr = match value {
            VarValue::False => None,
            VarValue::True => Some(LVal::Bool(true)),
            VarValue::Str(s) => Some(LVal::Str(s)),
            VarValue::ShellFunc(b, c) => {
                let mut t = crate::lval::LTbl::new();
                t.insert(LKey::Int(1), LVal::Str(b.unwrap_or_default()));
                t.insert(LKey::Int(2), LVal::Str(c.unwrap_or_default()));
                Some(LVal::Tbl(t))
            }
        };
        ExpandT { vstr, v_type, func_name, priority_str_t, ref_count_t }
    }
}

/// Instance state every Lua shell object carries (my_name, _active, class myType).
#[derive(Debug)]
pub struct ShellBase {
    pub my_name: RefCell<String>,
    /// Class constant myType (None: fall back to name()).
    pub my_type: Option<&'static str>,
    pub active: Cell<bool>,
}

impl ShellBase {
    pub fn new(my_name: &str, my_type: Option<&'static str>) -> Self {
        ShellBase { my_name: RefCell::new(my_name.to_string()), my_type, active: Cell::new(true) }
    }
}

thread_local! {
    /// Captured (stdout, stderr) while `capture_output` runs (tests).
    static CAPTURE: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    /// `s_delayT`: completions and exported functions, written after all vars.
    /// Like Lua it is never cleared.
    static DELAY_T: RefCell<BTreeMap<String, ExpandT>> = const { RefCell::new(BTreeMap::new()) };
}

/// `io.stdout:write(s)` for shell output.
pub fn out(s: &str) {
    let done = CAPTURE.with(|c| c.borrow_mut().as_mut().map(|c| c.0.push_str(s)).is_some());
    if !done {
        let _ = std::io::stdout().write_all(s.as_bytes());
    }
}

/// `io.stderr:write(s)` for shell output.
pub fn err(s: &str) {
    let done = CAPTURE.with(|c| c.borrow_mut().as_mut().map(|c| c.1.push_str(s)).is_some());
    if !done {
        let _ = std::io::stderr().write_all(s.as_bytes());
    }
}

/// Run `f` with shell output captured: (result, stdout, stderr).
pub fn capture_output<R>(f: impl FnOnce() -> R) -> (R, String, String) {
    CAPTURE.with(|c| *c.borrow_mut() = Some(Default::default()));
    DELAY_T.with(|d| d.borrow_mut().clear());
    let r = f();
    let (o, e) = CAPTURE.with(|c| c.borrow_mut().take().unwrap_or_default());
    (r, o, e)
}

/// `stderr` as a Write for pager().
struct ErrSink;
impl Write for ErrSink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        err(&String::from_utf8_lossy(b));
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Global `QuarantineT`: names from LMOD_QUARANTINE_VARS.
// shortcut: reads the env here because utils::is_quarantined (WP7) is a stub; call it when ported.
fn quarantined(k: &str) -> bool {
    let q = std::env::var("LMOD_QUARANTINE_VARS").ok();
    q.is_some() && crate::utils::path2path_a(q.as_deref(), ":", false).iter().any(|x| x == k)
}

/// BaseShell class. Methods take `&self`: the object lives in an `Rc<dyn BaseShell>`.
pub trait BaseShell {
    /// Access to the shared instance state.
    fn base(&self) -> &ShellBase;

    /// BaseShell:expandVar(k, v, vType): emit one variable definition (abstract).
    fn expand_var(&self, k: &str, v: &str, v_type: Option<&str>);
    /// BaseShell:unset(k, vType): emit one unset (abstract).
    fn unset(&self, k: &str, v_type: Option<&str>);

    /// BaseShell:name()
    fn name(&self) -> String {
        self.base().my_name.borrow().clone()
    }
    /// BaseShell:type()
    fn type_(&self) -> String {
        self.base().my_type.map(str::to_string).unwrap_or_else(|| self.name())
    }
    /// BaseShell:set_my_name()
    fn set_my_name(&self, name: &str) {
        *self.base().my_name.borrow_mut() = name.to_string();
    }
    /// BaseShell:setActive()
    fn set_active(&self, active: bool) {
        self.base().active.set(active);
    }
    /// BaseShell:isActive()
    fn is_active(&self) -> bool {
        self.base().active.get()
    }
    /// BaseShell:real_shell()
    fn real_shell(&self) -> bool {
        false
    }
    /// BaseShell:initialize()
    fn initialize(&self) {}
    /// BaseShell:finalize()
    fn finalize(&self) {}
    /// BaseShell:report_failure()
    fn report_failure(&self) {
        let line = "\nfalse\n";
        out(line);
        dbg::print(&[line]);
    }
    /// BaseShell:report_success()
    fn report_success(&self) {}

    /// BaseShell:set_var()
    fn set_var(&self, k: &str, t: &ExpandT) {
        match t.vstr.as_ref().filter(|v| v.truthy()) {
            None => self.unset(k, None),
            Some(v) if k == "_ModuleTable_" => self.expand_mt(&v.to_lua_string()),
            Some(v) => {
                if !quarantined(k) {
                    self.expand_var(k, &v.to_lua_string(), Some(&t.v_type));
                }
            }
        }
    }
    /// BaseShell:set_complete_delay() (also set_export_shell_function_delay)
    fn set_complete_delay(&self, k: &str, t: &ExpandT) {
        DELAY_T.with(|d| d.borrow_mut().insert(k.to_string(), t.clone()));
    }
    /// BaseShell:set_alias()
    fn set_alias(&self, _k: &str, _t: &ExpandT) {}
    /// BaseShell:set_shell_function()
    fn set_shell_function(&self, _k: &str, _t: &ExpandT) {}
    /// BaseShell:set_complete(k, vstr) (called with the delayed vstr, not a t)
    fn set_complete(&self, _k: &str, _vstr: Option<&str>) {}
    /// BaseShell:set_export_shell_function(k, vstr): vstr Some = export, None = unexport.
    fn set_export_shell_function(&self, _k: &str, _vstr: Option<&str>) {}
    /// BaseShell:set_path()
    fn set_path(&self, k: &str, t: &ExpandT) {
        for (key, value) in t.priority_str_t.iter().chain(&t.ref_count_t) {
            match value {
                Some(v) => self.expand_var(key, v, Some("path")),
                None => self.unset(key, Some("path")),
            }
        }
        self.set_var(k, t);
    }

    /// BaseShell:expand(varT): write all changed vars to stdout in shell syntax.
    fn expand(&self, var_t: &VarT) {
        let entries: Vec<(String, ExpandT)> = var_t.iter().map(|(k, v)| (k.clone(), ExpandT::from_var(&v.borrow()))).collect();
        self.expand_entries(&entries);
    }

    /// The body of BaseShell:expand on already expanded vars (key order).
    fn expand_entries(&self, entries: &[(String, ExpandT)]) {
        dbg::start(&["BaseShell:expand(varT)"]);
        if !self.is_active() {
            dbg::print(&["expand is not active\n"]);
            dbg::fini("BaseShell:expand");
            return;
        }
        let init = !entries.is_empty();
        if init {
            self.initialize();
        }
        for (k, t) in entries {
            match t.func_name.as_str() {
                "set_path" => self.set_path(k, t),
                "set_alias" => self.set_alias(k, t),
                "set_shell_function" => self.set_shell_function(k, t),
                "set_complete_delay" | "set_export_shell_function_delay" => self.set_complete_delay(k, t),
                _ => self.set_var(k, t),
            }
        }
        let delay: Vec<(String, ExpandT)> = DELAY_T.with(|d| d.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        for (k, v) in &delay {
            let vstr = v.vstr.as_ref().filter(|x| x.truthy()).map(LVal::to_lua_string);
            match v.v_type.as_str() {
                "complete" => self.set_complete(k, vstr.as_deref()),
                "export_shell_function" => self.set_export_shell_function(k, vstr.as_deref()),
                _ => {}
            }
        }
        if init {
            self.finalize();
        }
        self.report_success();
        dbg::fini("BaseShell:expand");
    }

    /// BaseShell:expandMT(vstr): write _ModuleTableNNN_ blocks (build_MT_envT).
    fn expand_mt(&self, vstr: &str) {
        let vv = crate::tools::base64::encode64(vstr);
        let nblks = if vv.is_empty() { 0 } else { (vv.len() - 1) / 512 + 1 };
        let mut t: BTreeMap<String, String> = BTreeMap::new();
        for i in 0..nblks {
            t.insert(format!("_ModuleTable{:03}_", i + 1), vv[i * 512..vv.len().min((i + 1) * 512)].to_string());
        }
        t.insert("_ModuleTable_Sz_".into(), nblks.to_string());
        for (k, v) in &t {
            self.expand_var(k, v, None);
        }
        // Lua counts the Sz entry as a block too, so the first stale block survives.
        for i in t.len() + 1.. {
            let name = format!("_ModuleTable{i:03}_");
            if std::env::var_os(&name).is_none() {
                break;
            }
            self.unset(&name, None);
        }
    }
    /// BaseShell:export_shell_function() (no-op)
    fn export_shell_function(&self, _name: &str, _value: &str) {}
    /// BaseShell:complete() (no-op)
    fn complete(&self, _name: &str, _value: &str) {}
    /// BaseShell:echo(...): text for the user (pager or `echo` lines).
    fn echo(&self, args: &[&str]) {
        echo_quoted(args, |l| l.replace('\'', "'\"'\"'").replace(' ', "' '"));
    }
    /// BaseShell:_echo(...): write args to stderr.
    fn echo_stderr(&self, args: &[&str]) {
        err(&args.concat());
    }
}

/// BaseShell:echo with the line quoting of the shell: `echo '<line>';` per
/// line, or the pager on stderr when LMOD_REDIRECT is "no".
pub fn echo_quoted(args: &[&str], quote: impl Fn(&str) -> String) {
    if cosmic::value("LMOD_REDIRECT").as_deref() == Some("no") {
        echo_pager(args);
        return;
    }
    let mut o = String::new();
    for a in args {
        for line in a.strip_suffix('\n').unwrap_or(a).split('\n') {
            o.push_str(&format!("echo '{}';\n", quote(line)));
        }
    }
    out(&o);
}

/// `pcall(pager, io.stderr, ...)` with LC_ALL unset meanwhile (then set to "C").
pub fn echo_pager(args: &[&str]) {
    std::env::remove_var("LC_ALL");
    crate::pager::pager(&mut ErrSink, &args.concat());
    std::env::set_var("LC_ALL", "C");
}

/// `t.vstr` of a shell function: Some((bash body, csh body)), None = unset.
pub(crate) fn shell_func(t: &ExpandT) -> Option<(String, String)> {
    let tb = t.vstr.as_ref()?.as_tbl()?;
    let get = |i| tb.get(&LKey::Int(i)).map(LVal::to_lua_string).unwrap_or_default();
    Some((get(1), get(2)))
}

/// `gsub(";%s*$","")`
pub(crate) fn strip_semi(s: &str) -> &str {
    let t = s.trim_end_matches(|c: char| c.is_ascii_whitespace() || c == '\x0b');
    t.strip_suffix(';').unwrap_or(s)
}

/// `unwrap_kind`: name inside `kind<...>`.
pub(crate) fn unwrap_kind<'a>(kind: &str, name: &'a str) -> &'a str {
    let pre = format!("{kind}<");
    let mut from = 0;
    while let Some(i) = name[from..].find(&pre) {
        let st = from + i + pre.len();
        if let Some(j) = name[st..].find(['<', '>']) {
            if name.as_bytes()[st + j] == b'>' {
                return &name[st..st + j];
            }
        }
        from += i + 1;
    }
    name // shortcut: Lua errors here; keys from Hub always match.
}

/// BaseShell.isValid(shell_name): Some(canonical name) if known (case sensitive).
pub fn is_valid(shell_name: &str) -> Option<&'static str> {
    Some(match shell_name {
        "sh" => "sh",
        "bash" => "bash",
        "ksh" | "ksh93" | "pdksh" | "mksh" => "ksh",
        "zsh" => "zsh",
        "fish" => "fish",
        "nushell" => "nushell",
        "emacs" | "lisp" => "lisp",
        "csh" => "csh",
        "tcsh" => "tcsh",
        "perl" => "perl",
        "python" => "python",
        "json" => "json",
        "cmake" => "cmake",
        "bare" => "bare",
        "r" | "R" => "r",
        "rc" => "rc",
        "ruby" => "ruby",
        _ => return None,
    })
}

/// BaseShell:build(shell_name): factory; unknown names give Bare.
pub fn build(shell_name: &str) -> Rc<dyn BaseShell> {
    use super::*;
    let name = is_valid(&shell_name.to_lowercase()).unwrap_or("bare");
    let o: Rc<dyn BaseShell> = match name {
        "sh" | "bash" | "ksh" | "zsh" => Rc::new(bash::Bash::new()),
        "fish" => Rc::new(fish::Fish::new()),
        "nushell" => Rc::new(nushell::Nushell::new()),
        "lisp" => Rc::new(lisp::Lisp::new()),
        "csh" | "tcsh" => Rc::new(csh::Csh::new()),
        "perl" => Rc::new(perl::Perl::new()),
        "python" => Rc::new(python::Python::new()),
        "json" => Rc::new(json_shell::Json::new()),
        "cmake" => Rc::new(cmake::CMake::new()),
        "r" => Rc::new(r::R::new()),
        "rc" => Rc::new(rc::Rc::new()),
        "ruby" => Rc::new(ruby::Ruby::new()),
        _ => Rc::new(bare::Bare::new()),
    };
    o.set_active(true);
    o.set_my_name(name);
    o
}

thread_local! {
    static SHELL: RefCell<Option<Rc<dyn BaseShell>>> = const { RefCell::new(None) };
}

/// Global `Shell`. Panics if set_shell was not called.
pub fn shell() -> Rc<dyn BaseShell> {
    SHELL.with(|s| s.borrow().clone().expect("Shell not built"))
}

/// `Shell = BaseShell:build(..)`
pub fn set_shell(s: Rc<dyn BaseShell>) {
    SHELL.with(|c| *c.borrow_mut() = Some(s));
}
