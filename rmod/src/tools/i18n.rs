//! Port of tools/i18n/*.lua plus `build_i18n_messages()` from src/utils.lua.
//! Message files (messageDir/*.lua, LMOD_SITE_MSG_FILE) are Lua; they are
//! run in omnilua and their `{ <locale> = { key = text } }` table is stored.

use crate::lval::{LTbl, LVal};
use crate::tools::cosmic;
use crate::tools::lua_pattern::gsub_fn;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
struct Store {
    loaded: bool,
    /// locale -> key -> text. shortcut: plural tables are not supported
    /// (no message file uses them); add if a site file needs them.
    t: BTreeMap<String, BTreeMap<String, String>>,
    locale: String,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store { locale: "en".into(), ..Default::default() });
}

/// Build message args: `msg_args(&[("name", "gcc".into())])`.
pub fn msg_args(kv: &[(&str, LVal)]) -> LTbl {
    kv.iter().map(|(k, v)| ((*k).into(), v.clone())).collect()
}

/// `i18n.loadFile(path)`: run the file and merge its table.
pub fn load_file(path: &str) -> Result<(), String> {
    let lua = crate::lua::host::new_lua();
    let src = crate::utils::read_lua_file(path).map_err(|e| format!("{path}: {e}"))?;
    let v: omnilua::Value = lua.load(src).set_name(format!("@{path}")).eval().map_err(|e| e.to_string())?;
    let Some(LVal::Tbl(t)) = crate::lua::bridge::to_lval(&v) else {
        let got = match v {
            omnilua::Value::Nil => "nil",
            omnilua::Value::Boolean(_) => "boolean",
            omnilua::Value::Integer(_) | omnilua::Value::Number(_) => "number",
            omnilua::Value::String(_) => "string",
            omnilua::Value::Function(_) => "function",
            _ => "userdata",
        };
        return Err(format!("{path}: bad argument #1 to 'pairs' (table expected, got {got})"));
    };
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        for (loc, msgs) in t {
            let (crate::lval::LKey::Str(loc), LVal::Tbl(msgs)) = (loc, msgs) else { continue };
            let m = s.t.entry(loc).or_default();
            for (k, v) in msgs {
                if let (crate::lval::LKey::Str(k), LVal::Str(v)) = (k, v) {
                    m.insert(k, v);
                }
            }
        }
    });
    Ok(())
}

pub fn set_locale(locale: &str) {
    STORE.with(|s| s.borrow_mut().locale = locale.into());
}

/// `build_i18n_messages()`: load en, then LMOD_LANG, then the site file.
/// Lua reloads on every call, so a later LMOD_SITE_MSG_FILE (lmod_config.lua) is seen.
pub fn build_i18n_messages() {
    let dir = format!("{}/messageDir", crate::my_globals::project_dir().display());
    let en = format!("{dir}/en.lua");
    if !std::path::Path::new(&en).is_file() {
        eprintln!("Unable to open English message file: {en}");
        crate::utils::os_exit(1);
    }
    if let Err(e) = load_file(&en) {
        eprintln!("{e}");
        crate::utils::os_exit(1);
    }
    // Lua i18n.loadFile asserts: a bad message file stops Lmod.
    let load_or_exit = |f: &str| {
        if let Err(e) = load_file(f) {
            eprintln!("{e}");
            crate::utils::os_exit(1);
        }
    };
    let mut lang = cosmic::value("LMOD_LANG").unwrap_or_else(|| "en".into());
    if lang != "en" {
        let f = format!("{dir}/{lang}.lua");
        if std::path::Path::new(&f).is_file() {
            load_or_exit(&f);
        } else {
            lang = "en".into();
        }
    }
    if let Some(site) = cosmic::value("LMOD_SITE_MSG_FILE").filter(|f| std::path::Path::new(f).is_file()) {
        lang = "site".into();
        load_or_exit(&site);
    }
    set_locale(&lang);
    STORE.with(|s| s.borrow_mut().loaded = true);
}

/// `variants.fallbacks(locale, "en")`.
fn fallbacks(locale: &str) -> Vec<String> {
    let ancestry = |l: &str| {
        let mut acc = String::new();
        let mut r: Vec<String> = Vec::new();
        for part in l.split('-').filter(|p| !p.is_empty()) {
            acc = if acc.is_empty() { part.to_string() } else { format!("{acc}-{part}") };
            r.push(acc.clone());
        }
        r.reverse();
        r
    };
    let fb = "en";
    if locale == fb || locale.starts_with(&format!("{fb}-")) {
        return ancestry(locale);
    }
    if fb.starts_with(&format!("{locale}-")) {
        return ancestry(fb);
    }
    let mut a = ancestry(locale);
    a.extend(ancestry(fb));
    a
}

/// interpolate.lua: `%{key}` -> tostring(data[key]); `%%{` is kept.
pub fn interpolate(pattern: &str, data: &LTbl) -> String {
    gsub_fn(pattern, "(.?)%%{%s*(.-)%s*}", None, |_, caps| {
        let prev = caps[0].as_str();
        if prev == "%" {
            return None;
        }
        let v = data.get(&caps[1].as_str().into()).map_or("nil".into(), |v| v.to_lua_string());
        Some(prev + &v)
    })
    .0
}

/// `i18n(key, data)`: the translated, interpolated text, or `data.default`.
pub fn i18n(key: &str, data: &LTbl) -> Option<String> {
    // Rmod has no explicit load before the first message, so load lazily.
    if !STORE.with(|s| s.borrow().loaded) {
        build_i18n_messages();
    }
    let text = STORE.with(|s| {
        let s = s.borrow();
        let locale = data.get(&"locale".into()).and_then(|v| v.as_str()).unwrap_or(&s.locale).to_string();
        fallbacks(&locale).iter().find_map(|l| s.t.get(l).and_then(|m| m.get(key)).cloned())
    });
    match text {
        Some(t) => Some(interpolate(&t, data)),
        None => data.get(&"default".into()).map(|v| v.to_lua_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_from_message_dir() {
        crate::my_globals::init_cosmic();
        let t = i18n("errTitle", &LTbl::new()).unwrap();
        assert_eq!(t, "Lmod has detected the following error: ");
        let t = i18n("ml_opt", &msg_args(&[("v", "-x".into())])).unwrap();
        assert!(t.starts_with("Option: \"-x\" is unknown."));
        assert_eq!(i18n("no_such_key", &LTbl::new()), None);
        assert_eq!(interpolate("a %{x} b %{ y } %%{z}", &msg_args(&[("x", LVal::Int(3))])), "a 3 b nil %%{z}");
        assert_eq!(fallbacks("de"), ["de", "en"]);
    }
}
