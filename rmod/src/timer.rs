//! Port of src/Timer.lua, src/CTimer.lua.

use std::cell::RefCell;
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
    pub fn delta_t(&mut self, _name: &str, _delta_t: f64) {
        todo!("Timer.lua:deltaT")
    }

    /// Timer:report(): table text sorted by total time.
    pub fn report(&self) -> String {
        todo!("Timer.lua:report")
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
    pub fn singleton(_msg: &str, _threshold: f64, _active: bool, _timeout: Option<f64>) -> Rc<RefCell<CTimer>> {
        todo!("CTimer.lua:singleton")
    }

    /// CTimer:test(): print `msg` once past the threshold. Err when past the
    /// timeout (Lua `error()`, caught by pcall in Cache).
    pub fn test(&mut self) -> Result<(), String> {
        todo!("CTimer.lua:test")
    }

    /// CTimer:done(endMsg): print `end_msg` if the start message was printed.
    pub fn done(&mut self, _end_msg: &str) {
        todo!("CTimer.lua:done")
    }
}
