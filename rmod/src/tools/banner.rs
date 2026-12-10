//! Port of tools/Banner.lua.

use std::cell::RefCell;
use std::rc::Rc;

/// Banner singleton: border lines sized to the terminal width.
#[derive(Debug, Clone)]
pub struct Banner {
    pub termwidth: usize,
    pub nspaces_g: usize,
    pub border_g: Option<String>,
}

impl Banner {
    /// Banner:singleton()
    pub fn singleton() -> Rc<RefCell<Banner>> {
        todo!("Banner.lua:singleton")
    }
    /// Banner:width()
    pub fn width(&self) -> usize {
        self.termwidth
    }
    /// Banner:border(nspaces): cached dash line ending in "\n".
    pub fn border(&mut self, _nspaces: usize) -> String {
        todo!("Banner.lua:border")
    }
    /// Banner:bannerStr(str): "---- str ----".
    pub fn banner_str(&self, _s: &str) -> String {
        todo!("Banner.lua:bannerStr")
    }
}
