use crate::native::ffi;
use cxx_qt_lib::QString;

#[unsafe(no_mangle)]
pub extern "C" fn studio_web_initialize() -> bool {
    if ffi::register_bundled_fonts() != 0 {
        return false;
    }
    ffi::apply_application_font(&QString::from(crate::fonts::BODY));
    ffi::apply_controls_style(&QString::from("ai.solverforge.studio.style"));
    true
}

use serde_json::{Value, json};
struct Callback(Box<dyn FnOnce(Value)>);
unsafe extern "C" {
    fn studio_request(callback: *mut std::ffi::c_void, data: *const u8, len: usize);
}
pub fn request(
    op: &str,
    project: &str,
    revision: &str,
    args: Value,
    done: impl FnOnce(Value) + 'static,
) {
    let body=json!({"id":studio_project::RequestId::generate(),"op":op,"project":project,"revision":revision,"args":args}).to_string();
    let callback = Box::into_raw(Box::new(Callback(Box::new(done))));
    // The bridge copies body synchronously and returns ownership once, on finished.
    unsafe { studio_request(callback.cast(), body.as_ptr(), body.len()) };
}
#[unsafe(no_mangle)]
unsafe extern "C" fn studio_complete(callback: *mut std::ffi::c_void, data: *const u8, len: usize) {
    // Qt owns bytes until this invocation returns, including on HTTP errors.
    let callback = unsafe { Box::from_raw(callback.cast::<Callback>()) };
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    (callback.0)(serde_json::from_slice(bytes).unwrap_or_else(
        |_| json!({"ok":false,"error":"Cannot reach the Studio workspace. Reload to reconnect."}),
    ));
}
