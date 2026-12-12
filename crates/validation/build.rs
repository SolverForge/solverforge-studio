fn main() {
    // The deployed worker loads HiGHS beside itself. Development builds use
    // the same pinned install that supplies the bindings.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        for path in ["$ORIGIN", "$ORIGIN/../highs/lib"] {
            println!("cargo::rustc-link-arg-bin=studio-dispatch=-Wl,-rpath,{path}");
        }
    }
}
