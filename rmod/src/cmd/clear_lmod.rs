//! Port of src/clearLMOD_cmd.in.lua.

pub fn main(_args: Vec<String>) -> i32 {
    todo!("clearLMOD_cmd.in.lua:main")
}

/// Per-shell writers chosen by --shell: (unset alias/func, setenv/unsetenv).
/// bash_unset/csh_unset/python_unset and bash_export/csh_setenv/python_setenv.
fn writers(_shell: &str) -> (fn(&str), fn(&str, &str)) {
    todo!("clearLMOD_cmd.in.lua:main shellTbl")
}
