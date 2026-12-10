//! Port of tools/Banner.lua.

use crate::tools::term_width::term_width;
use std::cell::RefCell;
use std::rc::Rc;

/// Banner singleton: border lines sized to the terminal width.
#[derive(Debug, Clone)]
pub struct Banner {
    pub termwidth: usize,
    pub nspaces_g: usize,
    pub border_g: Option<String>,
}

thread_local! {
    static S_BANNER: Rc<RefCell<Banner>> =
        Rc::new(RefCell::new(Banner { termwidth: term_width(), nspaces_g: 0, border_g: None }));
}

impl Banner {
    /// Banner:singleton()
    pub fn singleton() -> Rc<RefCell<Banner>> {
        S_BANNER.with(|b| b.clone())
    }
    /// Banner:width()
    pub fn width(&self) -> usize {
        self.termwidth
    }
    /// Banner:border(nspaces): cached dash line ending in "\n".
    pub fn border(&mut self, nspaces: usize) -> String {
        if self.border_g.is_none() || nspaces != self.nspaces_g {
            self.nspaces_g = nspaces;
            self.border_g = Some(border(self.termwidth as i64, nspaces as i64));
        }
        self.border_g.clone().unwrap()
    }
    /// Banner:bannerStr(str): "---- str ----".
    pub fn banner_str(&self, s: &str) -> String {
        banner_str(self.termwidth as i64, s)
    }
}

/// Banner:bannerStr: `"---- str ----"` centered in `term_width` (capped at 1000), at least 4 dashes each side.
pub fn banner_str(term_width: i64, s: &str) -> String {
    let w = term_width.min(1000);
    let len = crate::tools::column_table::lua_len(s) as i64 + 3;
    let l = ((w - len) as f64 / 2.0).floor().max(4.0) as i64;
    let r = (w - l - len).max(4);
    format!("{} {} {}", "-".repeat(l as usize), s, "-".repeat(r as usize))
}

/// Banner:border: `nspaces` double-spaces, then `min(term_width - 4 - nspaces, 1000)` dashes, then "\n".
pub fn border(term_width: i64, nspaces: i64) -> String {
    let w = (term_width - 4 - nspaces).min(1000);
    format!("{}{}\n", "  ".repeat(nspaces.max(0) as usize), "-".repeat(w.max(0) as usize))
}

