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
        "workbench.browser_images" => 5,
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
        if mode == 5 {
            return done(match save_images(&reply) {
                Ok(files) => json!({"ok":true,"files":files}),
                Err(error) => json!({"ok":false,"error":error.to_string()}),
            });
        }
        body["args"]["files"] = reply["files"].take();
        send(body, done);
    };
    let callback = Box::into_raw(Box::new(Callback(Box::new(picked))));
    // Selection, cancellation and read errors each deliver one callback.
    unsafe { studio_pick(callback.cast(), mode) };
}
fn save_images(reply: &Value) -> std::io::Result<Vec<std::path::PathBuf>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let root = crate::bridge::launcher_options().0.join("draft-images");
    let mut paths = Vec::new();
    for file in reply["files"].as_array().into_iter().flatten() {
        let name = file["name"].as_str().unwrap_or_default();
        if std::path::Path::new(name)
            .file_name()
            .and_then(|n| n.to_str())
            != Some(name)
        {
            return Err(std::io::Error::other("Invalid image name"));
        }
        let dir = root.join(studio_project::RequestId::generate().as_str());
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(name);
        let bytes = STANDARD
            .decode(file["data"].as_str().unwrap_or_default())
            .map_err(std::io::Error::other)?;
        std::fs::write(&path, bytes)?;
        paths.push(path);
    }
    Ok(paths)
}

pub fn images(files: &[String]) -> std::io::Result<Vec<String>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let root = crate::bridge::launcher_options().0.join("draft-images");
    let mut total = 0;
    files
        .iter()
        .map(|name| {
            let path = std::fs::canonicalize(name)?;
            if !path.starts_with(&root) || files.len() > 10 {
                return Err(std::io::Error::other("Select up to ten local images"));
            }
            total += path.metadata()?.len();
            if total > 10 * 1024 * 1024 {
                return Err(std::io::Error::other("Attachments exceed 10 MiB"));
            }
            Ok(STANDARD.encode(std::fs::read(path)?))
        })
        .collect()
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
