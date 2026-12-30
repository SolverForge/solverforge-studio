//! Qt application APIs without a cxx-qt-lib wrapper (C++ only where
//! the bridge has no binding).

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;

        include!("native.h");
        #[namespace = "studio"]
        fn configure_renderer();
        #[namespace = "studio"]
        fn register_bundled_fonts() -> i32;
        #[namespace = "studio"]
        fn apply_application_font(family: &QString);
        #[namespace = "studio"]
        fn font_families() -> QStringList;
        #[namespace = "studio"]
        fn apply_controls_style(uri: &QString);
        #[namespace = "studio"]
        fn set_application_icon();
        #[namespace = "studio"]
        fn save_clipboard_image(path: &QString) -> bool;
        #[namespace = "studio"]
        fn copy_text(text: &QString);
        #[namespace = "studio"]
        fn open_folder(path: &QString) -> bool;
    }
}
