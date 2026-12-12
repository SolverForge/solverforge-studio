fn main() {
    // The bench build tree is the pinned local source of libhighs 1.12.0
    // (32-bit HighsInt); override with HIGHS_LIB_DIR for other hosts.
    let dir = std::env::var("HIGHS_LIB_DIR").unwrap_or_else(|_| {
        "/srv/lab/dev/solverforge/solverforge-bench/build/ortools/or-tools_x86_64_openSUSE-15.6_cpp_v9.15.6755/lib64".into()
    });
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=dylib=highs");
    // Dev hosts run tests without LD_LIBRARY_PATH; packaging replaces this
    // with $ORIGIN-relative rpath next to the bundled library.
    println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
    println!("cargo:rerun-if-env-changed=HIGHS_LIB_DIR");
}
