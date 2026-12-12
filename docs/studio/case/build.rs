fn main() {
    // Same pinned local libhighs as workers/highs; the plan's explicit probe
    // command keeps working and adds its own -L native path on top.
    let dir = std::env::var("HIGHS_LIB_DIR").unwrap_or_else(|_| {
        "/srv/lab/dev/solverforge/solverforge-bench/build/ortools/or-tools_x86_64_openSUSE-15.6_cpp_v9.15.6755/lib64".into()
    });
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rerun-if-env-changed=HIGHS_LIB_DIR");
}
