//! Port of tools/Cosmic.lua: the table of Lmod configuration values.
//! Values are Lua values (`LVal`: almost always strings; numbers for isNum
//! entries, a table for LMOD_FILE_IGNORE_PATTERNS) or Lua `false` (`None`). `kind` is where the value
//! was set: "D" default, "C" configure time, "E" env var, or the current
//! `set_key` kind for `assign`.

use crate::lval::LVal;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub value: Option<LVal>,
    pub kind: String,
    pub is_num: bool,
    pub default: Option<LVal>,
    /// The Lua default is nil (entry made by `cosmic:assign`), not false.
    pub default_nil: bool,
}

#[derive(Debug, Default)]
pub struct Cosmic {
    t: BTreeMap<String, Entry>,
    kind: String,
}

/// Arguments of `cosmic:init{...}`. `assign_v` and `default` are
/// `Some(None)` when the Lua table gives them as `false`.
#[derive(Debug, Default, Clone)]
pub struct Init<'a> {
    pub name: &'a str,
    pub env_v: Option<String>,
    pub sed_v: Option<&'a str>,
    pub yn: Option<&'a str>,
    pub assign_v: Option<Option<LVal>>,
    pub default: Option<Option<LVal>>,
    pub no_env: bool,
    pub lower: bool,
    pub is_num: bool,
    pub kind: Option<&'a str>,
}

thread_local! {
    static COSMIC: RefCell<Cosmic> = RefCell::new(Cosmic { t: BTreeMap::new(), kind: "D".into() });
}

/// Run `f` on the singleton (`Cosmic:singleton()`).
pub fn with<R>(f: impl FnOnce(&mut Cosmic) -> R) -> R {
    COSMIC.with(|c| f(&mut c.borrow_mut()))
}

/// `cosmic:value(name)`; panics like Lua (nil index) for unknown names.
pub fn value(name: &str) -> Option<String> {
    with(|c| c.value(name))
}

/// `cosmic:value(name)` for isNum entries.
pub fn value_num(name: &str) -> Option<f64> {
    value(name).and_then(|v| v.trim().parse().ok())
}

/// `cosmic:value(name)` as a Lua value (tables included).
pub fn value_lval(name: &str) -> Option<LVal> {
    with(|c| c.entry(name).and_then(|e| e.value.clone()))
}

/// `cosmic:value(name) == "yes"`.
pub fn yes(name: &str) -> bool {
    value(name).as_deref() == Some("yes")
}

pub fn assign(name: &str, value: Option<String>) {
    with(|c| c.assign(name, value.map(LVal::Str)))
}

fn yes_no(v: &str) -> Option<&'static str> {
    match v {
        "0" | "" | "off" => Some("no"),
        "1" => Some("yes"),
        _ => None,
    }
}

impl Cosmic {
    pub fn init(&mut self, t: Init) {
        let name = t.name;
        let env_v = t.env_v.clone().or_else(|| crate::tools::bytes::var(name).ok());
        let mut kind = t.kind.unwrap_or("D").to_string();
        let sed_v = t.sed_v.unwrap_or("@");
        if !sed_v.starts_with('@') {
            kind = "C".into();
        }
        if env_v.is_some() {
            kind = "E".into();
        }
        let is_num = t.is_num;

        if let Some(yn) = t.yn {
            let default_v = yn.to_lowercase();
            let mut value = env_v.as_deref().unwrap_or(sed_v).to_lowercase();
            if value.starts_with('@') {
                value = default_v.clone();
            }
            let value = yes_no(&value).map(str::to_string).unwrap_or(value);
            let value = if value != "no" { "yes" } else { "no" };
            self.t.insert(name.into(), Entry { value: Some(value.into()), kind, is_num, default: Some(default_v.into()), default_nil: false });
            return;
        }

        let default_nil = t.default.is_none();
        if let Some(Some(assign_v)) = t.assign_v {
            let default_v = t.default.flatten();
            let value = env_v.map(LVal::Str).unwrap_or(assign_v);
            self.t.insert(name.into(), Entry { value: Some(value), kind, is_num, default: default_v, default_nil });
            return;
        }
        if let Some(None) = t.assign_v {
            // assignV = false: value is envV or false.
            let default_v = t.default.flatten();
            self.t.insert(name.into(), Entry { value: env_v.map(LVal::Str), kind, is_num, default: default_v, default_nil });
            return;
        }

        if let Some(default_v) = t.default {
            let mut value = if t.no_env { sed_v.to_string() } else { env_v.unwrap_or_else(|| sed_v.to_string()) };
            if t.lower {
                value = value.to_lowercase();
            }
            let value = yes_no(&value).map(str::to_string).unwrap_or(value);
            let value = if value.starts_with('@') || value == "<empty>" { default_v.clone() } else { Some(LVal::Str(value)) };
            self.t.insert(name.into(), Entry { value, kind, is_num, default: default_v, default_nil: false });
        }
    }

    /// `reportChangesFromDefault`: rows {Name, Where Set, Default, Value}
    /// with two header rows, or empty when nothing changed.
    pub fn report_changes_from_default(&self) -> Vec<[String; 4]> {
        let s = |v: &Option<LVal>| match v {
            None => "false".to_string(),
            Some(LVal::Tbl(_)) => {
                let o = crate::tools::serialize_tbl::Opts::default();
                crate::tools::serialize_tbl::serialize_tbl(&o, v.as_ref().unwrap()).replace('\n', "")
            }
            Some(v) => v.to_lua_string(),
        };
        let mut a = vec![
            ["Name", "Where Set", "Default", "Value"].map(String::from),
            ["----", "---------", "-------", "-----"].map(String::from),
        ];
        for (k, e) in &self.t {
            if e.value != e.default {
                let mut value = s(&e.value);
                if value.is_empty() {
                    value = "<empty>".into();
                }
                a.push([k.clone(), e.kind.clone(), s(&e.default), value]);
            }
        }
        if a.len() < 3 {
            Vec::new()
        } else {
            a
        }
    }

    pub fn assign(&mut self, name: &str, value: Option<LVal>) {
        let kind = self.kind.clone();
        let e = self.t.entry(name.into()).or_insert_with(|| Entry { default_nil: true, ..Default::default() });
        e.value = value;
        e.kind = kind;
    }

    /// `cosmic:get(name, default)`.
    pub fn get(&self, name: &str, value: Option<&str>) -> Option<String> {
        self.t.get(name).and_then(|e| e.value.as_ref().map(LVal::to_lua_string)).or(value.map(str::to_string))
    }

    pub fn value(&self, name: &str) -> Option<String> {
        match self.t.get(name) {
            Some(e) => e.value.as_ref().map(LVal::to_lua_string),
            None => panic!("cosmic:value(): unknown name {name}"),
        }
    }

    pub fn set_entry(&mut self, name: &str, e: Entry) {
        self.t.insert(name.into(), e);
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.t.get(name)
    }

    pub fn default(&self, name: &str) -> Option<LVal> {
        self.t[name].default.clone()
    }

    pub fn changed(&self, name: &str) -> &'static str {
        let e = &self.t[name];
        if e.value == e.default {
            "no"
        } else {
            "yes"
        }
    }

    pub fn get_key(&self) -> &str {
        &self.kind
    }

    pub fn set_key(&mut self, kind: &str) {
        self.kind = kind.into();
    }

    /// All entries in name order (for Configuration reports).
    pub fn entries(&self) -> &BTreeMap<String, Entry> {
        &self.t
    }
}

/// Lua view of a value: string, number (isNum) or false.
pub fn to_lval(e: &Entry) -> LVal {
    match &e.value {
        None => LVal::Bool(false),
        // Integral numbers become Lua integers so Lua 5.4 prints "14", not "14.0".
        Some(LVal::Str(v)) if e.is_num => match v.trim().parse::<f64>() {
            Ok(n) if n == n.trunc() && n.abs() < 1e15 => LVal::Int(n as i64),
            Ok(n) => LVal::Num(n),
            Err(_) => LVal::Bool(false),
        },
        Some(v) => v.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_rules() {
        let mut c = Cosmic { t: BTreeMap::new(), kind: "D".into() };
        c.init(Init { name: "RMOD_T_YN", yn: Some("no"), ..Default::default() });
        assert_eq!(c.value("RMOD_T_YN").as_deref(), Some("no"));
        c.init(Init { name: "RMOD_T_YN2", yn: Some("no"), env_v: Some("1".into()), ..Default::default() });
        assert_eq!(c.value("RMOD_T_YN2").as_deref(), Some("yes"));
        assert_eq!(c.entry("RMOD_T_YN2").unwrap().kind, "E");
        c.init(Init { name: "RMOD_T_D", sed_v: Some("@x@"), default: Some(Some("less".into())), ..Default::default() });
        c.init(Init { name: "RMOD_T_N", is_num: true, default: Some(Some(LVal::Int(14))), assign_v: Some(Some(LVal::Int(14))), ..Default::default() });
        assert_eq!(c.value("RMOD_T_N").as_deref(), Some("14"));
        assert_eq!(c.value("RMOD_T_D").as_deref(), Some("less"));
        c.init(Init { name: "RMOD_T_F", default: Some(None), ..Default::default() });
        assert_eq!(c.value("RMOD_T_F"), None);
        c.init(Init { name: "RMOD_T_E", default: Some(Some("x".into())), env_v: Some("".into()), ..Default::default() });
        assert_eq!(c.value("RMOD_T_E").as_deref(), Some("no"));
        c.set_key("lmodrc");
        c.assign("RMOD_T_D", Some("more".into()));
        c.assign("RMOD_T_N", Some("14".into()));
        let r = c.report_changes_from_default();
        assert_eq!(r[2], ["RMOD_T_D", "lmodrc", "less", "more"].map(String::from));
    }
}
