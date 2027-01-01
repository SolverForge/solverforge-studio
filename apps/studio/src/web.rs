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
