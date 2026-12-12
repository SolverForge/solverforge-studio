//! Owned, job-scoped HiGHS handle: one handle per job, destroyed exactly
//! once, no shared mutable handles (PLAN §6). API return codes are checked
//! separately from model status.

use crate::ffi::{self, ret};
use std::ffi::{CStr, CString, c_double, c_int};
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug, Clone, PartialEq)]
pub enum HighsError {
    #[error("HiGHS api error on {op}: {code}")]
    Api { op: &'static str, code: i32 },
    #[error("HiGHS model error: {0}")]
    Model(String),
    #[error("invalid utf-8 in HiGHS string")]
    InvalidUtf8,
}

type Result<T> = std::result::Result<T, HighsError>;

/// Typed model outcome. Limits carry whether an incumbent exists; nothing is
/// silently relaxed (PLAN §6).
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Optimal {
        objective: f64,
        bound: f64,
        values: Vec<f64>,
    },
    Infeasible,
    Unbounded,
    InfeasibleOrUnbounded,
    Limit {
        incumbent: Option<(f64, Vec<f64>)>,
        bound: Option<f64>,
    },
    Interrupted,
    NumericFailure,
    Unknown,
}

pub struct HighsJob {
    handle: ffi::H,
}

impl HighsJob {
    /// Create a handle, verify the ABI width, and quiet the solver output.
    pub fn new() -> Result<Self> {
        // SAFETY: paired create/destroy below; the handle stays private.
        unsafe {
            let handle = ffi::Highs_create();
            if handle.is_null() {
                return Err(HighsError::Model("Highs_create returned null".into()));
            }
            let job = Self { handle };
            job.check("sizeofInt", ffi::Highs_getSizeofHighsInt(handle))?;
            let width = ffi::Highs_getSizeofHighsInt(handle);
            if width != 4 {
                return Err(HighsError::Model(format!(
                    "expected 32-bit HighsInt, got {width}"
                )));
            }
            job.set_bool("output_flag", false)?;
            Ok(job)
        }
    }

    pub fn version(&self) -> Result<String> {
        // SAFETY: static C string owned by HiGHS.
        unsafe {
            CStr::from_ptr(ffi::Highs_version())
                .to_str()
                .map(str::to_owned)
                .map_err(|_| HighsError::InvalidUtf8)
        }
    }

    fn check(&self, op: &'static str, code: i32) -> Result<()> {
        if code == ret::ERROR {
            Err(HighsError::Api { op, code })
        } else {
            Ok(())
        }
    }

    fn set_bool(&self, key: &str, value: bool) -> Result<()> {
        let key = CString::new(key).map_err(|_| HighsError::InvalidUtf8)?;
        // SAFETY: key lives through the call; handle is valid.
        unsafe {
            self.check(
                "set_bool_option",
                ffi::Highs_setBoolOptionValue(self.handle, key.as_ptr(), value as c_int),
            )
        }
    }

    pub fn set_int_option(&self, key: &str, value: i32) -> Result<()> {
        let key = CString::new(key).map_err(|_| HighsError::InvalidUtf8)?;
        // SAFETY: as above.
        unsafe {
            self.check(
                "set_int_option",
                ffi::Highs_setIntOptionValue(self.handle, key.as_ptr(), value),
            )
        }
    }

    pub fn set_double_option(&self, key: &str, value: f64) -> Result<()> {
        let key = CString::new(key).map_err(|_| HighsError::InvalidUtf8)?;
        // SAFETY: as above.
        unsafe {
            self.check(
                "set_double_option",
                ffi::Highs_setDoubleOptionValue(self.handle, key.as_ptr(), value),
            )
        }
    }

    /// Read an LP/MPS file. Model errors are reported, not guessed.
    pub fn read_model(&self, path: &Path) -> Result<usize> {
        let path =
            CString::new(path.to_string_lossy().as_bytes()).map_err(|_| HighsError::InvalidUtf8)?;
        // SAFETY: path lives through the call.
        unsafe {
            self.check(
                "read_model",
                ffi::Highs_readModel(self.handle, path.as_ptr()),
            )?;
            Ok(self.num_col())
        }
    }

    pub fn num_col(&self) -> usize {
        // SAFETY: handle valid; count reads are infallible.
        unsafe { ffi::Highs_getNumCol(self.handle) as usize }
    }

    pub fn num_row(&self) -> usize {
        // SAFETY: handle valid.
        unsafe { ffi::Highs_getNumRow(self.handle) as usize }
    }

    pub fn col_index(&self, name: &str) -> Result<usize> {
        let name = CString::new(name).map_err(|_| HighsError::InvalidUtf8)?;
        let mut index: c_int = -1;
        // SAFETY: name and index live through the call.
        unsafe {
            self.check(
                "get_col_by_name",
                ffi::Highs_getColByName(self.handle, name.as_ptr(), &mut index),
            )?;
        }
        if index < 0 {
            return Err(HighsError::Model(format!("no column named {name:?}")));
        }
        Ok(index as usize)
    }

    pub fn row_index(&self, name: &str) -> Result<usize> {
        let name = CString::new(name).map_err(|_| HighsError::InvalidUtf8)?;
        let mut index: c_int = -1;
        // SAFETY: as above.
        unsafe {
            self.check(
                "get_row_by_name",
                ffi::Highs_getRowByName(self.handle, name.as_ptr(), &mut index),
            )?;
        }
        if index < 0 {
            return Err(HighsError::Model(format!("no row named {name:?}")));
        }
        Ok(index as usize)
    }

    /// True when column `index` is declared integral.
    pub fn col_is_integral(&self, index: usize) -> Result<bool> {
        let mut kind: c_int = -1;
        // SAFETY: handle and index live through the call.
        unsafe {
            self.check(
                "get_col_integrality",
                ffi::Highs_getColIntegrality(self.handle, index as c_int, &mut kind),
            )?;
        }
        Ok(kind == 1)
    }

    pub fn change_col_bounds(&self, index: usize, lower: f64, upper: f64) -> Result<()> {
        // SAFETY: handle and index live through the call.
        unsafe {
            self.check(
                "change_col_bounds",
                ffi::Highs_changeColBounds(
                    self.handle,
                    index as c_int,
                    lower as c_double,
                    upper as c_double,
                ),
            )
        }
    }

    pub fn change_row_bounds(&self, index: usize, lower: f64, upper: f64) -> Result<()> {
        // SAFETY: handle and index live through the call.
        unsafe {
            self.check(
                "change_row_bounds",
                ffi::Highs_changeRowBounds(
                    self.handle,
                    index as c_int,
                    lower as c_double,
                    upper as c_double,
                ),
            )
        }
    }

    fn infinity(&self) -> f64 {
        // SAFETY: handle valid.
        unsafe { ffi::Highs_getInfinity(self.handle) }
    }

    /// Pin a variable to `value` (1/0 for binaries) — used for completion
    /// checks and restricted repairs (PLAN §6).
    pub fn pin_col(&self, index: usize, value: f64) -> Result<()> {
        self.change_col_bounds(index, value, value)
    }

    /// Change a named `<=` row's upper bound in memory (fault seeding and
    /// what-if analysis).
    pub fn set_row_upper(&self, name: &str, upper: f64) -> Result<()> {
        let row = self.row_index(name)?;
        self.change_row_bounds(row, -self.infinity(), upper)
    }

    /// Solve and classify. API return codes checked separately from model
    /// status; every HiGHS status maps to a distinct outcome.
    pub fn run(&mut self) -> Result<Outcome> {
        // SAFETY: handle valid; solution buffer sized from checked counts.
        unsafe {
            self.check("run", ffi::Highs_run(self.handle))?;
            let native = ffi::Highs_getModelStatus(self.handle);
            use ffi::model_status as ms;
            match native {
                ms::OPTIMAL => {
                    let n = self.num_col();
                    let mut values = vec![0f64; n];
                    self.check(
                        "get_solution",
                        ffi::Highs_getSolution(
                            self.handle,
                            values.as_mut_ptr(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        ),
                    )?;
                    let objective = ffi::Highs_getObjectiveValue(self.handle);
                    let mut bound = 0f64;
                    let bound_key =
                        CString::new("mip_dual_bound").map_err(|_| HighsError::InvalidUtf8)?;
                    self.check(
                        "get_double_info",
                        ffi::Highs_getDoubleInfoValue(self.handle, bound_key.as_ptr(), &mut bound),
                    )?;
                    Ok(Outcome::Optimal {
                        objective,
                        bound,
                        values,
                    })
                }
                ms::INFEASIBLE => Ok(Outcome::Infeasible),
                ms::UNBOUNDED => Ok(Outcome::Unbounded),
                ms::UNBOUNDED_OR_INFEASIBLE => Ok(Outcome::InfeasibleOrUnbounded),
                ms::TIME_LIMIT
                | ms::ITERATION_LIMIT
                | ms::OBJECTIVE_BOUND
                | ms::OBJECTIVE_TARGET
                | ms::SOLUTION_LIMIT => {
                    let n = self.num_col();
                    let mut values = vec![0f64; n];
                    let has_solution = n > 0
                        && ffi::Highs_getSolution(
                            self.handle,
                            values.as_mut_ptr(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        ) == ret::OK;
                    let incumbent = has_solution
                        .then(|| (ffi::Highs_getObjectiveValue(self.handle), values.clone()));
                    let mut bound = 0f64;
                    let bound_key =
                        CString::new("mip_dual_bound").map_err(|_| HighsError::InvalidUtf8)?;
                    let bound_ok =
                        ffi::Highs_getDoubleInfoValue(self.handle, bound_key.as_ptr(), &mut bound)
                            == ret::OK;
                    Ok(Outcome::Limit {
                        incumbent,
                        bound: bound_ok.then_some(bound),
                    })
                }
                ms::INTERRUPT | ms::HIGHS_INTERRUPT => Ok(Outcome::Interrupted),
                ms::LOAD_ERROR
                | ms::MODEL_ERROR
                | ms::PRESOLVE_ERROR
                | ms::SOLVE_ERROR
                | ms::POSTSOLVE_ERROR
                | ms::MODEL_EMPTY => Err(HighsError::Model(format!("HiGHS model status {native}"))),
                _ => Ok(Outcome::Unknown),
            }
        }
    }
}

impl Drop for HighsJob {
    fn drop(&mut self) {
        // SAFETY: destroyed exactly once; no callbacks reference the handle.
        unsafe { ffi::Highs_destroy(self.handle) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn lp_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/studio/case/load.lp")
    }

    #[test]
    fn reads_model_and_solves_original_to_optimal() {
        let mut job = HighsJob::new().unwrap();
        assert!(job.version().unwrap().starts_with("1.12"));
        assert_eq!(job.read_model(&lp_path()).unwrap(), 4);
        assert_eq!(job.num_row(), 4);
        let a2 = job.col_index("a2").unwrap();
        assert!(job.col_is_integral(a2).unwrap());
        let outcome = job.run().unwrap();
        let Outcome::Optimal {
            objective, bound, ..
        } = outcome
        else {
            panic!("expected optimal, got {outcome:?}");
        };
        assert!((objective - 6.0).abs() < 1e-8);
        assert!((bound - objective).abs() < 1e-8);
    }

    #[test]
    fn infeasible_and_mutant_bounds_are_distinct_outcomes() {
        let mut job = HighsJob::new().unwrap();
        job.read_model(&lp_path()).unwrap();
        // Pin C-100 and C-101 to van 3: capacity row van3 makes it infeasible.
        let a3 = job.col_index("a3").unwrap();
        let b3 = job.col_index("b3").unwrap();
        job.pin_col(a3, 1.0).unwrap();
        job.pin_col(b3, 1.0).unwrap();
        assert_eq!(job.run().unwrap(), Outcome::Infeasible);
    }

    #[test]
    fn unknown_names_are_model_errors_not_panics() {
        let job = HighsJob::new().unwrap();
        job.read_model(&lp_path()).unwrap();
        assert!(job.col_index("zz9").is_err());
        assert!(job.row_index("zz9").is_err());
    }
}
