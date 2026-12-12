fn main() {
    // The deployed worker loads HiGHS beside itself. Development builds use
    // the same pinned install that supplies the bindings.
    let origin = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => "$ORIGIN",
        Ok("macos") => "@loader_path",
        _ => return,
    };
    for path in [origin.to_string(), format!("{origin}/../highs/lib")] {
        println!("cargo::rustc-link-arg-bin=studio-dispatch=-Wl,-rpath,{path}");
    }
}
