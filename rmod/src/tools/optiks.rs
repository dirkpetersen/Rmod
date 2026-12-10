//! Port of tools/Optiks.lua, tools/Optiks_Option.lua.

use crate::lval::{LKey, LTbl, LVal};
use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
use crate::tools::term_width::term_width;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

/// Optiks_Option `action`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Store,
    StoreTrue,
    StoreFalse,
    Append,
    Count,
}

/// Optiks_Option `type` (default "string").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptType {
    #[default]
    String,
    Number,
}

/// Optiks_Option: the table given to `add_option{...}`.
#[derive(Debug, Clone)]
pub struct OptiksOption {
    pub name: Vec<String>,
    pub dest: String,
    pub action: Action,
    pub default: Option<LVal>,
    pub help: Option<String>,
    pub type_: OptType,
    /// `system = true`: Optiks' own -h/--version, silently skipped on duplicates.
    pub system: bool,
}

impl OptiksOption {
    /// Shorthand for `{name = names, dest = dest, action = action, help = help}`.
    pub fn new(names: &[&str], dest: &str, action: Action, help: Option<&str>) -> OptiksOption {
        OptiksOption {
            name: names.iter().map(|s| s.to_string()).collect(),
            dest: dest.to_string(),
            action,
            default: None,
            help: help.map(str::to_string),
            type_: OptType::String,
            system: false,
        }
    }

    /// Optiks_Option:optionNames(): names plus `_` -> `-` variants.
    pub fn option_names(&self) -> Vec<String> {
        let mut b = Vec::new();
        for a in &self.name {
            b.push(a.clone());
            if a.contains('_') {
                b.push(a.replace('_', "-"));
            }
        }
        b
    }

    /// Optiks_Option:setDefault(argTbl)
    fn set_default(&self, arg_tbl: &mut LTbl) {
        let v = match self.action {
            Action::StoreTrue => Some(LVal::Bool(false)),
            Action::StoreFalse => Some(LVal::Bool(true)),
            Action::Count => Some(LVal::Int(0)),
            Action::Append => Some(LVal::Tbl(LTbl::new())),
            Action::Store => self.default.clone(),
        };
        if let Some(v) = v {
            arg_tbl.insert(LKey::from(self.dest.as_str()), v);
        }
    }
}

/// Ctor table of `Optiks:new{...}`.
#[derive(Default)]
pub struct OptiksArgs {
    pub usage: Option<String>,
    pub prog_name: Option<String>,
    pub version: Option<String>,
    pub env_arg: Option<String>,
    pub descript: String,
    /// `error`: default writes to stderr and exits.
    pub error: Option<fn(&str)>,
    /// `exit`: default `os.exit`.
    pub exit: Option<fn(i32)>,
    /// `prt`: default writes to stdout.
    pub prt: Option<fn(&str)>,
}

/// Optiks: command line parser.
pub struct Optiks {
    pub prog_name: String,
    pub usage: String,
    pub version: Option<String>,
    pub env_arg: Option<String>,
    pub descript: String,
    pub error: fn(&str),
    pub exit: fn(i32),
    pub prt: fn(&str),
    pub opt_a: Vec<OptiksOption>,
    /// `argNames`: option name (without dashes) -> option.
    arg_names: BTreeMap<String, OptiksOption>,
}

thread_local! {
    /// Lua global `ProgName` used by Optiks_Error.
    static PROG_NAME: RefCell<String> = const { RefCell::new(String::new()) };
    /// `isDefined("ProgName")`: true after the first Optiks:new.
    static PROG_DECLARED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Optiks_Error(...): "\n<ProgName>Error: msg\n" to stderr, exit 1.
fn optiks_error(msg: &str) {
    let p = PROG_NAME.with(|p| p.borrow().clone());
    eprint!("\n{p}Error: {msg}\n");
    crate::utils::os_exit(1);
}

fn optiks_exit(v: i32) {
    crate::utils::os_exit(v);
}

fn l_prt(s: &str) {
    use std::io::Write;
    let _ = std::io::stdout().write_all(&crate::tools::bytes::encode(&s));
}

/// Lua `key:find("^(%-%-?)([^=-][^=]*)")`: the option name without dashes and `=value`.
pub fn opt_name(key: &str) -> Option<&str> {
    let ok = |r: &str| r.chars().next().is_some_and(|c| c != '=' && c != '-');
    let rest = if key.starts_with("--") && ok(&key[2..]) {
        &key[2..]
    } else if key.starts_with('-') && ok(&key[1..]) {
        &key[1..]
    } else {
        return None;
    };
    Some(rest.split('=').next().unwrap())
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Optiks:parseEnvArg, quirks included (e.g. "-t --width=55" drops "-t").
pub fn parse_env_arg(opt: &str) -> Vec<String> {
    let s = opt.as_bytes();
    let len = s.len();
    // Lua s:sub(a, b) with 1-based a and b (b < 0 counts from the end).
    let sub = |a: usize, b: isize| {
        let b = if b < 0 { len as isize + b + 1 } else { b } as usize;
        if a > b {
            String::new()
        } else {
            String::from_utf8_lossy(&s[a - 1..b.min(len)]).into_owned()
        }
    };
    let find = |from: usize, f: &dyn Fn(u8) -> bool| (from..=len).find(|&p| f(s[p - 1]));
    let mut out = Vec::new();
    let mut idx = 1;
    loop {
        if let Some(j) = find(idx, &|b| is_ws(b)) {
            idx = (j..=len).take_while(|&p| is_ws(s[p - 1])).last().unwrap() + 1;
        }
        if idx > len {
            return out;
        }
        let c = s[idx - 1];
        if c == b'"' || c == b'\'' {
            let j = find(idx + 1, &|b| b == c).unwrap_or(0);
            out.push(sub(idx + 1, j as isize - 1));
            // Lua loops forever here when no space follows the quote; stop instead.
            if j == 0 || find(idx, &|b| is_ws(b)).is_none() {
                return out;
            }
            continue;
        }
        let i = find(idx, &|b| is_ws(b)).unwrap_or(0);
        out.push(sub(idx, i as isize - 1));
        if i == 0 {
            return out;
        }
        idx = i;
    }
}

impl Optiks {
    /// Optiks:new(t)
    pub fn new(t: OptiksArgs) -> Optiks {
        // Lua checks the global ProgName (declared by the first Optiks:new), so
        // only later parsers get "<prog> "; the first keeps "<prog>" as is.
        let declared = PROG_DECLARED.with(|d| d.replace(true));
        let prog_name = match t.prog_name {
            Some(p) if !p.is_empty() && declared => p + " ",
            Some(p) => p,
            None => String::new(),
        };
        PROG_NAME.with(|p| *p.borrow_mut() = prog_name.clone());
        let usage = t.usage.unwrap_or_else(|| {
            let cmd = crate::tools::bytes::args().into_iter().next().unwrap_or_default();
            format!("Usage: {} [options]", cmd.rsplit('/').next().unwrap_or(""))
        });
        Optiks {
            prog_name,
            usage,
            version: t.version,
            env_arg: t.env_arg,
            descript: t.descript,
            error: t.error.unwrap_or(optiks_error),
            exit: t.exit.unwrap_or(optiks_exit),
            prt: t.prt.unwrap_or(l_prt),
            opt_a: Vec::new(),
            arg_names: BTreeMap::new(),
        }
    }

    /// Optiks:add_option(myTable)
    pub fn add_option(&mut self, opt: OptiksOption) {
        let mut safe_to_add = true;
        for v in opt.option_names() {
            let key = opt_name(&v).unwrap_or("").to_string();
            if self.arg_names.contains_key(&key) {
                safe_to_add = false;
                if !opt.system {
                    (self.error)(&format!("duplicate option: \"{v}\"\n"));
                }
            } else {
                self.arg_names.insert(key, opt.clone());
            }
        }
        if safe_to_add {
            self.opt_a.push(opt);
        }
    }

    /// Optiks:_getValue: `=value`, else the next arg; Error and nil if none.
    fn get_value(&self, eq_arg: Option<String>, arg_in: &mut VecDeque<String>, o: &OptiksOption, opt_name: &str) -> Option<LVal> {
        let result = match eq_arg {
            Some(v) => Some(v),
            None => {
                let r = arg_in.pop_front();
                if r.is_none() {
                    (self.error)(&format!("No value given for option: \"{opt_name}\"\n"));
                }
                r
            }
        };
        match o.type_ {
            OptType::String => result.map(LVal::Str),
            OptType::Number => result.and_then(|s| s.trim().parse::<f64>().ok()).map(LVal::Num),
        }
    }

    /// Optiks:parseOpt(optName, eq_arg, argIn, argTbl)
    fn parse_opt(&self, opt_name: &str, eq_arg: Option<String>, arg_in: &mut VecDeque<String>, arg_tbl: &mut LTbl) {
        let Some(o) = self.arg_names.get(opt_name) else {
            (self.error)(&format!("Unknown Option: \"{opt_name}\"\n"));
            return;
        };
        let dest = LKey::from(o.dest.as_str());
        let v = match o.action {
            Action::Store => self.get_value(eq_arg, arg_in, o, opt_name),
            Action::StoreTrue => Some(LVal::Bool(true)),
            Action::StoreFalse => Some(LVal::Bool(false)),
            Action::Count => match arg_tbl.get(&dest) {
                Some(LVal::Int(n)) => Some(LVal::Int(n + 1)),
                Some(LVal::Num(n)) => Some(LVal::Num(n + 1.0)),
                _ => Some(LVal::Int(1)),
            },
            Action::Append => {
                let r = self.get_value(eq_arg, arg_in, o, opt_name);
                let mut t = arg_tbl.get(&dest).and_then(LVal::as_tbl).cloned().unwrap_or_default();
                if let Some(r) = r {
                    let n = crate::lval::tbl_len(&t) as i64;
                    t.insert(LKey::Int(n + 1), r);
                }
                Some(LVal::Tbl(t))
            }
        };
        match v {
            Some(v) => arg_tbl.insert(dest, v),
            None => arg_tbl.remove(&dest),
        };
    }

    /// Optiks:parse(arg) -> (argTbl keyed by dest, positional args).
    pub fn parse(&mut self, arg_in: &[String]) -> (LTbl, Vec<String>) {
        let mut help = OptiksOption::new(&["-h", "-?", "--help"], "Optiks_help", Action::StoreTrue, Some("Show this help message and exit"));
        help.system = true;
        self.add_option(help);
        if self.version.is_some() {
            let mut v = OptiksOption::new(&["--version"], "Optiks_version", Action::StoreTrue, Some("Output version info and exit"));
            v.system = true;
            self.add_option(v);
        }

        let mut arg_a: VecDeque<String> = self.env_arg.as_deref().map(parse_env_arg).unwrap_or_default().into();
        arg_a.extend(arg_in.iter().cloned());

        let mut no_process = false;
        let mut parg = Vec::new();
        let mut arg_tbl = LTbl::new();
        for o in &self.opt_a {
            o.set_default(&mut arg_tbl);
        }
        while let Some(mut key) = arg_a.pop_front() {
            // Split grouped single letter options: "-tdw=60" -> "-t -d -w=60".
            let b = key.as_bytes();
            if !no_process && b.len() > 1 && b[0] == b'-' && b[1].is_ascii_alphanumeric() {
                let mut a: Vec<String> = Vec::new();
                for j in 1..b.len() {
                    if b.get(j + 1) != Some(&b'=') {
                        a.push(format!("-{}", String::from_utf8_lossy(&b[j..j + 1])));
                    } else {
                        a.push(format!("-{}", String::from_utf8_lossy(&b[j..])));
                        break;
                    }
                }
                key = a.remove(0);
                for p in a.into_iter().rev() {
                    arg_a.push_front(p);
                }
            }
            let name = opt_name(&key).map(str::to_string);
            let eq_arg = key.find('=').map(|p| key[p + 1..].to_string());
            if key == "--" {
                no_process = true;
            } else if name.is_none() || no_process {
                parg.push(key);
                no_process = true;
            } else {
                self.parse_opt(&name.unwrap(), eq_arg, &mut arg_a, &mut arg_tbl);
            }
        }
        if arg_tbl.get(&LKey::from("Optiks_help")).is_some_and(LVal::truthy) {
            self.print_help();
        }
        if arg_tbl.get(&LKey::from("Optiks_version")).is_some_and(LVal::truthy) {
            (self.prt)(&format!("{}\n", self.version.as_deref().unwrap_or("")));
            (self.exit)(0);
        }
        (arg_tbl, parg)
    }

    /// dispTbl[action](self, opt): "-o outFn --output=outFn" or "-v --verbose".
    fn display(opt: &OptiksOption) -> String {
        let a: Vec<String> = opt
            .name
            .iter()
            .map(|v| match opt.action {
                Action::Store | Action::Append if v.len() < 3 => format!("{v} {}", opt.dest),
                Action::Store | Action::Append => format!("{v}={}", opt.dest),
                _ => v.clone(),
            })
            .collect();
        a.join(" ")
    }

    /// Optiks:buildHelpMsg()
    pub fn build_help_msg(&self) -> String {
        self.build_help_msg_w(term_width())
    }

    /// Optiks:buildHelpMsg() with an explicit TermWidth().
    pub fn build_help_msg_w(&self, term_width: usize) -> String {
        let a: Vec<Vec<String>> = self
            .opt_a
            .iter()
            .map(|o| vec![format!("  {}", Self::display(o)), o.help.clone().unwrap_or_else(|| " ".into())])
            .collect();
        let bt = BeautifulTbl::new(BeautifulTblArgs { tbl: a, wrapped: true, column: term_width.saturating_sub(1), ..Default::default() });
        format!("Usage: {}\n\nOptions:\n{}\n", self.usage, bt.build_tbl())
    }

    /// Optiks:printHelp()
    pub fn print_help(&self) {
        (self.prt)(&self.build_help_msg());
        (self.exit)(0);
    }

    /// Optiks:buildManPod()
    pub fn build_man_pod(&self) -> String {
        let a: Vec<String> = self
            .opt_a
            .iter()
            .flat_map(|o| [format!("=item I<{}>", Self::display(o)), o.help.clone().unwrap_or_else(|| " ".into())])
            .collect();
        let b = [
            "=encoding UTF-8", &self.prog_name, "=head1 SYNOPSIS", &self.usage, "=head1 DESCRIPTION",
            &self.descript, "=head1 OPTIONS", "=over 4", &a.join("\n\n"), "=back",
        ];
        b.join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optname() {
        assert_eq!(opt_name("--sep=x"), Some("sep"));
        assert_eq!(opt_name("-v"), Some("v"));
        assert_eq!(opt_name("-"), None);
        assert_eq!(opt_name("---x"), None);
        assert_eq!(opt_name("foo"), None);
    }

    #[test]
    fn parse_basic() {
        fn ignore(_: &str) {}
        let mut p = Optiks::new(OptiksArgs { error: Some(ignore), ..Default::default() });
        p.add_option(OptiksOption::new(&["-v", "--verbose"], "verbose", Action::Count, None));
        p.add_option(OptiksOption::new(&["--sep"], "sep", Action::Store, None));
        p.add_option(OptiksOption::new(&["-I"], "inc", Action::Append, None));
        let args: Vec<String> = ["-vv", "--sep=,", "-I", "a", "-Ib", "x", "-v"].iter().map(|s| s.to_string()).collect();
        let (t, pargs) = p.parse(&args);
        assert_eq!(t.get(&LKey::from("verbose")), Some(&LVal::Int(2)));
        assert_eq!(t.get(&LKey::from("sep")), Some(&LVal::Str(",".into())));
        assert_eq!(t.get(&LKey::from("inc")).and_then(LVal::as_tbl).map(|t| t.len()), Some(2));
        assert_eq!(pargs, ["x", "-v"].map(String::from));
    }
}
