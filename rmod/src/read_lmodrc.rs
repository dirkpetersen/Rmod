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

impl ReadLmodRC {
    /// ReadLmodRC:singleton(): reads all lmodrc.lua files once (l_buildRC).
    pub fn singleton() -> Rc<RefCell<ReadLmodRC>> {
        todo!("ReadLmodRC.lua:singleton")
    }

    /// ReadLmodRC:validPropValue(name, value, t): LmodError on bad value,
    /// else sets `t[v] = 1` for each ':' part of value.
    pub fn valid_prop_value(&self, _name: &str, _value: &str, _t: &mut LTbl) {
        todo!("ReadLmodRC.lua:validPropValue")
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
