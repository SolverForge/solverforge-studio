use super::{HighsError, HighsJob, Result, ffi};

pub struct Column {
    pub name: Option<String>,
    pub lower: f64,
    pub upper: f64,
    pub cost: f64,
    pub integer: bool,
}

pub struct Row {
    pub name: Option<String>,
    pub lower: f64,
    pub upper: f64,
    pub terms: Vec<(usize, f64)>,
}

pub struct Formulation {
    pub maximize: bool,
    pub offset: f64,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    /// Lower triangle of Q in 1/2 x'Qx, indexed by column then row.
    pub hessian: Vec<(usize, usize, f64)>,
}

fn invalid() -> HighsError {
    HighsError::Model("Invalid native formulation data".into())
}

struct Sparse {
    starts: Vec<i32>,
    indices: Vec<i32>,
    values: Vec<f64>,
}
impl Sparse {
    fn new(n: usize, nz: usize) -> Self {
        let mut starts = vec![0; n + 1];
        starts[n] = nz as i32;
        Self {
            starts,
            indices: vec![0; nz],
            values: vec![0.; nz],
        }
    }
    fn terms(&self, i: usize, limit: usize) -> Result<Vec<(usize, f64)>> {
        let range = self.starts[i] as usize..self.starts[i + 1] as usize;
        let indices = self.indices.get(range.clone()).ok_or_else(invalid)?;
        indices
            .iter()
            .zip(&self.values[range])
            .map(|(&j, &v)| {
                if j as usize >= limit || !v.is_finite() {
                    return Err(invalid());
                }
                Ok((j as usize, v))
            })
            .collect()
    }
}

pub struct Conflict {
    pub columns: Vec<(usize, &'static str)>,
    pub rows: Vec<(usize, &'static str)>,
}

impl HighsJob {
    /// An empty native result gives no evidence, e.g. for integrality-only conflicts.
    pub fn conflict(&mut self) -> Option<Conflict> {
        let (n, m) = (self.num_col(), self.num_row());
        let (mut cols, mut rows) = (0, 0);
        let (mut ci, mut cb) = (vec![-1; n], vec![-1; n]);
        let (mut ri, mut rb) = (vec![-1; m], vec![-1; m]);
        // SAFETY: all output buffers cover the full corresponding dimension;
        // an IIS can contain at most that many original indices. Leave both
        // optional status outputs null: HiGHS 1.12 copies full dimensions
        // from empty status vectors when the relaxation is feasible.
        let status = unsafe {
            ffi::Highs_getIis(
                self.handle,
                &mut cols,
                &mut rows,
                ci.as_mut_ptr(),
                ri.as_mut_ptr(),
                cb.as_mut_ptr(),
                rb.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status != ffi::STATUS_OK || (cols == 0 && rows == 0) {
            return None;
        }
        let members = |indices: Vec<i32>, bounds: Vec<i32>, count: i32| {
            let size = indices.len();
            if count as usize > size {
                return None;
            }
            indices
                .into_iter()
                .zip(bounds)
                .take(count as usize)
                .map(|(i, b)| {
                    if i as usize >= size {
                        return None;
                    }
                    let side = match b {
                        1 => "free",
                        2 => "lower",
                        3 => "upper",
                        4 => "both",
                        _ => return None,
                    };
                    Some((i as usize, side))
                })
                .collect::<Option<Vec<_>>>()
        };
        Some(Conflict {
            columns: members(ci, cb, cols)?,
            rows: members(ri, rb, rows)?,
        })
    }
    fn label(&self, i: usize, row: bool) -> Result<Option<String>> {
        let mut name = [0u8; ffi::kHighsMaximumStringLength as usize];
        // SAFETY: index comes from native dimensions; name has the documented capacity.
        let status = unsafe {
            if row {
                ffi::Highs_getRowName(self.handle, i as i32, name.as_mut_ptr().cast())
            } else {
                ffi::Highs_getColName(self.handle, i as i32, name.as_mut_ptr().cast())
            }
        };
        if status == ffi::STATUS_ERROR {
            return Ok(None);
        }
        let end = name.iter().position(|&b| b == 0).ok_or_else(invalid)?;
        if end == 0 {
            return Ok(None);
        }
        Ok(Some(
            std::str::from_utf8(&name[..end])
                .map_err(|_| HighsError::InvalidUtf8)?
                .to_owned(),
        ))
    }

    pub fn formulation(&self) -> Result<Formulation> {
        let (n, m) = (self.num_col(), self.num_row());
        // SAFETY: the job owns the handle throughout extraction.
        let (nz, nq) = unsafe {
            (
                ffi::Highs_getNumNz(self.handle) as usize,
                ffi::Highs_getHessianNumNz(self.handle) as usize,
            )
        };
        if n == 0 {
            return Err(HighsError::EmptyModel);
        }
        if n.max(m) > 1_000_000 || nz.max(nq) > 10_000_000 {
            return Err(HighsError::Model("Inspection size limit exceeded".into()));
        }
        let (mut cols, mut rows, mut nnz, mut qnz, mut sense, mut offset) = (0, 0, 0, 0, 0, 0.);
        let (mut cost, mut lower, mut upper, mut kinds) =
            (vec![0.; n], vec![0.; n], vec![0.; n], vec![0; n]);
        let (mut lo, mut hi) = (vec![0.; m], vec![0.; m]);
        let mut a = Sparse::new(m, nz);
        let mut q = Sparse::new(n, nq);
        // SAFETY: A is row-wise and Q triangular column-wise. Dimensions and both
        // nonzero counts were queried on this handle with no intervening mutation.
        let code = unsafe {
            ffi::Highs_getModel(
                self.handle,
                ffi::kHighsMatrixFormatRowwise,
                ffi::kHighsHessianFormatTriangular,
                &mut cols,
                &mut rows,
                &mut nnz,
                &mut qnz,
                &mut sense,
                &mut offset,
                cost.as_mut_ptr(),
                lower.as_mut_ptr(),
                upper.as_mut_ptr(),
                lo.as_mut_ptr(),
                hi.as_mut_ptr(),
                a.starts.as_mut_ptr(),
                a.indices.as_mut_ptr(),
                a.values.as_mut_ptr(),
                q.starts.as_mut_ptr(),
                q.indices.as_mut_ptr(),
                q.values.as_mut_ptr(),
                kinds.as_mut_ptr(),
            )
        };
        if code != ffi::STATUS_OK
            || (cols, rows, nnz, qnz) != (n as i32, m as i32, nz as i32, nq as i32)
            || !matches!(sense, -1 | 1)
            || !offset.is_finite()
        {
            return Err(invalid());
        }
        if kinds.iter().any(|k| !matches!(k, 0 | 1)) {
            return Err(HighsError::Model("Unsupported variable domain".into()));
        }
        if nq > 0 && kinds.contains(&1) {
            return Err(HighsError::Model(
                "Mixed-integer quadratic models are unsupported".into(),
            ));
        }
        let mut columns = Vec::with_capacity(n);
        let mut hessian = Vec::with_capacity(nq);
        for i in 0..n {
            if !cost[i].is_finite() || lower[i].is_nan() || upper[i].is_nan() {
                return Err(invalid());
            }
            columns.push(Column {
                name: self.label(i, false)?,
                lower: lower[i],
                upper: upper[i],
                cost: cost[i],
                integer: kinds[i] == 1,
            });
            if nq > 0 {
                for (j, v) in q.terms(i, n)? {
                    hessian.push((i, j, v));
                }
            }
        }
        let mut constraints = Vec::with_capacity(m);
        for i in 0..m {
            if lo[i].is_nan() || hi[i].is_nan() {
                return Err(invalid());
            }
            constraints.push(Row {
                name: self.label(i, true)?,
                lower: lo[i],
                upper: hi[i],
                terms: a.terms(i, n)?,
            });
        }
        Ok(Formulation {
            maximize: sense == -1,
            offset,
            columns,
            rows: constraints,
            hessian,
        })
    }

    pub fn relax_integrality(&mut self) -> Result<()> {
        // SAFETY: exclusive access to this job; no other model is affected.
        self.check("clear_integrality", unsafe {
            ffi::Highs_clearIntegrality(self.handle)
        })
    }
}
