//! Port of src/Exec.lua.

use crate::tools::lua_pattern::gsub;
use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

/// Exec singleton: shell commands to run after the module command.
#[derive(Debug, Default)]
pub struct Exec {
    /// `a`: registered command strings.
    pub a: Vec<String>,
}

thread_local! {
    static S_EXEC: Rc<RefCell<Exec>> = Rc::new(RefCell::new(Exec::default()));
}

impl Exec {
    /// Exec:exec(): the singleton.
    pub fn singleton() -> Rc<RefCell<Exec>> {
        S_EXEC.with(|e| e.clone())
    }

    /// Exec:register(...): store command strings (Lua skips nil/false args).
    pub fn register(&mut self, args: &[String]) {
        self.a.extend(args.iter().cloned());
    }

    /// Exec:expand(): write each command to stdout with ";\n".
    pub fn expand(&self) {
        let mut out = std::io::stdout();
        for v in &self.a {
            let _ = out.write_all(&crate::tools::bytes::encode(&format!("{};\n", gsub(v, ";%s*$", ""))));
        }
    }
}
