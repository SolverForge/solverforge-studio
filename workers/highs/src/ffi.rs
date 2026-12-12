//! Raw HiGHS 1.12.0 C ABI (32-bit HighsInt). Every unsafe call in the crate
//! lives here and in the owning wrapper; production will replace these
//! declarations with pinned `highs-sys` bindings (PLAN §6).

#![allow(non_snake_case, dead_code)]

use std::ffi::{c_char, c_double, c_int, c_void};

pub type H = *mut c_void;
pub type S = *const c_char;

unsafe extern "C" {
    pub fn Highs_create() -> H;
    pub fn Highs_destroy(h: H);
    pub fn Highs_version() -> S;
    pub fn Highs_getSizeofHighsInt(h: H) -> c_int;
    pub fn Highs_getInfinity(h: H) -> c_double;
    pub fn Highs_readModel(h: H, path: S) -> c_int;
    pub fn Highs_getNumCol(h: H) -> c_int;
    pub fn Highs_getNumRow(h: H) -> c_int;
    pub fn Highs_getColByName(h: H, name: S, i: *mut c_int) -> c_int;
    pub fn Highs_getRowByName(h: H, name: S, i: *mut c_int) -> c_int;
    pub fn Highs_getColIntegrality(h: H, i: c_int, t: *mut c_int) -> c_int;
    pub fn Highs_changeColBounds(h: H, i: c_int, l: c_double, u: c_double) -> c_int;
    pub fn Highs_changeRowBounds(h: H, i: c_int, l: c_double, u: c_double) -> c_int;
    pub fn Highs_setBoolOptionValue(h: H, k: S, v: c_int) -> c_int;
    pub fn Highs_setIntOptionValue(h: H, k: S, v: c_int) -> c_int;
    pub fn Highs_setDoubleOptionValue(h: H, k: S, v: c_double) -> c_int;
    pub fn Highs_run(h: H) -> c_int;
    pub fn Highs_getModelStatus(h: H) -> c_int;
    pub fn Highs_getSolution(
        h: H,
        x: *mut c_double,
        d: *mut c_double,
        r: *mut c_double,
        s: *mut c_double,
    ) -> c_int;
    pub fn Highs_getObjectiveValue(h: H) -> c_double;
    pub fn Highs_getDoubleInfoValue(h: H, k: S, v: *mut c_double) -> c_int;
}

/// HiGHS API return codes, distinct from model status (PLAN §6).
pub mod ret {
    pub const OK: i32 = 0;
    pub const WARNING: i32 = 1;
    pub const ERROR: i32 = -1;
}

/// Native HiGHS model statuses, from lp_data/HConst.h of the pinned build,
/// preserved separately from our verdicts (PLAN §6).
pub mod model_status {
    pub const NOTSET: i32 = 0;
    pub const LOAD_ERROR: i32 = 1;
    pub const MODEL_ERROR: i32 = 2;
    pub const PRESOLVE_ERROR: i32 = 3;
    pub const SOLVE_ERROR: i32 = 4;
    pub const POSTSOLVE_ERROR: i32 = 5;
    pub const MODEL_EMPTY: i32 = 6;
    pub const OPTIMAL: i32 = 7;
    pub const INFEASIBLE: i32 = 8;
    pub const UNBOUNDED_OR_INFEASIBLE: i32 = 9;
    pub const UNBOUNDED: i32 = 10;
    pub const OBJECTIVE_BOUND: i32 = 11;
    pub const OBJECTIVE_TARGET: i32 = 12;
    pub const TIME_LIMIT: i32 = 13;
    pub const ITERATION_LIMIT: i32 = 14;
    pub const UNKNOWN: i32 = 15;
    pub const SOLUTION_LIMIT: i32 = 16;
    pub const INTERRUPT: i32 = 17;
    pub const MEMORY_LIMIT: i32 = 18;
    pub const HIGHS_INTERRUPT: i32 = 19;
}
