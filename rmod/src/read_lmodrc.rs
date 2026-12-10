//! Port of src/ReadLmodRC.lua.

use crate::lval::LTbl;
use std::cell::RefCell;
use std::rc::Rc;

/// One `scDescriptT` entry of an lmodrc.lua file.
#[derive(Debug, Clone)]
pub struct ScDescript {
    pub dir: String,
    pub timestamp: Option<String>,
}

/// ReadLmodRC singleton: merged lmodrc.lua data.
#[derive(Debug, Clone, Default)]
pub struct ReadLmodRC {
    /// Merged `propT` (free-form, serialized by `module --config`).
    prop_t: LTbl,
    sc_descript_t: Vec<ScDescript>,
    rc_file_a: Vec<String>,
}

thread_local! {
    static S_CLASS_OBJ: RefCell<Option<Rc<RefCell<ReadLmodRC>>>> = const { RefCell::new(None) };
}

/// l_buildRC: run each lmodrc.lua that exists (in the VM globals, like
/// `assert(loadfile(f))()`) and merge its `propT` and `scDescriptT`.
fn l_build_rc() -> ReadLmodRC {
    use crate::tools::file_ops::path_join;
    use crate::tools::{cosmic, dbg};
    dbg::start(&["l_buildRC(self)"]);
    let cmd_dir = crate::my_globals::cmd_dir();
    let config_dir = cosmic::value("LMOD_CONFIG_DIR").unwrap_or_default();
    let mut rc_file_a = vec![
        path_join(&[&cmd_dir, "../init/lmodrc.lua"]),
        path_join(&[&cmd_dir, "../../etc/lmodrc.lua"]),
        path_join(&[&config_dir, "lmodrc.lua"]),
        "/etc/lmodrc.lua".to_string(),
        path_join(&[&crate::tools::bytes::var("HOME").unwrap_or_default(), ".lmodrc.lua"]),
    ];
    let lmodrc_env = cosmic::value("LMOD_RC").unwrap_or_default();
    if !lmodrc_env.is_empty() {
        rc_file_a.extend(crate::tools::string_utils::split(&lmodrc_env, ":"));
    }
    let mut o = ReadLmodRC::default();
    crate::lua::sandbox::with_lua(|lua| {
        let g = lua.globals();
        // declare("propT", false); declare("scDescriptT", false)
        let _ = g.raw_set("propT", false);
        let _ = g.raw_set("scDescriptT", false);
        for f in rc_file_a {
            if std::fs::File::open(crate::tools::bytes::path(&f)).is_err() {
                continue;
            }
            crate::utils::run_lua_file(lua, &f);
            // Lua l_buildRC: pairs(propT or {}) and #(scDescriptT or {}) raise for wrong types.
            if let Err(e) = lua.load("for _ in pairs(propT or {}) do end local _ = #(scDescriptT or {})").set_name("=ReadLmodRC").exec() {
                eprintln!("{f}: {e}");
                crate::utils::os_exit(1);
            }
            o.rc_file_a.push(f);
            let get = |n: &str| match g.raw_get::<_, omnilua::Value>(n) {
                Ok(omnilua::Value::Table(t)) => crate::lua::bridge::table_to_ltbl(&t),
                _ => LTbl::new(),
            };
            o.prop_t.extend(get("propT"));
            let sc = get("scDescriptT");
            for i in 1..=crate::lval::tbl_len(&sc) as i64 {
                if let Some(crate::lval::LVal::Tbl(e)) = sc.get(&crate::lval::LKey::Int(i)) {
                    let s = |k: &str| e.get(&k.into()).map(|v| v.to_lua_string());
                    o.sc_descript_t.push(ScDescript { dir: s("dir").unwrap_or_default(), timestamp: s("timestamp") });
                }
            }
        }
    });
    dbg::fini("l_buildRC");
    o
}

impl ReadLmodRC {
    /// ReadLmodRC:singleton(): reads all lmodrc.lua files once (l_buildRC).
    pub fn singleton() -> Rc<RefCell<ReadLmodRC>> {
        if let Some(o) = S_CLASS_OBJ.with(|c| c.borrow().clone()) {
            return o;
        }
        let o = Rc::new(RefCell::new(l_build_rc()));
        S_CLASS_OBJ.with(|c| *c.borrow_mut() = Some(o.clone()));
        o
    }

    /// ReadLmodRC:validPropValue(name, value, t): LmodError on bad value,
    /// else sets `t[v] = 1` for each ':' part of value.
    pub fn valid_prop_value(&self, name: &str, value: &str, t: &mut LTbl) {
        use crate::lval::LVal;
        let err = |kv: &[(&str, &str)]| {
            let kv: Vec<(&str, LVal)> = kv.iter().map(|(k, v)| (*k, LVal::from(*v))).collect();
            crate::main_control::mcp().error(&crate::tools::i18n::msg_args(&kv));
        };
        let routine = "MT:add_property()";
        let Some(LVal::Tbl(kind_t)) = self.prop_t.get(&name.into()) else {
            err(&[("msg", "e_No_PropT_Entry"), ("routine", routine), ("location", "entry"), ("name", name)]);
            return;
        };
        let Some(LVal::Tbl(valid_t)) = kind_t.get(&"validT".into()) else {
            err(&[("msg", "e_No_PropT_Entry"), ("routine", routine), ("location", "validT table"), ("name", name)]);
            return;
        };
        for v in crate::tools::string_utils::split(value, ":") {
            if !valid_t.contains_key(&v.as_str().into()) {
                err(&[("msg", "e_No_ValidT_Entry"), ("routine", routine), ("name", name), ("value", value)]);
            }
            t.insert(v.into(), LVal::Int(1));
        }
    }

    /// ReadLmodRC:propT()
    pub fn prop_t(&self) -> &LTbl {
        &self.prop_t
    }

    /// ReadLmodRC:scDescriptT()
    pub fn sc_descript_t(&self) -> &[ScDescript] {
        &self.sc_descript_t
    }

    /// ReadLmodRC:rcFileA()
    pub fn rc_file_a(&self) -> &[String] {
        &self.rc_file_a
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_init_lmodrc_like_lua() {
        // Lua (init/lmodrc.lua): propT keys arch,lmod,state,status.
        crate::my_globals::init_cosmic();
        crate::tools::i18n::build_i18n_messages();
        let rc = super::ReadLmodRC::singleton();
        let rc = rc.borrow();
        let keys: Vec<String> = rc.prop_t().keys().map(|k| format!("{k:?}")).collect();
        assert_eq!(keys, ["Str(\"arch\")", "Str(\"lmod\")", "Str(\"state\")", "Str(\"status\")"]);
        assert!(rc.rc_file_a()[0].ends_with("init/lmodrc.lua"));
        let mut t = crate::lval::LTbl::new();
        rc.valid_prop_value("arch", "gpu:mic", &mut t);
        assert_eq!(t.len(), 2);
    }
}
