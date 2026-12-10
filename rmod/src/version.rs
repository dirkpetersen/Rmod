//! Port of src/Version.lua.

/// Rmod release version.
pub const RMOD_VERSION: &str = "0.9.5.1";

pub fn branch() -> &'static str {
    "main"
}
pub fn branch_str() -> String {
    let s = branch();
    if s == "main" { String::new() } else { format!("[branch: {s}]") }
}
pub fn tag() -> &'static str {
    "9.5.1"
}
/// The git describe string, empty when it equals the tag.
pub fn git() -> String {
    let s = "9.5.1";
    if s == tag() { String::new() } else { format!("({s})") }
}
pub fn date() -> &'static str {
    "2026-11-30 16:33 -06:00"
}
/// "9.5.1 2026-11-30 16:33 -06:00": tag, git, branch and date, blanks dropped.
pub fn name() -> String {
    [tag().to_string(), git(), branch_str(), date().to_string()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
