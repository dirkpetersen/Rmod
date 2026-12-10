//! Port of tools/MF_Base.lua.

use crate::tools::dbg;
use crate::tools::lua_pattern::{find, gsub};
use crate::tools::string_utils::trim;
use crate::utils::path2path_a;
use std::collections::{BTreeMap, BTreeSet};

/// Env table: name -> value.
pub type EnvT = BTreeMap<String, String>;

/// convertSh2MF resultT: block name (Vars, Aliases, Funcs, Complete,
/// ExportFuncs) -> (old, new) raw text blocks.
pub type ResultT = BTreeMap<String, (String, String)>;

/// MF_Base: writer of one modulefile syntax (Lua or TCL).
pub trait MfBase {
    /// MF_Base:name()
    fn name(&self) -> &'static str;
    /// setenv(k, v) line.
    fn setenv(&self, k: &str, v: &str) -> String;
    /// prepend_path(k, v) line.
    fn prepend_path(&self, k: &str, v: &str) -> String;
    /// append_path(k, v) line.
    fn append_path(&self, k: &str, v: &str) -> String;
    /// alias(k, v) line.
    fn alias(&self, k: &str, v: &str) -> String;
    /// shell_function(k, v) line.
    fn shell_function(&self, k: &str, v: &str) -> String;
    /// MF_Base:complete(shellName, name, value): base returns nil.
    fn complete(&self, _shell_name: &str, _name: &str, _value: &str) -> Option<String> {
        None
    }
    /// export_shell_function(k) line.
    fn export_shell_function(&self, k: &str) -> String;
    /// MF_Base:header(): base returns nil.
    fn header(&self) -> Option<String> {
        None
    }

    /// MF_Base:process(shellName, ignoreT, resultT) -> modulefile lines.
    /// The Vars and ExportFuncs blocks are Lua code that sets the globals
    /// `oldEnvT` and `envT`.
    fn process(&self, shell_name: &str, ignore_t: &BTreeSet<String>, result_t: &ResultT) -> Vec<String> {
        dbg::start(&["MF_Base:process(shellName, ignoreT, resultT)"]);
        let mut a = Vec::new();
        let blk = |name: &str| result_t.get(name).cloned().unwrap_or_default();

        let (old, new) = blk("Vars");
        safe_eval("oldEnvT", &old);
        safe_eval("envT", &new);
        let (old_env_t, env_t) = (lua_env_t("oldEnvT"), lua_env_t("envT"));
        self.process_vars(ignore_t, &old_env_t, &env_t, &mut a);

        let (old, new) = blk("Aliases");
        self.process_aliases(shell_name, &old, &new, &mut a);
        let (old, new) = blk("Funcs");
        self.process_funcs(shell_name, &old, &new, &mut a);
        let (old, new) = blk("Complete");
        self.process_complete(shell_name, &old, &new, &mut a);

        let (old, new) = blk("ExportFuncs");
        safe_eval("oldEnvT", &old);
        safe_eval("envT", &new);
        let (old_env_t, env_t) = (lua_env_t("oldEnvT"), lua_env_t("envT"));
        self.process_export_funcs(shell_name, &old_env_t, &env_t, &mut a);

        dbg::fini("MF_Base:process");
        a
    }
    /// MF_Base:processAliases(shellName, old, new, a)
    fn process_aliases(&self, shell_name: &str, old: &str, new: &str, a: &mut Vec<String>) {
        dbg::start(&["MF_Base:processAliases(shellName, old, new, a)"]);
        let old_alias_t = extract_aliases(shell_name, old);
        for (k, v) in extract_aliases(shell_name, new) {
            if old_alias_t.get(&k) != Some(&v) {
                a.push(self.alias(&k, &v));
            }
        }
        dbg::fini("MF_Base:processAliases");
    }
    /// MF_Base:processFuncs(shellName, old, new, a)
    fn process_funcs(&self, shell_name: &str, old: &str, new: &str, a: &mut Vec<String>) {
        dbg::start(&["MF_Base:processFuncs(shellName, old, new, a)"]);
        if !matches!(shell_name, "bash" | "zsh" | "ksh") {
            return;
        }
        let old_func_t = extract_funcs(old);
        for (k, v) in extract_funcs(new) {
            if old_func_t.get(&k) != Some(&v) {
                a.push(self.shell_function(&k, &v));
            }
        }
        dbg::fini("MF_Base:processFuncs");
    }
    /// MF_Base:processComplete(shellName, old, new, a)
    fn process_complete(&self, shell_name: &str, old: &str, new: &str, a: &mut Vec<String>) {
        dbg::start(&["MF_Base:processComplete(shellName, old, new, a)"]);
        if !matches!(shell_name, "bash" | "tcsh") {
            return;
        }
        let old_complete_t = extract_complete(shell_name, old);
        for (k, v) in extract_complete(shell_name, new) {
            if old_complete_t.get(&k) != Some(&v) {
                // a[#a+1] = nil is a no-op in Lua.
                a.extend(self.complete(shell_name, &k, &v));
            }
        }
        dbg::fini("MF_Base:processComplete");
    }
    /// MF_Base:processExportFuncs(shellName, oldEnvT, envT, a)
    fn process_export_funcs(&self, _shell_name: &str, old_env_t: &EnvT, env_t: &EnvT, a: &mut Vec<String>) {
        dbg::start(&["MF_Base:processExportFuncs(ignoreT, oldEnvT, envT, a)"]);
        for k in env_t.keys() {
            if !old_env_t.contains_key(k) {
                // shortcut: Lua fails on a key without BASH_FUNC_..%% (nil var); we pass "".
                let var = find(k, "BASH_FUNC_([^%%]+)%%", 1, false).map(|(_, _, c)| c[0].as_str()).unwrap_or_default();
                a.push(self.export_shell_function(&var));
            }
        }
        dbg::fini("MF_Base:processExportFuncs");
    }
    /// MF_Base:processVars(ignoreT, oldEnvT, envT, a)
    fn process_vars(&self, ignore_t: &BTreeSet<String>, old_env_t: &EnvT, env_t: &EnvT, a: &mut Vec<String>) {
        dbg::start(&["MF_Base:processVars(ignoreT, oldEnvT, envT, a)"]);
        // Include the "#%Module" magic string for TCL modulefiles.
        a.extend(self.header());

        for (k, v) in env_t {
            if ignore_t.contains(k) || k.starts_with("_ModuleTable") {
                continue;
            }
            let Some(old_v) = old_env_t.get(k) else {
                a.push(self.setenv(k, v));
                continue;
            };
            let old_a = path2path_a(Some(old_v), ":", false);
            let new_a = path2path_a(Some(v), ":", false);
            let old_t: BTreeSet<&String> = old_a.iter().collect();

            // first index of newA in oldA
            let Some(idx) = new_a.iter().position(|p| old_t.contains(p)) else {
                a.push(self.setenv(k, v));
                continue;
            };
            let mut pre_a = Vec::new();
            let mut app_a = Vec::new();
            for (i, path) in new_a.iter().enumerate() {
                if !old_t.contains(path) {
                    if i <= idx {
                        pre_a.push(path);
                    } else {
                        app_a.push(path);
                    }
                }
            }
            for p in pre_a.iter().rev() {
                a.push(self.prepend_path(k, p));
            }
            for p in &app_a {
                a.push(self.append_path(k, p));
            }
        }
        dbg::fini("MF_Base:processVars");
    }
}

/// MF_Base.build(kind): "tcl" -> MF_TCL, else MF_Lua.
pub fn build(kind: Option<&str>) -> Box<dyn MfBase> {
    match kind.unwrap_or("").to_lowercase().as_str() {
        "tcl" => Box::new(crate::tools::mf_tcl::MfTcl),
        _ => Box::new(crate::tools::mf_lua::MfLua),
    }
}

/// l_safe_eval(name, s): run `s` as global Lua code; exit(1) on errors.
fn safe_eval(name: &str, s: &str) {
    use std::io::Write;
    let err = crate::lua::sandbox::with_lua(|lua| match lua.load(s).into_function() {
        Err(e) => Some(format!("{name}: Syntax error: {e}\n")),
        Ok(f) => f.call::<_, ()>(()).err().map(|e| format!("{name}: run error: {e}\n")),
    });
    if let Some(msg) = err {
        let _ = write!(std::io::stderr(), "{msg}{s}\n");
        crate::utils::os_exit(1);
    }
}

/// Read the Lua global table `name` as an env table.
fn lua_env_t(name: &str) -> EnvT {
    crate::lua::sandbox::with_lua(|lua| match lua.globals().get::<_, omnilua::Value>(name) {
        Ok(omnilua::Value::Table(t)) => crate::lua::bridge::table_to_ltbl(&t)
            .into_iter()
            .filter_map(|(k, v)| match k {
                crate::lval::LKey::Str(k) => Some((k, v.to_lua_string())),
                _ => None,
            })
            .collect(),
        _ => EnvT::new(),
    })
}

/// Byte slice `s:sub(i, j)` with 1-based inclusive bounds.
fn sub(s: &str, i: usize, j: usize) -> String {
    let b = s.as_bytes();
    let j = j.min(b.len());
    if i < 1 || i > j {
        return String::new();
    }
    String::from_utf8_lossy(&b[i - 1..j]).into_owned()
}

/// l_extractAliases(shellName, aliases)
fn extract_aliases(shell_name: &str, aliases: &str) -> BTreeMap<String, String> {
    let (name_patt, trailing_patt) = match shell_name {
        "bash" => ("alias ([a-zA-Z0-9_.?']+)='", "'\n"),
        "tcsh" => ("([a-zA-Z0-9_.?']+)\t%(?", "%)?\n"),
        "zsh" | "ksh" => ("([a-zA-Z0-9_.?']+)='", "'\n"),
        // shortcut: Lua fails on an unknown shell (nil index); we find no aliases.
        _ => return BTreeMap::new(),
    };
    let mut alias_t = BTreeMap::new();
    let mut aliases = aliases.to_string();
    while let Some((_, ie, c)) = find(&aliases, name_patt, 1, false) {
        let Some((js, je, _)) = find(&aliases, trailing_patt, ie as i64 + 1, false) else { break };
        alias_t.insert(c[0].as_str(), sub(&aliases, ie + 1, js - 1));
        aliases = sub(&aliases, je + 1, aliases.len());
    }
    alias_t
}

/// l_extractFuncs(shellName, funcs) (bash, zsh and ksh share the patterns).
fn extract_funcs(funcs: &str) -> BTreeMap<String, String> {
    let mut func_t = BTreeMap::new();
    let mut funcs = funcs.to_string();
    while let Some((_, ie, c)) = find(&funcs, "([-a-zA-Z0-9_.?']+) ?%(%)%s+({)", 1, false) {
        let Some((js, je, _)) = find(&funcs, "\n(})\n", ie as i64 + 1, false) else { break };
        func_t.insert(c[0].as_str(), sub(&funcs, ie + 1, js));
        funcs = sub(&funcs, je + 1, funcs.len());
    }
    func_t
}

/// l_extractComplete(shellName, complete)
fn extract_complete(shell_name: &str, complete: &str) -> BTreeMap<String, String> {
    let (name_patt, front_patt, body_patt) = match shell_name {
        "bash" => ("([a-zA-Z0-9_.?']+)$", "^complete  *", "(.*)"),
        _ => ("^([a-zA-Z0-9_.?']+) ", "", "'([^']*)'"),
    };
    let mut complete_t = BTreeMap::new();
    let mut complete = complete.to_string();
    while let Some(is) = complete.find('\n') {
        let mut s = complete[..is].to_string();
        complete = complete[is + 1..].to_string();
        if !front_patt.is_empty() {
            s = gsub(&s, front_patt, "");
        }
        // shortcut: Lua fails on a line without a name; we skip it.
        let Some((is, ie, c)) = find(&s, name_patt, 1, false) else { continue };
        let nm = c[0].as_str();
        let s = trim(&format!("{}{}", sub(&s, 1, is - 1), sub(&s, ie + 1, s.len())));
        match find(&s, body_patt, 1, false) {
            Some((_, _, c)) => complete_t.insert(nm, c[0].as_str()),
            None => complete_t.remove(&nm),
        };
    }
    complete_t
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// Run MF_Base methods in real Lua 5.1 (from the repo root) and return stdout.
    fn lua(code: &str) -> Option<String> {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let prog = format!(
            "package.path='src/?.lua;tools/?.lua;'..package.path\n\
             require('posix'); require('strict'); require('pairsByKeys'); require('utils'); require('inherits')\n\
             MF_Base = require('MF_Base')\n{code}"
        );
        let out = Command::new("lua").arg("-e").arg(prog).current_dir(root).output().ok()?;
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(String::from_utf8(out.stdout).unwrap())
    }

    fn lines(kind: &str, f: impl Fn(&dyn MfBase, &mut Vec<String>)) -> String {
        let mut a = Vec::new();
        f(build(Some(kind)).as_ref(), &mut a);
        a.iter().map(|l| format!("{l}\n")).collect()
    }

    #[test]
    fn writers_and_process_match_lua() {
        let old_env = r#"oldEnvT={PATH="/a:/b", FOO="1", KEEP="x", _ModuleTable_="y"}"#;
        let new_env = r#"envT={PATH="/p1:/p0:/a:/b:/c", FOO="2", KEEP="x", NEW='q"u\\o', IGN="1", _ModuleTable_="z"}"#;
        let aliases = ("alias ll='ls -l'\nalias x='old'\n", "alias ll='ls -l'\nalias x='new'\nalias y='why'\n");
        let funcs = ("", "foo () \n{ \n    echo hi\n}\nbar () \n{ \n    echo bar\n}\n");
        let complete = ("", "complete -F _foo foo\ncomplete -o default -F _bar bar\n");
        let export = ("oldEnvT={A='1'}", "envT={A='1', ['BASH_FUNC_foo%%']='() { echo; }'}");
        for kind in ["Lua", "tcl"] {
            let code = format!(
                "local mf = MF_Base.build('{kind}')\n\
                 local a = mf:process('bash', {{IGN=true}}, {{Vars={{[==[{old_env}]==],[==[{new_env}]==]}},\n\
                   Aliases={{[==[{}]==],[==[{}]==]}}, Funcs={{[==[{}]==],[==[{}]==]}},\n\
                   Complete={{[==[{}]==],[==[{}]==]}}, ExportFuncs={{[==[{}]==],[==[{}]==]}}}})\n\
                 io.write(mf:name(),'\\n',table.concat(a,'\\n'),'\\n')",
                aliases.0, aliases.1, funcs.0, funcs.1, complete.0, complete.1, export.0, export.1
            );
            let Some(want) = lua(&code) else { return };
            let rt: ResultT = [
                ("Vars", (old_env, new_env)),
                ("Aliases", aliases),
                ("Funcs", funcs),
                ("Complete", complete),
                ("ExportFuncs", export),
            ]
            .into_iter()
            .map(|(k, (a, b))| (k.to_string(), (a.to_string(), b.to_string())))
            .collect();
            let ignore: BTreeSet<String> = ["IGN".to_string()].into();
            let got = lines(kind, |mf, a| {
                a.push(mf.name().to_string());
                a.extend(mf.process("bash", &ignore, &rt));
            });
            assert_eq!(got, want, "kind {kind}");
        }
    }

    #[test]
    fn tcsh_aliases_and_complete_match_lua() {
        let old = "ll\t(ls -l)\n";
        let new = "ll\t(ls -l)\nla\t(ls -a)\nz\tzap\n";
        let cold = "";
        let cnew = "foo 'n/*/f/'\nbar  'c/-/(a b)/'\n";
        let code = format!(
            "local mf = MF_Base.build('lua'); local a = {{}}\n\
             mf:processAliases('tcsh', [==[{old}]==], [==[{new}]==], a)\n\
             mf:processComplete('tcsh', [==[{cold}]==], [==[{cnew}]==], a)\n\
             io.write(table.concat(a,'\\n'),'\\n')"
        );
        let Some(want) = lua(&code) else { return };
        let got = lines("lua", |mf, a| {
            mf.process_aliases("tcsh", old, new, a);
            mf.process_complete("tcsh", cold, cnew, a);
        });
        assert_eq!(got, want);
    }
}
