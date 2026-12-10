//! Port of src/Exec.lua.

use std::cell::RefCell;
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
    pub fn register(&mut self, _args: &[String]) {
        todo!("Exec.lua:register")
    }

    /// Exec:expand(): write each command to stdout with ";\n".
    pub fn expand(&self) {
        todo!("Exec.lua:expand")
    }
}
