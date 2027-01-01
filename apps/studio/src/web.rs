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
    fn studio_pick(callback: *mut std::ffi::c_void, mode: i32);
    fn studio_download(bytes: *const u8, size: usize, name: *const u8, count: usize);
    fn studio_request(callback: *mut std::ffi::c_void, data: *const u8, len: usize, poll: i32);
}
pub fn request(
    op: &str,
    project: &str,
    revision: &str,
    args: Value,
    done: impl FnOnce(Value) + 'static,
) {
    let mut body = json!({"id":studio_project::RequestId::generate(),"op":op,"project":project,"revision":revision,"args":args});
    let mode = match op {
        "project.upload" | "directory.select" | "workbench.model_upload" => 1,
        "check.import" | "workbench.profile_import" => 2,
        "workbench.browser_file" => 3,
        "project.files" => {
            body["op"] = json!("project.upload");
            4
        }
        _ => return send(body, done),
    };
    let picked = move |mut reply: Value| {
        if reply["ok"] != true || mode == 3 {
            return done(reply);
        }
        body["args"]["files"] = reply["files"].take();
        send(body, done);
    };
    let callback = Box::into_raw(Box::new(Callback(Box::new(picked))));
    // Selection, cancellation and read errors each deliver one callback.
    unsafe { studio_pick(callback.cast(), mode) };
}
fn send(body: Value, done: impl FnOnce(Value) + 'static) {
    let poll = i32::from(body["op"] == "pi.events");
    let body = body.to_string();
    let callback = Box::into_raw(Box::new(Callback(Box::new(done))));
    // The bridge copies body synchronously and returns ownership once, on finished.
    unsafe { studio_request(callback.cast(), body.as_ptr(), body.len(), poll) };
}
#[unsafe(no_mangle)]
unsafe extern "C" fn studio_complete(callback: *mut std::ffi::c_void, data: *const u8, len: usize) {
    // Qt owns bytes until this invocation returns, including on HTTP errors.
    let callback = unsafe { Box::from_raw(callback.cast::<Callback>()) };
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    let mut reply: Value = serde_json::from_slice(bytes).unwrap_or_else(
        |_| json!({"ok":false,"error":"Cannot reach the Studio workspace. Reload to reconnect."}),
    );
    if reply["ok"] == true
        && let (Some(data), Some(name)) = (reply["download"].as_str(), reply["path"].as_str())
    {
        // Both strings are copied into a browser Blob before returning.
        unsafe { studio_download(data.as_ptr(), data.len(), name.as_ptr(), name.len()) };
        reply["download"] = Value::Null;
    }
    (callback.0)(reply);
}
