//! Owned, job-scoped HiGHS handle: one handle per job, destroyed exactly
//! once, no shared mutable handles (PLAN §6). API return codes are checked
//! separately from model status.

use highs_sys as ffi;
use std::ffi::{CStr, CString, c_double, c_int};
use std::path::Path;
use thiserror::Error;

mod formulation;
pub use formulation::{Column, Conflict, Formulation, Row};

#[derive(Error, Debug, Clone, PartialEq)]
pub enum HighsError {
    #[error("HiGHS api error on {op}: {code}")]
    Api { op: &'static str, code: i32 },
    #[error("HiGHS model error: {0}")]
    Model(String),
    #[error("HiGHS imported no variables")]
    EmptyModel,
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
        native_status: i32,
        reason: &'static str,
        incumbent: Option<(f64, Vec<f64>)>,
        bound: Option<f64>,
    },
    Interrupted,
    NumericFailure,
    Unknown,
}

pub struct HighsJob {
    handle: *mut std::ffi::c_void,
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
            let version = job.version()?;
            if version != "1.12.0" {
                return Err(HighsError::Model(format!(
                    "expected HiGHS 1.12.0, loaded {version}"
                )));
            }
            let width = ffi::Highs_getSizeofHighsInt(handle);
            if width as usize != size_of::<ffi::HighsInt>() || width != 4 {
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
        if code == ffi::STATUS_ERROR {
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
        let path = CString::new(path.to_str().ok_or(HighsError::InvalidUtf8)?)
            .map_err(|_| HighsError::InvalidUtf8)?;
        // SAFETY: path lives through the call.
        unsafe {
            let code = ffi::Highs_readModel(self.handle, path.as_ptr());
            if code != ffi::STATUS_OK {
                return Err(HighsError::Api {
                    op: "read_model",
                    code,
                });
            }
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

    /// Supply a primal start without changing the model's bounds.
    pub fn set_start(&mut self, values: &[f64]) -> Result<()> {
        if values.len() != self.num_col() || !values.iter().all(|v| v.is_finite()) {
            return Err(HighsError::Model("Invalid primal start".into()));
        }
        // SAFETY: HiGHS copies one value per column; absent row and dual arrays are null.
        let code = unsafe {
            ffi::Highs_setSolution(
                self.handle,
                values.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if code != ffi::STATUS_OK {
            return Err(HighsError::Api {
                op: "setSolution",
                code,
            });
        }
        Ok(())
    }

    fn incumbent(&self) -> Result<Option<(f64, Vec<f64>)>> {
        let mut status = ffi::SOLUTION_STATUS_NONE;
        // SAFETY: the handle owns this job and the buffer has one slot per column.
        unsafe {
            self.check(
                "primal_solution_status",
                ffi::Highs_getIntInfoValue(
                    self.handle,
                    c"primal_solution_status".as_ptr(),
                    &mut status,
                ),
            )?;
            if status != ffi::SOLUTION_STATUS_FEASIBLE {
                return Ok(None);
            }
            let mut values = vec![f64::NAN; self.num_col()];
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
            if !objective.is_finite() || !values.iter().all(|v| v.is_finite()) {
                return Err(HighsError::Model("non-finite primal solution".into()));
            }
            Ok(Some((objective, values)))
        }
    }

    pub fn disable_presolve(&self) -> Result<()> {
        // SAFETY: both option strings have static storage and the handle is live.
        self.check("presolve", unsafe {
            ffi::Highs_setStringOptionValue(self.handle, c"presolve".as_ptr(), c"off".as_ptr())
        })
    }

    fn double_info(&self, key: &CStr) -> Option<f64> {
        let mut value = f64::NAN;
        // SAFETY: the key lives through the call and the output is a double.
        let result =
            unsafe { ffi::Highs_getDoubleInfoValue(self.handle, key.as_ptr(), &mut value) };
        (result == ffi::STATUS_OK && value.is_finite()).then_some(value)
    }

    pub fn mip_gap(&self) -> Option<f64> {
        self.double_info(c"mip_gap").filter(|v| *v >= 0.)
    }

    pub fn mip_nodes(&self) -> Option<i64> {
        let mut nodes = -1_i64;
        // SAFETY: node count is an int64 info item even with 32-bit HighsInt.
        let code = unsafe {
            ffi::Highs_getInt64InfoValue(self.handle, c"mip_node_count".as_ptr(), &mut nodes)
        };
        (code == ffi::STATUS_OK && nodes >= 0).then_some(nodes)
    }

    fn is_mip(&self) -> Result<bool> {
        (0..self.num_col()).try_fold(false, |found, i| Ok(found || self.col_is_integral(i)?))
    }

    fn limit_reason(&self, status: i32) -> &'static str {
        match status {
            ffi::MODEL_STATUS_REACHED_TIME_LIMIT => "time_limit",
            ffi::MODEL_STATUS_REACHED_ITERATION_LIMIT => "iteration_limit",
            ffi::MODEL_STATUS_OBJECTIVE_BOUND => "objective_bound",
            ffi::MODEL_STATUS_OBJECTIVE_TARGET => "objective_target",
            ffi::MODEL_STATUS_REACHED_SOLUTION_LIMIT => {
                // HiGHS 1.12 folds node, leaf and improving-solution limits into one status.
                let mut cap = i32::MAX;
                // SAFETY: the option writes one HighsInt, checked at job creation.
                let code = unsafe {
                    ffi::Highs_getIntOptionValue(self.handle, c"mip_max_nodes".as_ptr(), &mut cap)
                };
                if code == ffi::STATUS_OK
                    && cap < i32::MAX
                    && self.mip_nodes().is_some_and(|n| n >= i64::from(cap))
                {
                    "node_limit"
                } else {
                    "solution_limit"
                }
            }
            _ => "unknown",
        }
    }

    /// Check the API result separately from model termination and primal status.
    pub fn run(&mut self) -> Result<Outcome> {
        // SAFETY: handle valid; solution buffer sized from checked counts.
        unsafe {
            self.check("run", ffi::Highs_run(self.handle))?;
            let native = ffi::Highs_getModelStatus(self.handle);

            match native {
                ffi::MODEL_STATUS_OPTIMAL => {
                    let Some((objective, values)) = self.incumbent()? else {
                        return Ok(Outcome::NumericFailure);
                    };
                    let bound = if self.is_mip()? {
                        self.double_info(c"mip_dual_bound")
                            .ok_or_else(|| HighsError::Model("missing MIP bound".into()))?
                    } else {
                        objective
                    };
                    Ok(Outcome::Optimal {
                        objective,
                        bound,
                        values,
                    })
                }
                ffi::MODEL_STATUS_INFEASIBLE => Ok(Outcome::Infeasible),
                ffi::MODEL_STATUS_UNBOUNDED => Ok(Outcome::Unbounded),
                ffi::MODEL_STATUS_UNBOUNDED_OR_INFEASIBLE => Ok(Outcome::InfeasibleOrUnbounded),
                ffi::MODEL_STATUS_REACHED_TIME_LIMIT
                | ffi::MODEL_STATUS_REACHED_ITERATION_LIMIT
                | ffi::MODEL_STATUS_OBJECTIVE_BOUND
                | ffi::MODEL_STATUS_OBJECTIVE_TARGET
                | ffi::MODEL_STATUS_REACHED_SOLUTION_LIMIT => Ok(Outcome::Limit {
                    native_status: native,
                    reason: self.limit_reason(native),
                    incumbent: self.incumbent()?,
                    bound: if self.is_mip()? {
                        self.double_info(c"mip_dual_bound")
                    } else {
                        None
                    },
                }),
                ffi::MODEL_STATUS_REACHED_INTERRUPT => Ok(Outcome::Interrupted),
                ffi::MODEL_STATUS_LOAD_ERROR
                | ffi::MODEL_STATUS_MODEL_ERROR
                | ffi::MODEL_STATUS_PRESOLVE_ERROR
                | ffi::MODEL_STATUS_SOLVE_ERROR
                | ffi::MODEL_STATUS_POSTSOLVE_ERROR
                | ffi::MODEL_STATUS_MODEL_EMPTY => {
                    Err(HighsError::Model(format!("HiGHS model status {native}")))
                }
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
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/van-loading/load.lp")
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
    fn time_limit_cannot_promote_an_empty_solution_buffer() {
        let mut job = HighsJob::new().unwrap();
        job.read_model(&lp_path()).unwrap();
        // Presolve alone can prove this tiny model optimal before the clock is checked.
        job.disable_presolve().unwrap();
        job.set_double_option("time_limit", 0.0).unwrap();
        let result = job.run().unwrap();
        assert!(
            matches!(
                result,
                Outcome::Limit {
                    native_status: ffi::MODEL_STATUS_REACHED_TIME_LIMIT,
                    reason: "time_limit",
                    incumbent: None,
                    ..
                }
            ),
            "{result:?}"
        );
    }

    #[test]
    fn original_rejects_both_crates_on_van_three() {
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
