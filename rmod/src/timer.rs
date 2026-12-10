//! Port of src/Timer.lua, src/CTimer.lua.

use crate::lval::fmt_num;
use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
use crate::tools::dbg;
use crate::utils::epoch;
use std::cell::RefCell;
use std::io::Write;
use std::collections::BTreeMap;
use std::rc::Rc;

/// One `tbl` entry of Timer.
#[derive(Debug, Clone, Copy, Default)]
pub struct TimerEntry {
    /// `accT`: accumulated seconds.
    pub acc_t: f64,
    pub count: i64,
}

/// Timer singleton: named time accumulators (reported with `-D`/timing).
#[derive(Debug, Default)]
pub struct Timer {
    pub tbl: BTreeMap<String, TimerEntry>,
}

thread_local! {
    static S_TIMER: Rc<RefCell<Timer>> = Rc::new(RefCell::new(Timer::default()));
}

impl Timer {
    /// Timer:singleton()
    pub fn singleton() -> Rc<RefCell<Timer>> {
        S_TIMER.with(|t| t.clone())
    }

    /// Timer:deltaT(name, deltaT): add `delta_t` seconds to `name`.
    pub fn delta_t(&mut self, name: &str, delta_t: f64) {
        let t = self.tbl.entry(name.to_string()).or_default();
        t.acc_t += delta_t;
        t.count += 1;
    }

    /// Timer:report(): table text sorted by total time.
    pub fn report(&self) -> String {
        let mut a: Vec<(&String, &TimerEntry)> = self.tbl.iter().collect();
        a.sort_by(|x, y| y.1.acc_t.total_cmp(&x.1.acc_t));
        let mut tbl: Vec<Vec<String>> = vec![
            vec!["Name".into(), "Count".into(), "T Time".into(), "Ave Time".into()],
            vec!["----".into(), "-----".into(), "------".into(), "--------".into()],
        ];
        for (k, v) in a {
            tbl.push(vec![k.clone(), v.count.to_string(), fmt_num(v.acc_t), fmt_num(v.acc_t / v.count as f64)]);
        }
        let justify_t = ["Left", "Right", "Right", "Right"].map(String::from).to_vec();
        BeautifulTbl::new(BeautifulTblArgs { tbl, justify_t, ..Default::default() }).build_tbl()
    }
}

/// CTimer `state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CTimerState {
    Init,
    Dead,
    ActiveMsg,
    Done,
}

/// CTimer singleton: prints `msg` when a cache rebuild takes longer than `threshold`.
#[derive(Debug, Clone)]
pub struct CTimer {
    pub state: CTimerState,
    /// `start`: epoch() at creation.
    pub start: f64,
    pub msg: String,
    pub threshold: f64,
    /// Seconds; -1.0 = no timeout.
    pub timeout: f64,
}

thread_local! {
    static S_CTIMER: RefCell<Option<Rc<RefCell<CTimer>>>> = const { RefCell::new(None) };
}

impl CTimer {
    /// CTimer:singleton(msg, threshold, active, timeout): args are used only on the first call.
    pub fn singleton(msg: &str, threshold: f64, active: bool, timeout: Option<f64>) -> Rc<RefCell<CTimer>> {
        S_CTIMER.with(|s| {
            s.borrow_mut()
                .get_or_insert_with(|| {
                    let timeout = timeout.unwrap_or(-1.0);
                    Rc::new(RefCell::new(CTimer {
                        state: if active { CTimerState::Init } else { CTimerState::Dead },
                        start: epoch(),
                        msg: msg.to_string(),
                        threshold,
                        timeout: if timeout > 1.0e-8 { timeout } else { -1.0 },
                    }))
                })
                .clone()
        })
    }

    /// CTimer:test(): print `msg` once past the threshold. Err when past the
    /// timeout (Lua `error()`, caught by pcall in Cache).
    pub fn test(&mut self) -> Result<(), String> {
        let delta = epoch() - self.start;
        if self.timeout > 0.0 && delta > self.timeout {
            return Err(String::new());
        }
        if self.state == CTimerState::Init {
            dbg::start_level(Some(2.0), &["CTimer:test()"]);
            dbg::print(&["delta: ", &fmt_num(delta), "\n"]);
            if delta > self.threshold {
                let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(&self.msg));
                self.state = CTimerState::ActiveMsg;
            }
            dbg::fini("CTimer:test");
        }
        Ok(())
    }

    /// CTimer:done(endMsg): print `end_msg` if the start message was printed.
    pub fn done(&mut self, end_msg: &str) {
        if self.state == CTimerState::ActiveMsg {
            let _ = writeln!(std::io::stderr(), "{end_msg}");
            self.state = CTimerState::Done;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_t_accumulates() {
        let mut t = Timer::default();
        t.delta_t("a", 1.5);
        t.delta_t("a", 0.5);
        assert_eq!(t.tbl["a"].count, 2);
        assert_eq!(t.tbl["a"].acc_t, 2.0);
    }
}
