//! Port of settarg/TargValue.lua.

/// TargValue: a plain value or a module (sn, version).
#[derive(Clone, Debug, PartialEq)]
pub enum TargValue {
    Value(String),
    /// version None when the fullName has no version part.
    Module { sn: String, version: Option<String> },
}

impl TargValue {
    /// TargValue:display(de_slash): "sn/version" (or "sn-version") or the value.
    pub fn display(&self, de_slash: bool) -> String {
        match self {
            TargValue::Value(v) => v.clone(),
            // Lua errors on a module without version; settarg prints the bare name instead.
            TargValue::Module { sn, version: None } => sn.clone(),
            TargValue::Module { sn, version: Some(v) } => {
                let s = format!("{sn}/{v}");
                if de_slash {
                    s.replace('/', "-")
                } else {
                    s
                }
            }
        }
    }
}

/// display() of a TargTbl entry; None (Lua false) shows as "".
pub fn display_opt(v: &Option<TargValue>, de_slash: bool) -> String {
    v.as_ref().map_or(String::new(), |v| v.display(de_slash))
}
