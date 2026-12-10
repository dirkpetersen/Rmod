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
    pub fn display(&self, _de_slash: bool) -> String {
        todo!("TargValue.lua:display")
    }
}
