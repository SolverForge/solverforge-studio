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
    let mut reservation = Vec::<u8>::new();
    let bounded = reservation.try_reserve_exact(513 << 20).is_err();
    unsafe extern "C" {
        fn fork() -> i32;
        fn _exit(code: i32) -> !;
        fn waitpid(pid: i32, status: *mut i32, flags: i32) -> i32;
    }
    // SAFETY: the helper has joined, and a child exits immediately.
    let pid = unsafe { fork() };
    let single =
        pid == -1 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::PermissionDenied;
    if pid == 0 {
        unsafe { _exit(0) }
    }
    if pid > 0 {
        unsafe {
            waitpid(pid, std::ptr::null_mut(), 0);
        }
    }
    let runtime = std::fs::read_dir("/lib64").unwrap().count();
    let scoped = std::fs::read("/trial.toml").is_ok()
        && std::fs::OpenOptions::new()
            .write(true)
            .open("/trial.toml")
            .is_err()
        && std::fs::File::open(env!("UNSELECTED_CASE")).is_err();
    println!(
        "{{\"denied\":{},\"parallelism\":{},\"bounded\":{bounded},\"single\":{single},\"runtime\":{runtime},\"scoped\":{scoped}}}",
        result.0, result.1
    );
}
