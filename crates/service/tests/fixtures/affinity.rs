//! A child thread must inherit the worker's one CPU and be unable to widen it.
fn main() {
    let allowed = [u64::MAX; 16];
    let result = std::thread::spawn(move || {
        unsafe extern "C" {
            fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32;
        }
        // SAFETY: allowed is an initialized 1024-bit mask for the calling thread.
        let rc = unsafe { sched_setaffinity(0, size_of_val(&allowed), allowed.as_ptr()) };
        let denied = rc == -1
            && std::io::Error::last_os_error().kind() == std::io::ErrorKind::PermissionDenied;
        (denied, std::thread::available_parallelism().unwrap().get())
    })
    .join()
    .unwrap();
    println!("{{\"denied\":{},\"parallelism\":{}}}", result.0, result.1);
}
