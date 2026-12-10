//! Port of src/cmdfuncs.lua.
//!
//! One function per user command of `lmodCmdA` in src/lmod.in.lua.
//! `args` are the user args after the command name (`optionTbl.pargs`).

/// Avail(...): `module avail`.
pub fn avail(_args: &[String]) {
    todo!("cmdfuncs.lua:Avail")
}

/// Category(...): `module category`.
pub fn category(_args: &[String]) {
    todo!("cmdfuncs.lua:Category")
}

/// Overview(...): `module overview`.
pub fn overview(_args: &[String]) {
    todo!("cmdfuncs.lua:Overview")
}

/// Help(...): `module help`. lmod.in.lua also calls it with no args.
pub fn help(_args: &[String]) {
    todo!("cmdfuncs.lua:Help")
}

/// IsAvail(...): `module is-avail`.
pub fn is_avail(_args: &[String]) {
    todo!("cmdfuncs.lua:IsAvail")
}

/// IsLoaded(...): `module is-loaded`.
pub fn is_loaded(_args: &[String]) {
    todo!("cmdfuncs.lua:IsLoaded")
}

/// Keyword(...): `module keyword`.
pub fn keyword(_args: &[String]) {
    todo!("cmdfuncs.lua:Keyword")
}

/// LastError(): `module last-error`.
pub fn last_error(_args: &[String]) {
    todo!("cmdfuncs.lua:LastError")
}

/// List(...): `module list`.
pub fn list(_args: &[String]) {
    todo!("cmdfuncs.lua:List")
}

/// Load_Try(...): `module try-load`.
pub fn load_try(_args: &[String]) {
    todo!("cmdfuncs.lua:Load_Try")
}

/// Load_Usr(...): `module load`.
pub fn load_usr(_args: &[String]) {
    todo!("cmdfuncs.lua:Load_Usr")
}

/// Purge_Usr(): `module purge`.
pub fn purge_usr(_args: &[String]) {
    todo!("cmdfuncs.lua:Purge_Usr")
}

/// purgeFlg(): true while a purge is running (also used by Hub:unload).
pub fn purge_flg() -> bool {
    todo!("cmdfuncs.lua:purgeFlg")
}

/// Refresh(): `module refresh`.
pub fn refresh(_args: &[String]) {
    todo!("cmdfuncs.lua:Refresh")
}

/// Reset(msg): `module reset`.
pub fn reset(_args: &[String]) {
    todo!("cmdfuncs.lua:Reset")
}

/// CollectionLst(collection): `module describe`.
pub fn collection_lst(_args: &[String]) {
    todo!("cmdfuncs.lua:CollectionLst")
}

/// GetDefault(collection): `module getdefault`.
pub fn get_default(_args: &[String]) {
    todo!("cmdfuncs.lua:GetDefault")
}

/// Restore(collection): `module restore`.
pub fn restore(_args: &[String]) {
    todo!("cmdfuncs.lua:Restore")
}

/// Save(...): `module save`.
pub fn save(_args: &[String]) {
    todo!("cmdfuncs.lua:Save")
}

/// SaveList(...): `module savelist`.
pub fn save_list(_args: &[String]) {
    todo!("cmdfuncs.lua:SaveList")
}

/// SearchCmd(...): `module search`.
pub fn search_cmd(_args: &[String]) {
    todo!("cmdfuncs.lua:SearchCmd")
}

/// Show(...): `module show`.
pub fn show(_args: &[String]) {
    todo!("cmdfuncs.lua:Show")
}

/// SpiderCmd(...): `module spider`.
pub fn spider_cmd(_args: &[String]) {
    todo!("cmdfuncs.lua:SpiderCmd")
}

/// Swap(...): `module swap`.
pub fn swap(_args: &[String]) {
    todo!("cmdfuncs.lua:Swap")
}

/// TableList(): `module tablelist`.
pub fn table_list(_args: &[String]) {
    todo!("cmdfuncs.lua:TableList")
}

/// Disable(...): `module disable`.
pub fn disable(_args: &[String]) {
    todo!("cmdfuncs.lua:Disable")
}

/// Update(): `module update` / `reload`.
pub fn update(_args: &[String]) {
    todo!("cmdfuncs.lua:Update")
}

/// Use(...): `module use` (`use` is a Rust keyword).
pub fn use_(_args: &[String]) {
    todo!("cmdfuncs.lua:Use")
}

/// UnUse(...): `module unuse`.
pub fn un_use(_args: &[String]) {
    todo!("cmdfuncs.lua:UnUse")
}

/// UnLoad(...): `module unload`.
pub fn un_load(_args: &[String]) {
    todo!("cmdfuncs.lua:UnLoad")
}

/// Whatis(...): `module whatis`.
pub fn whatis(_args: &[String]) {
    todo!("cmdfuncs.lua:Whatis")
}
