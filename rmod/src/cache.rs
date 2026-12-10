//! Port of src/Cache.lua.
//!
//! Cache files are Lua text (`spiderT.lua`), parsed directly when they have the
//! serializeTbl form (`parse_serialized`), else run in omnilua.
//! Bytecode files (`spiderT.luac_*`) are never read or written.

use crate::frame_stk::FrameStk;
use crate::hook;
use crate::lua::bridge::{ltbl_to_table, table_to_ltbl, to_string_opt};
use crate::lua::sandbox::with_lua;
use crate::lval::{LTbl, LVal};
use crate::main_control;
use crate::mrc::MRC;
use crate::my_globals::{short_life_cache, usr_cache_dir};
use crate::options::master_tbl;
use crate::read_lmodrc::ReadLmodRC;
use crate::spider::Spider;
use crate::timer::{CTimer, Timer};
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::file_ops::{is_dir, is_file, mkdir_recursive, os_date, path_join, path_regularize};
use crate::tools::i18n::msg_args;
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use crate::utils::{epoch, quiet, tracing_msg};
use omnilua::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Shared Lua-like table: Cache:build hands out the same tables it keeps.
pub type SharedTbl = Rc<RefCell<LTbl>>;

/// Option table of `Cache:singleton{...}`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheOpts {
    pub dont_write: bool,
    pub no_mrc: bool,
    pub quiet: bool,
    pub build_cache: bool,
    pub build_fresh: bool,
}

/// One entry of systemDirA / usrSpiderTFnA: candidate cache files.
#[derive(Debug, Clone)]
pub struct CacheDirEntry {
    pub file_a: Vec<String>,
    pub timestamp: f64,
    /// "system" or "your".
    pub file_t: String,
}

/// Result of Cache:build: (spiderT, dbT, brokenT, mpathMapT, providedByT).
#[derive(Debug, Clone)]
pub struct CacheTbls {
    pub spider_t: SharedTbl,
    pub db_t: SharedTbl,
    pub broken_t: SharedTbl,
    pub mpath_map_t: SharedTbl,
    pub provided_by_t: SharedTbl,
}

/// Cache singleton.
#[derive(Debug)]
pub struct Cache {
    pub usr_cache_dir: String,
    pub usr_cache_invalid_fn: String,
    pub usr_spider_t_fn_a: Vec<CacheDirEntry>,
    pub usr_spider_t_fn: String,
    pub system_dir_a: Vec<CacheDirEntry>,
    pub dont_write: bool,
    pub no_mrc: bool,
    pub build_cache: bool,
    pub build_fresh: bool,
    pub quiet: bool,
    pub module_dir_a: Vec<String>,
    /// mpath -> time read (-1 = not yet).
    pub m_d_t: BTreeMap<String, f64>,
    /// mpath -> walk time (None = not walked yet).
    pub spider_dir_t: BTreeMap<String, Option<f64>>,
    pub tbls: CacheTbls,
}

thread_local! {
    static S_CACHE: RefCell<Option<Rc<RefCell<Cache>>>> = const { RefCell::new(None) };
}

fn shared() -> SharedTbl {
    Rc::new(RefCell::new(LTbl::new()))
}

/// l_resetSpiderT(self): new tables in self; Cache:build keeps the old ones
/// it already holds. Lua's build reads spiderDirT after the system cache
/// read, so only that reset (`system`) reaches its dir list.
fn l_reset_spider_t(this: &Rc<RefCell<Cache>>, system: bool) {
    let mut c = this.borrow_mut();
    c.m_d_t.clear();
    c.tbls.spider_t = shared();
    c.tbls.broken_t = shared();
    c.tbls.mpath_map_t = shared();
    if system {
        c.spider_dir_t.clear();
    }
}

fn num(name: &str) -> f64 {
    cosmic::value_num(name).unwrap_or(0.0)
}

fn lua_str(s: &str) -> Value {
    with_lua(|lua| Value::String(lua.create_string(crate::tools::bytes::encode(s)).expect("Lua string")))
}

/// File modification time in seconds (lfs.attributes(fn).modification).
fn mtime(path: &str) -> Option<f64> {
    let m = std::fs::metadata(crate::tools::bytes::path(path)).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(t.as_secs() as f64)
}

/// `hook.apply("groupName", name)`, or `name` when no hook answers.
fn group_name(name: &str) -> String {
    to_string_opt(hook::apply("groupName", &[lua_str(name)]).first().unwrap_or(&Value::Nil)).unwrap_or_else(|| name.into())
}

/// l_uuid(): a random-looking v4 UUID string.
fn l_uuid() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mut x = t.as_nanos() as u64 ^ ((std::process::id() as u64) << 32);
    let mut next = |hi: u64, lo: u64| {
        // xorshift: shortcut, not crypto; only used for a temp file name.
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        lo + x % (hi - lo + 1)
    };
    "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx"
        .chars()
        .map(|c| match c {
            'x' => format!("{:x}", next(0xf, 0)),
            'y' => format!("{:x}", next(0xb, 8)),
            c => c.to_string(),
        })
        .collect()
}

/// l_new(self, t): find the system and user cache files and their timestamps.
fn l_new(t: CacheOpts) -> Cache {
    dbg::start(&["Cache:l_new()"]);
    let ancient = num("LMOD_ANCIENT_TIME");
    let sc_descript_t = ReadLmodRC::singleton().borrow().sc_descript_t().to_vec();
    let system_epoch = epoch() - ancient;
    let mut sc_dir_a = Vec::new();
    for entry in &sc_descript_t {
        let mut last_update = None;
        let mut host_type = None;
        if let Some(ts) = &entry.timestamp {
            let mut tt = LTbl::new();
            if let Some(m) = mtime(ts) {
                tt.insert("lastUpdateEpoch".into(), LVal::Num(m));
            }
            let (tbl, tv) = with_lua(|lua| {
                let tbl = ltbl_to_table(lua, &tt).expect("Lua table");
                (tbl.clone(), Value::Table(tbl))
            });
            hook::apply("parse_updateFn", &[lua_str(ts), tv]);
            let tt = table_to_ltbl(&tbl);
            last_update = tt.get(&"lastUpdateEpoch".into()).and_then(|v| match v {
                LVal::Int(i) => Some(*i as f64),
                LVal::Num(n) => Some(*n),
                _ => None,
            });
            host_type = tt.get(&"hostType".into()).and_then(LVal::as_str).map(String::from);
        }
        let last_update = last_update.unwrap_or(system_epoch);
        let mut a = Vec::new();
        if let Some(h) = host_type.filter(|h| !h.is_empty()) {
            a.push(h);
        }
        a.push(String::new());
        for sub in &a {
            let dir = path_join(&[&entry.dir, sub]);
            if std::fs::metadata(crate::tools::bytes::path(&dir)).is_ok_and(|m| m.is_dir()) {
                dbg::print(&["Adding: dir: ", &dir, ", timestamp: ", &crate::lval::fmt_num(last_update), "\n"]);
                sc_dir_a.push(CacheDirEntry {
                    file_a: vec![path_join(&[&dir, "spiderT.lua"]), path_join(&[&dir, "spiderT.old.lua"])],
                    timestamp: last_update,
                    file_t: "system".into(),
                });
                break;
            }
        }
    }

    let usr_cache_dir = usr_cache_dir();
    let usr_spider_t = group_name("spiderT.lua");
    let usr_spider_t_fn_a = vec![CacheDirEntry {
        file_a: vec![path_join(&[&usr_cache_dir, &usr_spider_t]), path_join(&[&usr_cache_dir, "spiderT.lua"])],
        file_t: "your".into(),
        timestamp: system_epoch,
    }];
    let o = Cache {
        usr_cache_invalid_fn: path_join(&[&usr_cache_dir, "invalidated"]),
        usr_spider_t_fn: path_join(&[&usr_cache_dir, &usr_spider_t]),
        usr_cache_dir,
        usr_spider_t_fn_a,
        system_dir_a: sc_dir_a,
        dont_write: t.dont_write,
        no_mrc: t.no_mrc,
        build_cache: false,
        build_fresh: false,
        quiet: t.quiet,
        module_dir_a: Vec::new(),
        m_d_t: BTreeMap::new(),
        spider_dir_t: BTreeMap::new(),
        tbls: CacheTbls { spider_t: shared(), db_t: shared(), broken_t: shared(), mpath_map_t: shared(), provided_by_t: shared() },
    };
    dbg::fini("Cache:l_new");
    o
}

/// Globals of one cache file: (spiderT, mpathMapT, mrcMpathT). A None
/// mrcMpathT is nil; for a non-table value only "not a table" matters.
type CacheGlobals = (Option<LTbl>, Option<LTbl>, Option<LVal>);

/// Read one cache file. Ok(None): the file does not compile (Lua loadfile nil);
/// Err: it fails at run time (Lua: the error goes to the pcall in Cache:build).
/// Text as serializeTbl writes it is parsed directly (the Lua VM is about
/// 10x slower on large caches); any other text runs in the VM.
fn read_lua_cache_file(path: &str) -> Result<Option<CacheGlobals>, String> {
    let Ok(code) = crate::utils::read_lua_file(path) else { return Ok(None) };
    if let Some(mut g) = parse_serialized(&code) {
        let mut get = |n: &str| match g.remove(n) {
            Some(LVal::Tbl(t)) => Some(t),
            _ => None,
        };
        return Ok(Some((get("spiderT"), get("mpathMapT"), g.remove("mrcMpathT"))));
    }
    run_lua_cache_code(path, code)
}

fn run_lua_cache_code(path: &str, code: Vec<u8>) -> Result<Option<CacheGlobals>, String> {
    with_lua(|lua| {
        let env = lua.create_table().map_err(|e| e.to_string())?;
        let Ok(f) = lua.load(code).set_name(format!("@{path}")).set_environment(env.clone()).into_function() else {
            return Ok(None);
        };
        f.call::<_, ()>(()).map_err(|e| e.to_string())?;
        let get = |n: &str| match env.get::<_, Value>(n) {
            Ok(Value::Table(t)) => Some(table_to_ltbl(&t)),
            _ => None,
        };
        let mrc = match env.get::<_, Value>("mrcMpathT").unwrap_or(Value::Nil) {
            Value::Nil => None,
            v => Some(crate::lua::bridge::to_lval(&v).unwrap_or(LVal::Bool(true))),
        };
        Ok(Some((get("spiderT"), get("mpathMapT"), mrc)))
    })
}

/// l_readCacheFile(self, mpathA, spiderTFnA): returns the number of dirs read;
/// Err where the Lua function raises an error (caught by pcall in Cache:build).
fn l_read_cache_file(this: &Rc<RefCell<Cache>>, mpath_a: &[String], spider_t_fn_a: &[CacheDirEntry]) -> Result<usize, String> {
    dbg::start(&["Cache l_readCacheFile(mpathA, spiderTFnA)"]);
    let mut dirs_read = 0;
    let ignore_cache = cosmic::value("LMOD_IGNORE_CACHE").as_deref() == Some("yes");
    let tracing = cosmic::value("LMOD_TRACING").unwrap_or_default();
    if master_tbl().borrow().ignore_cache || ignore_cache {
        dbg::fini("Cache l_readCacheFile");
        return Ok(dirs_read);
    }

    for entry in spider_t_fn_a {
        let Some((fname, modification)) = entry
            .file_a
            .iter()
            .find(|f| std::fs::metadata(crate::tools::bytes::path(f)).is_ok_and(|m| m.len() > 0))
            .and_then(|f| Some((f.clone(), mtime(f)?)))
        else {
            dbg::print(&["No cache files found\n"]);
            continue;
        };
        if tracing == "yes" {
            tracing_msg(&["Using Cache file: ", &fname]);
        }
        if modification - entry.timestamp < 0.0 {
            continue;
        }
        let Some((g_spider_t, g_mpath_map_t, mrc_mpath_t)) = read_lua_cache_file(&fname)? else {
            dbg::print(&["Broken cache file: ", &fname, "\n"]);
            continue;
        };
        let mrc_mpath_t = match mrc_mpath_t {
            // Lua declare("mrcMpathT") makes a missing one false, so e_BrokenCacheFn
            // never fires and mrc:import(false) imports nothing.
            None | Some(LVal::Bool(false)) => LTbl::new(),
            Some(LVal::Tbl(t)) => t,
            // mrc:import() indexes it and fails.
            _ => return Err(format!("mrcMpathT is not a table in {fname}")),
        };
        MRC::singleton().borrow_mut().import(&mrc_mpath_t);

        // Merge cache entries for paths in mpathA or reachable from them
        // through the module hierarchy (mpathMapT).
        let mpath_t: std::collections::BTreeSet<String> = mpath_a.iter().map(|m| path_regularize(m, false)).collect();
        let g_mpath_map_t = g_mpath_map_t.unwrap_or_default();
        let mut mpath_parent_t: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (k, vv) in &g_mpath_map_t {
            let a = mpath_parent_t.entry(key_str(k)).or_default();
            for p in vv.as_tbl().into_iter().flatten().map(|(_, v)| v.to_lua_string()) {
                if !a.contains(&p) {
                    a.push(p);
                }
            }
        }
        fn reachable(mpath: &str, seen: &mut std::collections::BTreeSet<String>, mpath_t: &std::collections::BTreeSet<String>, parents: &BTreeMap<String, Vec<String>>) -> bool {
            if !seen.insert(mpath.to_string()) {
                return false;
            }
            if mpath_t.contains(mpath) {
                return true;
            }
            parents.get(mpath).is_some_and(|a| a.iter().any(|p| reachable(&path_regularize(p, false), seen, mpath_t, parents)))
        }

        let mut c = this.borrow_mut();
        let tbls = c.tbls.clone();
        let mut spider_t = tbls.spider_t.borrow_mut();
        for (my_key, v) in g_spider_t.unwrap_or_default() {
            // Lua k:sub(1,1) raises for a number key: the cache counts as broken.
            if !matches!(my_key, crate::lval::LKey::Str(_)) {
                return Err(format!("{fname}: attempt to index a number value (local 'k')"));
            }
            let k = key_str(&my_key);
            if k.starts_with('/') {
                let k = path_regularize(&k, false);
                if mpath_t.contains(&k) || reachable(&k, &mut Default::default(), &mpath_t, &mpath_parent_t) {
                    let dir_time = c.m_d_t.get(&k).copied().unwrap_or(0.0);
                    if modification > dir_time {
                        c.m_d_t.insert(k.clone(), modification);
                        c.spider_dir_t.insert(k.clone(), Some(modification));
                        spider_t.insert(k.into(), v);
                        dirs_read += 1;
                    }
                }
            } else {
                spider_t.entry(k.into()).or_insert(v);
            }
        }
        let mut mpath_map_t = tbls.mpath_map_t.borrow_mut();
        for (k, v) in g_mpath_map_t {
            mpath_map_t.insert(k, v);
        }
    }
    dbg::fini("Cache l_readCacheFile");
    Ok(dirs_read)
}

/// Parse `name = value` statements as tools/serializeTbl.lua writes them:
/// nested tables with bare or `["..."]` string keys and positional items,
/// strings ("..." with `\\` escapes, or long brackets), numbers, booleans and
/// `--` line comments. None for anything else (the caller then uses the VM).
fn parse_serialized(src: &[u8]) -> Option<BTreeMap<String, LVal>> {
    let mut p = TblParser { s: src, i: 0, depth: 0 };
    let mut g = BTreeMap::new();
    loop {
        p.ws()?;
        if p.i >= p.s.len() {
            return Some(g);
        }
        let name = p.ident()?;
        p.ws()?;
        p.eat(b'=')?;
        let v = p.value()?;
        g.insert(name, v);
        p.ws()?;
        if p.peek() == Some(b';') {
            p.i += 1;
        }
    }
}

struct TblParser<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}

impl TblParser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn rest(&self) -> &[u8] {
        &self.s[self.i..]
    }
    fn eat(&mut self, c: u8) -> Option<()> {
        (self.peek() == Some(c)).then(|| self.i += 1)
    }
    fn word_char(c: Option<u8>) -> bool {
        c.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_')
    }
    /// Skip white space and `--` line comments (`--[` may open a long comment: reject).
    fn ws(&mut self) -> Option<()> {
        while let Some(c) = self.peek() {
            if matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
                self.i += 1;
            } else if self.rest().starts_with(b"--") {
                if self.s.get(self.i + 2) == Some(&b'[') {
                    return None;
                }
                self.i = self.rest().iter().position(|&c| c == b'\n').map_or(self.s.len(), |n| self.i + n);
            } else {
                break;
            }
        }
        Some(())
    }
    /// A name that is not a Lua keyword. On None the position is unchanged.
    fn ident(&mut self) -> Option<String> {
        if !self.peek().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_') {
            return None;
        }
        let n = self.rest().iter().take_while(|&&c| Self::word_char(Some(c))).count();
        let s = self.s;
        let w = std::str::from_utf8(&s[self.i..self.i + n]).ok()?;
        const KW: [&str; 22] = [
            "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local", "nil", "not", "or",
            "repeat", "return", "then", "true", "until", "while",
        ];
        if KW.contains(&w) {
            return None;
        }
        self.i += n;
        Some(w.to_string())
    }
    fn value(&mut self) -> Option<LVal> {
        self.ws()?;
        match self.peek()? {
            b'{' => self.table().map(LVal::Tbl),
            b'"' | b'[' => self.string().map(LVal::Str),
            b'-' | b'0'..=b'9' => self.number(),
            _ => {
                let b = if self.rest().starts_with(b"true") { true } else if self.rest().starts_with(b"false") { false } else { return None };
                self.i += if b { 4 } else { 5 };
                (!Self::word_char(self.peek())).then_some(LVal::Bool(b))
            }
        }
    }
    /// Nesting is limited (C Lua: LUAI_MAXCCALLS 200); deeper input goes to the VM,
    /// which reports it as an error instead of overflowing the Rust stack.
    fn table(&mut self) -> Option<LTbl> {
        if self.depth >= 200 {
            return None;
        }
        self.depth += 1;
        let t = self.table_body();
        self.depth -= 1;
        t
    }
    fn table_body(&mut self) -> Option<LTbl> {
        self.eat(b'{')?;
        let mut t = LTbl::new();
        let mut n = 0;
        loop {
            self.ws()?;
            if self.eat(b'}').is_some() {
                return Some(t);
            }
            if self.peek() == Some(b'[') && self.s.get(self.i + 1) == Some(&b'"') {
                self.i += 1;
                let k = self.string()?;
                self.ws()?;
                self.eat(b']')?;
                self.ws()?;
                self.eat(b'=')?;
                t.insert(k.into(), self.value()?);
            } else if let Some(k) = self.ident() {
                self.ws()?;
                self.eat(b'=')?;
                if self.peek() == Some(b'=') {
                    return None;
                }
                t.insert(k.into(), self.value()?);
            } else {
                n += 1;
                t.insert(crate::lval::LKey::Int(n), self.value()?);
            }
            self.ws()?;
            match self.peek()? {
                b',' | b';' => self.i += 1,
                b'}' => {}
                _ => return None,
            }
        }
    }
    /// "..." with only `\\` and `\"` escapes, or a long bracket string.
    fn string(&mut self) -> Option<String> {
        let mut out = Vec::new();
        if self.eat(b'"').is_some() {
            loop {
                match self.peek()? {
                    b'"' => break,
                    b'\n' | b'\r' => return None,
                    b'\\' => {
                        self.i += 1;
                        match self.peek()? {
                            c @ (b'\\' | b'"') => out.push(c),
                            _ => return None,
                        }
                    }
                    c => out.push(c),
                }
                self.i += 1;
            }
            self.i += 1;
        } else {
            self.eat(b'[')?;
            let lvl = self.rest().iter().take_while(|&&c| c == b'=').count();
            self.i += lvl;
            self.eat(b'[')?;
            // Lua drops one newline right after the opening bracket.
            self.eat(b'\n');
            let close = [b"]".as_slice(), &b"=".repeat(lvl), b"]"].concat();
            let n = self.rest().windows(close.len()).position(|w| w == close)?;
            out.extend_from_slice(&self.rest()[..n]);
            // Lua rewrites \r and \r\n in long strings: leave those to the VM.
            if out.contains(&b'\r') {
                return None;
            }
            self.i += n + close.len();
        }
        Some(crate::tools::bytes::decode(&out))
    }
    /// Decimal numeral with an optional leading minus, typed like the Lua 5.4 lexer does.
    fn number(&mut self) -> Option<LVal> {
        let neg = self.eat(b'-').is_some();
        let start = self.i;
        let digits = |p: &mut Self| {
            let n = p.rest().iter().take_while(|c| c.is_ascii_digit()).count();
            p.i += n;
            n > 0
        };
        let mut int = digits(self);
        if self.eat(b'.').is_some() {
            int = false;
            digits(self);
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            int = false;
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !digits(self) {
                return None;
            }
        }
        if Self::word_char(self.peek()) || self.peek() == Some(b'.') {
            return None;
        }
        let txt = std::str::from_utf8(&self.s[start..self.i]).ok()?;
        if int {
            if let Ok(i) = txt.parse::<i64>() {
                return Some(LVal::Int(if neg { i.wrapping_neg() } else { i }));
            }
        }
        let f: f64 = txt.parse().ok()?;
        Some(LVal::Num(if neg { -f } else { f }))
    }
}

fn key_str(k: &crate::lval::LKey) -> String {
    match k {
        crate::lval::LKey::Str(s) => s.clone(),
        crate::lval::LKey::Int(i) => i.to_string(),
        crate::lval::LKey::Bool(b) => b.to_string(),
    }
}

/// l_writeUserSpiderCacheWhenNecessary(self, delta_t, mpathA, spiderT, brokenT, mpathMapT)
fn l_write_user_spider_cache_when_necessary(this: &Rc<RefCell<Cache>>, delta_t: f64, tbls: &CacheTbls) {
    let mut ancient = num("LMOD_ANCIENT_TIME");
    let short_time = num("LMOD_SHORT_TIME");
    let (initial, timeout) = {
        let m = master_tbl();
        let m = m.borrow();
        (m.initial, m.timeout)
    };
    let tracing = cosmic::value("LMOD_TRACING").unwrap_or_default();
    let mt = FrameStk::singleton().borrow().mt();
    let short = mt.borrow().get_short_time();
    let threshold = num("LMOD_THRESHOLD");
    let (self_quiet, self_dont_write, usr_spider_t_fn, usr_cache_dir, usr_cache_invalid_fn) = {
        let c = this.borrow();
        (c.quiet, c.dont_write, c.usr_spider_t_fn.clone(), c.usr_cache_dir.clone(), c.usr_cache_invalid_fn.clone())
    };
    let prt_rb_msg = !quiet() && !initial && short.is_none_or(|s| s > short_time) && !self_quiet;
    let c_timer = CTimer::singleton("Rebuilding cache, please wait ...", threshold, prt_rb_msg, Some(timeout));

    let r = with_lua(|lua| {
        let t = lua.create_table().expect("Lua table");
        t.set("dontWriteCache", false).expect("set");
        t
    });
    hook::apply("writeCache", &[Value::Table(r.clone())]);
    let hook_dont_write = matches!(r.get::<_, Value>("dontWriteCache"), Ok(v) if !matches!(v, Value::Nil | Value::Boolean(false)));
    let dont_write = self_dont_write || hook_dont_write || cosmic::value("LMOD_IGNORE_CACHE").as_deref() == Some("yes");

    if tracing == "yes" {
        tracing_msg(&["completed building cache. Saving cache: ", &(!(delta_t < short_time || dont_write)).to_string()]);
    }

    let done_msg;
    if delta_t < short_time || dont_write {
        ancient = short_life_cache();
        // Keep an old short time below shortTime so that regression tests do
        // not see a new module table only because the build time changed.
        let new_short_time = match short {
            Some(s) if s < short_time => s,
            _ => delta_t,
        };
        mt.borrow_mut().set_rebuild_time(Some(ancient), Some(new_short_time));
        done_msg = " (not written to file) done";
    } else {
        mkdir_recursive(&usr_cache_dir);
        let new_fn = format!("{usr_spider_t_fn}_{}", l_uuid());
        let ind = Opts { indent: Some(String::new()), ..Default::default() };
        let ser = |name: &str, t: &SharedTbl| serialize_tbl(&Opts { name: Some(name.into()), ..ind.clone() }, &LVal::Tbl(t.borrow().clone()));
        let mut s = format!("-- Date: {}\n", os_date());
        s += &format!("ancient = {}\n", ancient.floor() as i64);
        s += &MRC::singleton().borrow().export();
        s += &ser("spiderT", &tbls.spider_t);
        s += &ser("mpathMapT", &tbls.mpath_map_t);
        if !tbls.broken_t.borrow().is_empty() {
            s += &ser("brokenT", &tbls.broken_t);
        }
        if std::fs::write(crate::tools::bytes::path(&new_fn), crate::tools::bytes::encode(&s)).is_ok() {
            let old = format!("{usr_spider_t_fn}~");
            let _ = std::fs::rename(crate::tools::bytes::path(&usr_spider_t_fn), crate::tools::bytes::path(&old));
            if let Err(e) = std::fs::rename(crate::tools::bytes::path(&new_fn), crate::tools::bytes::path(&usr_spider_t_fn)) {
                let mut t = msg_args(&[
                    ("from", new_fn.clone().into()),
                    ("to", usr_spider_t_fn.clone().into()),
                    ("errMsg", e.to_string().into()),
                ]);
                t.insert("msg".into(), "e_Unable_2_rename".into());
                main_control::mcp().error(&t);
            }
            let _ = std::fs::remove_file(crate::tools::bytes::path(&old));
            dbg::print(&["Wrote: ", &usr_spider_t_fn, "\n"]);
        }
        // shortcut: no luac bytecode copy is written (Rmod reads only .lua).
        if is_file(&usr_cache_invalid_fn) {
            let _ = std::fs::remove_file(crate::tools::bytes::path(&usr_cache_invalid_fn));
        }
        let ancient2 = (delta_t * 120.0).min(ancient);
        mt.borrow_mut().set_rebuild_time(Some(ancient2), Some(delta_t));
        done_msg = " (written to file) done.";
    }
    c_timer.borrow_mut().done(done_msg);
}

impl Cache {
    /// Cache:singleton(t): build once, merge quiet/buildCache/buildFresh, add
    /// new MODULEPATH dirs to mDT/spiderDirT.
    pub fn singleton(t: CacheOpts) -> Rc<RefCell<Cache>> {
        dbg::start(&["Cache:singleton()"]);
        let s = match S_CACHE.with(|c| c.borrow().clone()) {
            Some(s) => s,
            None => {
                let s = Rc::new(RefCell::new(l_new(t)));
                S_CACHE.with(|c| *c.borrow_mut() = Some(s.clone()));
                s
            }
        };
        let mpath_a = FrameStk::singleton().borrow().mt().borrow().module_path_a().to_vec();
        {
            let mut c = s.borrow_mut();
            c.quiet = t.quiet || c.quiet;
            if t.build_cache {
                c.build_cache = true;
            }
            if t.build_fresh {
                c.build_fresh = true;
            }
            // MODULEPATH can change: only add the dirs not seen yet.
            for mpath in mpath_a {
                if is_dir(&mpath) && std::fs::metadata(crate::tools::bytes::path(&mpath)).is_ok_and(|m| m.is_dir()) {
                    c.m_d_t.entry(mpath.clone()).or_insert(-1.0);
                    c.spider_dir_t.entry(mpath).or_insert(None);
                }
            }
        }
        dbg::fini("Cache:singleton");
        s
    }

    /// Cache:build(fast): read or build the spider cache. `None` when
    /// buildCache is off (Lua returns five falses). Takes the Rc so it can
    /// drop its borrow while modulefiles run (they may re-enter Cache).
    pub fn build(this: &Rc<RefCell<Cache>>, fast: bool) -> Option<CacheTbls> {
        dbg::start(&["Cache:build(fast=", &fast.to_string(), ")"]);
        let ancient = num("LMOD_ANCIENT_TIME");
        let mut spider = Spider::new();
        let mrc = MRC::singleton();
        let (build_cache, build_fresh, no_mrc, tbls) = {
            let c = this.borrow();
            (c.build_cache, c.build_fresh, c.no_mrc, c.tbls.clone())
        };

        if !build_cache {
            dbg::fini("Cache:build");
            mrc.borrow_mut().update(None);
            return None;
        }
        if !tbls.spider_t.borrow().is_empty() {
            dbg::print(&["Using pre-built spiderT!\n"]);
            dbg::fini("Cache:build");
            return Some(tbls);
        }

        let mpath_a = FrameStk::singleton().borrow().mt().borrow().module_path_a().to_vec();
        let t1_all = epoch();
        let check_syntax = master_tbl().borrow().check_syntax;
        let mut sys_dirs_read = 0;
        if !(build_fresh || check_syntax) {
            let dirs = this.borrow().system_dir_a.clone();
            match l_read_cache_file(this, &mpath_a, &dirs) {
                Ok(n) => sys_dirs_read = n,
                Err(_) => {
                    l_reset_spider_t(this, true);
                    let mut t = msg_args(&[("kind", "System".into())]);
                    t.insert("msg".into(), "w_Broken_Cache".into());
                    main_control::lmod_warning(t);
                }
            }
        }

        // Read user cache file if it exists and is not out-of-date.
        let mut usr_dirs_read = 0;
        let invalid = is_file(&this.borrow().usr_cache_invalid_fn);
        if !(build_fresh || invalid) {
            let files = this.borrow().usr_spider_t_fn_a.clone();
            match l_read_cache_file(this, &mpath_a, &files) {
                Ok(n) => usr_dirs_read = n,
                Err(_) => {
                    l_reset_spider_t(this, false);
                    let mut t = msg_args(&[("kind", "User".into())]);
                    t.insert("msg".into(), "w_Broken_Cache".into());
                    main_control::lmod_warning(t);
                }
            }
        }

        let mpath_t: BTreeMap<&str, usize> = mpath_a.iter().enumerate().map(|(i, m)| (m.as_str(), i + 1)).collect();
        let (num_mdt, mut dir_a) = {
            let c = this.borrow();
            let dir_a: Vec<(String, usize)> = c
                .spider_dir_t
                .iter()
                .filter(|(_, v)| v.is_none())
                .map(|(k, _)| (k.clone(), mpath_t.get(k.as_str()).copied().unwrap_or(0)))
                .collect();
            (c.spider_dir_t.len(), dir_a)
        };
        dir_a.sort_by_key(|(_, idx)| *idx);

        let dirs_read = sys_dirs_read + usr_dirs_read;
        if dirs_read == 0 && fast && num_mdt == dir_a.len() {
            dbg::fini("Cache:build");
            mrc.borrow_mut().update(None);
            return None;
        }

        let user_spider_t_fn = this.borrow().usr_spider_t_fn.clone();
        if cosmic::value("LMOD_TRACING").as_deref() == Some("yes") {
            let mp_a: Vec<&str> = dir_a.iter().map(|(m, _)| m.as_str()).collect();
            tracing_msg(&["Building Spider cache for the following dir(s): ", &mp_a.join(", ")]);
        }

        // Work on owned tables while modulefiles run; a re-entrant build sees
        // only `version`, as in Lua, where findAllModules sets it first.
        let mut spider_t = std::mem::take(&mut *tbls.spider_t.borrow_mut());
        let mut broken_t = std::mem::take(&mut *tbls.broken_t.borrow_mut());
        let mut mpath_map_t = std::mem::take(&mut *tbls.mpath_map_t.borrow_mut());
        tbls.spider_t.borrow_mut().insert("version".into(), LVal::Int(crate::my_globals::LMOD_CACHE_VERSION));
        let t1 = epoch();
        let ok = spider.find_all_modules(&mpath_a, &mut spider_t, &mut broken_t, &mut mpath_map_t);
        *tbls.spider_t.borrow_mut() = spider_t;
        *tbls.broken_t.borrow_mut() = broken_t;
        *tbls.mpath_map_t.borrow_mut() = mpath_map_t;
        if let Err(msg) = ok {
            eprintln!("Msg: {msg}");
            let mut t = LTbl::new();
            t.insert("msg".into(), "e_Spdr_Timeout".into());
            main_control::error(&*main_control::mcp(), &t);
        }
        let t2 = epoch();
        l_write_user_spider_cache_when_necessary(this, t2 - t1, &tbls);

        let t2 = epoch();
        {
            let mut c = this.borrow_mut();
            for k in &mpath_a {
                c.spider_dir_t.insert(k.clone(), Some(t2));
            }
        }

        // With a valid spiderT build dbT
        {
            let mut db_t = std::mem::take(&mut *tbls.db_t.borrow_mut());
            spider.build_db_t(&tbls.mpath_map_t.borrow(), &tbls.spider_t.borrow(), &mut db_t);
            let mut provided_by_t = std::mem::take(&mut *tbls.provided_by_t.borrow_mut());
            spider.build_provide_by_t(&db_t, &mut provided_by_t);
            *tbls.db_t.borrow_mut() = db_t;
            *tbls.provided_by_t.borrow_mut() = provided_by_t;
        }

        // remove user cache file if old
        if is_file(&user_spider_t_fn) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as f64).unwrap_or(0.0);
            if mtime(&user_spider_t_fn).is_some_and(|m| now - m > ancient) {
                let _ = std::fs::remove_file(crate::tools::bytes::path(&user_spider_t_fn));
            }
        }
        Timer::singleton().borrow_mut().delta_t("Cache:build", epoch() - t1_all);

        if !no_mrc {
            mrc.borrow_mut().update(None);
        }
        dbg::fini("Cache:build");
        Some(tbls)
    }

    /// Cache:__clear()
    pub fn clear() {
        dbg::print(&["Clearing s_cache\n"]);
        S_CACHE.with(|c| *c.borrow_mut() = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lua_cache_text() {
        let dir = std::env::temp_dir().join(format!("rmod_cache_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("spiderT.lua");
        std::fs::write(
            &f,
            "-- Date: x\nancient = 86400\nmrcMpathT = {}\nspiderT = {\n  [\"/a/mf\"] = { foo = { fileT = {}, dirT = {} } },\n  version = 5,\n}\nmpathMapT = {}\n",
        )
        .unwrap();
        let (s, m, r) = read_lua_cache_file(f.to_str().unwrap()).unwrap().unwrap();
        let s = s.unwrap();
        assert_eq!(s.get(&"version".into()), Some(&LVal::Int(5)));
        assert!(s.get(&"/a/mf".into()).and_then(LVal::as_tbl).is_some());
        assert_eq!(m, Some(LTbl::new()));
        assert_eq!(r, Some(LVal::Tbl(LTbl::new())));
        std::fs::write(&f, "spiderT = {").unwrap();
        assert!(read_lua_cache_file(f.to_str().unwrap()).unwrap().is_none());
        std::fs::write(&f, "error('x')").unwrap();
        assert!(read_lua_cache_file(f.to_str().unwrap()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn vm_read(src: &str) -> BTreeMap<String, LVal> {
        with_lua(|lua| {
            let env = lua.create_table().unwrap();
            lua.load(src).set_environment(env.clone()).exec().unwrap();
            env.raw_pairs().unwrap().into_iter().filter_map(|(k, v)| Some((to_string_opt(&k)?, crate::lua::bridge::to_lval(&v)?))).collect()
        })
    }

    #[test]
    fn fast_reader_matches_vm() {
        let src = "-- -*- lua -*-\n-- Date: x\nancient = 86400\nneg = -3\nf = 1.5e+20; big = 9223372036854775808\n\
            t = {\n  [\"/a b\"] = { \"x\", \"y\", false, 7 },\n  [\"1\"] = [[\nfoo \"q\"\n]],\n  k = [=[a]]b]=],\n  \
            e = \"c:\\\\d\", m = { 1, nm = true, 2, },\n  _u9 = {},\n}\n";
        assert_eq!(parse_serialized(src.as_bytes()), Some(vm_read(src)));
        for bad in ["x = {", "x = nil", "x = 0x10", "x = \"a\\n\"", "x = { [1] = 2 }", "--[[ c ]] x = 1", "x = y", "x = 3a", "true = 1", "x = {a == 1}"] {
            assert_eq!(parse_serialized(bad.as_bytes()), None, "{bad}");
        }
    }

    /// Both readers agree on every cache file under rt/ (t1 dirs hold the
    /// caches the regression tests build) and in $RMOD_CACHE_CMP (more paths).
    #[test]
    fn fast_reader_matches_vm_on_cache_files() {
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                let n = e.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    walk(&p, out);
                } else if n.starts_with("spiderT") && n.ends_with(".lua") || n.contains("cache") && n.ends_with(".lua") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../rt"), &mut files);
        files.extend(std::env::var("RMOD_CACHE_CMP").unwrap_or_default().split(':').filter(|s| !s.is_empty()).map(Into::into));
        assert!(!files.is_empty());
        let mut fast = 0;
        for f in &files {
            let path = f.to_str().unwrap();
            let code = crate::utils::read_lua_file(path).unwrap();
            let vm = run_lua_cache_code(path, code.clone());
            if parse_serialized(&code).is_some() {
                fast += 1;
            }
            assert_eq!(read_lua_cache_file(path), vm, "{path}");
        }
        assert!(fast > 0);
    }

    #[test]
    fn uuid_shape() {
        let u = l_uuid();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"));
    }
}
