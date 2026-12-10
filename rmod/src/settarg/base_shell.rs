//! Port of settarg/BaseShell.lua, settarg/Bare.lua, settarg/Bash.lua, settarg/Csh.lua.

use crate::tools::string_utils::multi_escaped;
use std::collections::BTreeMap;

/// Settarg output shell (separate from shells::base_shell: only env vars).
pub trait SettargShell {
    /// BaseShell:name()
    fn name(&self) -> &'static str;
    /// <Shell>:expandVar(k, v): None or "" unsets.
    fn expand_var(&self, k: &str, v: Option<&str>);
    /// <Shell>:unset(k)
    fn unset(&self, k: &str);
    /// BaseShell:expand(tbl): _SettargTable_ goes to expand_stt.
    fn expand(&self, tbl: &BTreeMap<String, Option<String>>) {
        for (k, v) in tbl {
            if k == "_SettargTable_" {
                self.expand_stt(v.as_deref().unwrap_or(""));
            } else {
                self.expand_var(k, v.as_deref());
            }
        }
    }
    /// BaseShell:expandSTT(vstr): base64 blocks _SettargTableNNN_.
    fn expand_stt(&self, vstr: &str) {
        let vv = crate::tools::base64::encode64(vstr);
        let blocks: Vec<&str> = vv.as_bytes().chunks(512).map(|c| std::str::from_utf8(c).unwrap()).collect();
        for (i, b) in blocks.iter().enumerate() {
            self.expand_var(&format!("_SettargTable{:03}_", i + 1), Some(b));
        }
        self.expand_var("_SettargTable_Sz_", Some(&blocks.len().to_string()));
        let nblks = (vv.len().max(1) - 1) / 512 + 1;
        for i in nblks + 1.. {
            let name = format!("_SettargTable{i:03}_");
            if std::env::var_os(&name).is_none() {
                break;
            }
            self.unset(&name);
        }
    }
    /// BaseShell:getMT(): decoded _ModuleTable_ from env.
    fn get_mt(&self) -> Option<String> {
        crate::settarg::utils::get_chunked("_ModuleTable")
    }
}

/// BaseShell.build(shell_name): sh/bash/zsh, csh/tcsh, else Bare.
pub fn build(shell_name: &str) -> Box<dyn SettargShell> {
    match shell_name.rsplit('/').next().unwrap_or("") {
        "sh" | "bash" | "zsh" => Box::new(Bash),
        "csh" | "tcsh" => Box::new(Csh),
        _ => Box::new(Bare),
    }
}

/// settarg/Bare.lua
pub struct Bare;
impl SettargShell for Bare {
    fn name(&self) -> &'static str {
        "bare"
    }
    fn expand_var(&self, _k: &str, _v: Option<&str>) {
        unreachable!("Bare overrides expand")
    }
    fn unset(&self, _k: &str) {
        unreachable!("Bare overrides expand")
    }
    /// Bare:expand(): BeautifulTbl of k "v" to stdout.
    // shortcut: Lua Bare.lua crashes on false (unset) values; here they are skipped.
    fn expand(&self, tbl: &BTreeMap<String, Option<String>>) {
        let rows: Vec<Vec<String>> = tbl.iter().filter_map(|(k, v)| Some(vec![k.clone(), format!("\"{}\"", v.as_ref()?)])).collect();
        let len = crate::tools::column_table::lua_len;
        if let Some(t) = crate::tools::beautiful_tbl::beautiful_tbl(&rows, "", 0, false, len) {
            println!("{t}");
        }
    }
}

/// settarg/Bash.lua
pub struct Bash;
impl SettargShell for Bash {
    fn name(&self) -> &'static str {
        "bash"
    }
    fn expand_var(&self, k: &str, v: Option<&str>) {
        match v {
            None | Some("") => self.unset(k),
            Some(v) => print!("{k}={};\nexport {k};\n", multi_escaped(v)),
        }
    }
    fn unset(&self, k: &str) {
        print!("unset {k};\n");
    }
}

/// settarg/Csh.lua
pub struct Csh;
impl SettargShell for Csh {
    fn name(&self) -> &'static str {
        "csh"
    }
    fn expand_var(&self, k: &str, v: Option<&str>) {
        match v {
            None | Some("") => self.unset(k),
            Some(v) => print!("setenv {k} '{v}';\n"),
        }
    }
    fn unset(&self, k: &str) {
        print!("unsetenv {k};\n");
    }
}
