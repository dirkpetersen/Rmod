//! Port of tools/ColumnTable.lua (and `length` of src/utils.lua).
//! Widths are byte lengths (Lua string.len), not display widths.

use crate::tools::term_width::term_width;

/// Input of ColumnTable: a list of strings, or rows of cells.
#[derive(Debug, Clone)]
pub enum CtTbl {
    D1(Vec<String>),
    D2(Vec<Vec<String>>),
}

/// Ctor table of `ColumnTable:new{...}`.
#[derive(Debug, Clone)]
pub struct ColumnTableArgs {
    pub tbl: CtTbl,
    pub gap: usize,
    /// None: use TermWidth().
    pub width: Option<usize>,
    /// `len = length`: measure without color codes.
    pub color_len: bool,
}

/// ColumnTable: entries laid out in columns that fit the width.
#[derive(Debug, Clone)]
pub struct ColumnTable {
    pub args: ColumnTableArgs,
}

impl ColumnTable {
    /// ColumnTable:new(t)
    pub fn new(t: ColumnTableArgs) -> ColumnTable {
        ColumnTable { args: t }
    }
    /// ColumnTable:build_tbl()
    pub fn build_tbl(&self) -> String {
        let a = &self.args;
        let width = a.width.unwrap_or_else(term_width) as i64;
        let len: LenFn = if a.color_len { length } else { lua_len };
        match &a.tbl {
            CtTbl::D1(items) => column_table(items, a.gap as i64, width, len),
            CtTbl::D2(rows) => column_table_2d(rows, a.gap as i64, width, len),
        }
    }
}

/// A length function: `lua_len` (string.len) or `length` (utils.lua, ignores ANSI escapes).
pub type LenFn = fn(&str) -> usize;

/// Lua `string.len`: byte length.
pub fn lua_len(s: &str) -> usize {
    crate::tools::bytes::encode(s).len()
}

/// utils.lua `length`: byte length after removing `"\027[^m]+m"` sequences.
pub fn length(s: &str) -> usize {
    let e = crate::tools::bytes::encode(s);
    let b = &*e;
    let (mut i, mut n) = (0, 0);
    while i < b.len() {
        if b[i] == 0x1b && i + 1 < b.len() && b[i + 1] != b'm' {
            if let Some(off) = b[i + 1..].iter().position(|&c| c == b'm') {
                i += off + 2;
                continue;
            }
        }
        n += 1;
        i += 1;
    }
    n
}

/// Lua `%s`: space, \t, \n, \v, \f, \r.
pub(crate) fn is_space(c: char) -> bool {
    c == ' ' || ('\t'..='\r').contains(&c)
}

/// Lua `s:gsub("%s+$", "")`.
pub(crate) fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// Lua `string.rep(" ", n)`: empty when n <= 0.
pub(crate) fn blanks(n: i64) -> String {
    " ".repeat(n.max(0) as usize)
}

// ---------------------------------------------------------------- ColumnTable

const INNER_GAP: i64 = 1;

/// Pick (ncols, nrows) exactly as ColumnTable:_number_of_columns_rows does.
/// `col_sum(istart, iend)` is the printed width of a column holding entries istart..=iend (1-based).
fn ct_layout(sz: usize, imin: i64, imax: i64, width: i64, col_sum: &dyn Fn(usize, usize) -> i64) -> (usize, usize) {
    if imax >= width {
        return (1, sz);
    }
    let szf = sz as f64;
    let mut max_columns = (width as f64 / imin as f64).min(szf).floor();
    let nrows = (szf / max_columns).ceil();
    max_columns = (szf / nrows).ceil();
    let mut result = 1;
    let mut ncols = max_columns as usize;
    while ncols >= 1 {
        let nrows = sz.div_ceil(ncols);
        let sum: i64 = (0..ncols)
            .map(|c| {
                let istart = 1 + c * nrows;
                col_sum(istart, (istart + nrows - 1).min(sz))
            })
            .sum();
        if sum < width {
            result = ncols;
            break;
        }
        ncols -= 1;
    }
    let nrows = sz.div_ceil(result);
    (sz.div_ceil(nrows), nrows)
}

/// ColumnTable:build_tbl: lay entries out column-major, strip trailing blanks per line.
fn ct_build(sz: usize, ncols: usize, nrows: usize, display: &dyn Fn(usize, usize) -> String) -> String {
    (1..=nrows)
        .map(|irow| {
            let line: String = (1..=ncols)
                .map(|icol| (icol, irow + (icol - 1) * nrows))
                .filter(|&(_, loc)| loc <= sz)
                .map(|(icol, loc)| display(loc, icol))
                .collect();
            rstrip(&line).to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `ColumnTable:new{tbl=items, gap=gap, width=width, len=len}:build_tbl()` for a list of strings.
/// Lua default gap is 3.
pub fn column_table(items: &[String], gap: i64, width: i64, len: LenFn) -> String {
    let sz = items.len();
    if sz == 0 {
        return String::new();
    }
    let sza: Vec<i64> = items.iter().map(|s| len(s) as i64).collect();
    let col_sum = |a: usize, b: usize| (a..=b).map(|i| sza[i - 1]).max().unwrap_or(0);
    let imin = *sza.iter().min().unwrap();
    let imax = *sza.iter().max().unwrap();
    let (ncols, nrows) = ct_layout(sz, imin, imax, width, &col_sum);
    let display = |i: usize, icol: usize| {
        let istart = 1 + (icol - 1) * nrows;
        let w = col_sum(istart, (istart + nrows - 1).min(sz));
        format!("{}{}", items[i - 1], blanks(w - sza[i - 1] + gap))
    };
    ct_build(sz, ncols, nrows, &display)
}

/// `ColumnTable:new{tbl=rows, ...}:build_tbl()` for a table of rows (each row a list of cells).
/// Columns that are empty in every row are removed first, as the Lua code does.
pub fn column_table_2d(rows: &[Vec<String>], gap: i64, width: i64, len: LenFn) -> String {
    let sz = rows.len();
    if sz == 0 {
        return String::new();
    }
    // _clearEmptyColumns2D
    let ncol0 = rows.iter().map(Vec::len).max().unwrap_or(0);
    let active: Vec<usize> = (0..ncol0)
        .filter(|&c| rows.iter().any(|r| r.get(c).is_some_and(|s| len(s) > 0)))
        .collect();
    let tbl: Vec<Vec<&str>> = rows
        .iter()
        .map(|r| active.iter().map_while(|&c| r.get(c).map(String::as_str)).collect())
        .collect();
    let dim2 = tbl.iter().map(Vec::len).max().unwrap_or(0);
    let sza: Vec<Vec<i64>> = tbl
        .iter()
        .map(|r| (0..dim2).map(|c| r.get(c).map_or(0, |s| len(s) as i64)).collect())
        .collect();
    let inner = (dim2 as i64 - 1) * INNER_GAP;
    let imin = inner + (0..dim2).map(|c| sza.iter().map(|r| r[c]).min().unwrap()).sum::<i64>();
    let imax = inner + (0..dim2).map(|c| sza.iter().map(|r| r[c]).max().unwrap()).sum::<i64>();

    let max_a = |a: usize, b: usize| -> Vec<i64> {
        (0..dim2).map(|c| (a..=b).map(|i| sza[i - 1][c]).max().unwrap_or(0)).collect()
    };
    // _columnSum2: every column from the last non-empty one down adds innerGap (even the last).
    let total = |m: &[i64]| -> i64 {
        let mut found = false;
        m.iter().rev().fold(0, |acc, &w| {
            found |= w > 0;
            acc + w + if found { INNER_GAP } else { 0 }
        })
    };
    let col_sum = |a: usize, b: usize| total(&max_a(a, b));
    let (ncols, nrows) = ct_layout(sz, imin, imax, width, &col_sum);
    let display = |i: usize, icol: usize| {
        let istart = 1 + (icol - 1) * nrows;
        let wa = max_a(istart, (istart + nrows - 1).min(sz));
        let w = total(&wa);
        let last_col = wa.iter().rposition(|&x| x > 0).map_or(0, |p| p + 1);
        let mut s = String::new();
        let mut sum = 0;
        for c in 0..dim2 {
            s += tbl[i - 1].get(c).copied().unwrap_or("");
            let len1 = sza[i - 1][c];
            let len2 = wa[c] - len1 + if c + 1 < last_col { INNER_GAP } else { 0 };
            s += &blanks(len2);
            sum += len1 + len2;
        }
        s + &blanks(w - sum)
    };
    let _ = gap; // _display2 never uses gap; kept so callers pass the same args as Lua
    ct_build(sz, ncols, nrows, &display)
}

