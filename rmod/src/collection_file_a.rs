//! Port of src/collectionFileA.lua.

use crate::lval::LTbl;

/// One entry of `fileA` built by collectFileA (fixed shape).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileEntry {
    pub sn: String,
    /// `fullName`
    pub full_name: String,
    pub version: String,
    pub fn_: String,
    /// `wV`: weighted version string.
    pub w_v: String,
    /// `pV`: parsed version string.
    pub p_v: String,
    pub mpath: String,
    /// `dotHiddenCanonVs`: set when LMOD_DOT_HIDDEN_LOAD_ALIAS matched.
    pub dot_hidden_canon_vs: Option<String>,
}

/// collectFileA(sn, versionStr, extended_default, v, fileA): append the
/// modulefiles of moduleT entry `v` (`fileT`, `dirT`) that match `version_str`.
pub fn collect_file_a(
    _sn: &str,
    _version_str: Option<&str>,
    _extended_default: &str,
    _v: &LTbl,
    _file_a: &mut Vec<FileEntry>,
) {
    todo!("collectionFileA.lua:collectFileA")
}
