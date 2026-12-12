//! Standalone probe only: HiGHS 1.12 with 32-bit HighsInt. Production uses generated bindings.
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::null_mut;
type H = *mut c_void;
type S = *const c_char;
#[link(name = "highs")]
unsafe extern "C" {
    fn Highs_create() -> H;
    fn Highs_destroy(h: H);
    fn Highs_version() -> S;
    fn Highs_getSizeofHighsInt(h: H) -> i32;
    fn Highs_getInfinity(h: H) -> f64;
    fn Highs_readModel(h: H, path: S) -> i32;
    fn Highs_getNumCol(h: H) -> i32;
    fn Highs_getNumRow(h: H) -> i32;
    fn Highs_getColByName(h: H, name: S, i: *mut i32) -> i32;
    fn Highs_getColIntegrality(h: H, i: i32, t: *mut i32) -> i32;
    fn Highs_getRowByName(h: H, name: S, i: *mut i32) -> i32;
    fn Highs_changeColBounds(h: H, i: i32, l: f64, u: f64) -> i32;
    fn Highs_changeRowBounds(h: H, i: i32, l: f64, u: f64) -> i32;
    fn Highs_setBoolOptionValue(h: H, k: S, v: i32) -> i32;
    fn Highs_setIntOptionValue(h: H, k: S, v: i32) -> i32;
    fn Highs_setDoubleOptionValue(h: H, k: S, v: f64) -> i32;
    fn Highs_run(h: H) -> i32;
    fn Highs_getModelStatus(h: H) -> i32;
    fn Highs_getSolution(h: H, x: *mut f64, d: *mut f64, r: *mut f64, s: *mut f64) -> i32;
    fn Highs_getObjectiveValue(h: H) -> f64;
    fn Highs_getDoubleInfoValue(h: H, k: S, v: *mut f64) -> i32;
}
struct Handle(H);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { Highs_destroy(self.0) }
    }
}
#[track_caller]
fn ok(code: i32) {
    assert_eq!(code, 0, "HiGHS warning/error")
}
// Pins: 0 = free; 2 and 3 select vans. Each solve starts from a fresh LP.
fn solve(path: &CStr, pins: [usize; 2], mutate: bool) -> Option<([usize; 2], i32)> {
    // SAFETY: single owner, names live through calls, x sized to checked model.
    unsafe {
        let h = Highs_create();
        assert!(!h.is_null());
        let _guard = Handle(h);
        assert_eq!(Highs_getSizeofHighsInt(h), 4);
        ok(Highs_setBoolOptionValue(h, c"output_flag".as_ptr(), 0));
        ok(Highs_setIntOptionValue(h, c"threads".as_ptr(), 1));
        for key in [c"mip_rel_gap", c"mip_abs_gap"] {
            ok(Highs_setDoubleOptionValue(h, key.as_ptr(), 0.));
        }
        ok(Highs_readModel(h, path.as_ptr()));
        assert_eq!((Highs_getNumCol(h), Highs_getNumRow(h)), (4, 4));
        let mut row = -1;
        ok(Highs_getRowByName(h, c"van3".as_ptr(), &mut row));
        if mutate {
            ok(Highs_changeRowBounds(h, row, -Highs_getInfinity(h), 2.));
        }
        let ids = [[c"a2", c"a3"], [c"b2", c"b3"]].map(|pair| {
            pair.map(|name| {
                let mut i = -1;
                ok(Highs_getColByName(h, name.as_ptr(), &mut i));
                let mut t = -1;
                ok(Highs_getColIntegrality(h, i, &mut t));
                assert_eq!(t, 1);
                i
            })
        });
        for (pair, v) in ids.into_iter().zip(pins) {
            if v != 0 {
                ok(Highs_changeColBounds(h, pair[v - 2], 1., 1.));
            }
        }
        ok(Highs_run(h));
        match Highs_getModelStatus(h) {
            8 => return None,
            7 => (),
            s => panic!("unexpected status {s}"),
        }
        let mut x = [0f64; 4];
        ok(Highs_getSolution(
            h,
            x.as_mut_ptr(),
            null_mut(),
            null_mut(),
            null_mut(),
        ));
        let p = ids.map(|[a, b]| {
            let u = x[a as usize];
            let v = x[b as usize];
            if u.abs() < 1e-8 && (v - 1.).abs() < 1e-8 {
                3
            } else {
                assert!((u - 1.).abs() < 1e-8 && v.abs() < 1e-8);
                2
            }
        });
        let mut bound = 0.;
        ok(Highs_getDoubleInfoValue(
            h,
            c"mip_dual_bound".as_ptr(),
            &mut bound,
        ));
        let z = Highs_getObjectiveValue(h);
        assert!((z - bound).abs() < 1e-8 && (z - z.round()).abs() < 1e-8);
        Some((p, z.round() as i32))
    }
}
fn main() {
    let path = CString::new(std::env::args().nth(1).expect("check load.lp")).unwrap();
    let run = |p, m| solve(&path, p, m);
    println!(
        "HiGHS {} | C-100 C-101 | loads V2 V3 | original | mutant (min)",
        unsafe { CStr::from_ptr(Highs_version()) }.to_str().unwrap()
    );
    let mut errors = vec![];
    for a in [2, 3] {
        for b in [2, 3] {
            let p = [a, b];
            let n = p.iter().filter(|&&v| v == 2).count();
            let loads = [98 + n, 101 - n];
            let cost = 9 * i32::from(a == 2) + 6 * i32::from(b == 2);
            let good = run(p, false);
            let bad = run(p, true);
            assert_eq!(good, loads.iter().all(|&x| x <= 100).then_some((p, cost)));
            assert_eq!(bad, Some((p, cost)));
            if good != bad {
                errors.push(p);
            }
            println!(
                "{a} {b} | {} {} | {} | {cost}",
                loads[0],
                loads[1],
                good.map_or("infeasible".to_owned(), |(_, c)| c.to_string())
            );
        }
    }
    assert_eq!(errors, [[3, 3]]);
    assert_eq!(run([0, 0], true), Some(([3, 3], 0)));
    let repair = run([3, 0], false);
    assert_eq!(repair, Some(([3, 2], 6)));
    assert_eq!(repair, run([0, 0], false));
    assert_eq!(run([0, 2], false), run([0, 2], true));
    println!(
        "PASS: one false acceptance; freeze C-100, move C-101 to Van 2. Cost = bound = 6 min."
    );
}
