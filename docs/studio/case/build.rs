fn main() {
    // Same pinned libhighs as workers/highs: the one ci/highs.sh builds into
    // target/highs unless HIGHS_LIB_DIR names another HiGHS 1.12.0.
    let dir = std::env::var("HIGHS_LIB_DIR").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target/highs/lib").into()
    });
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rerun-if-env-changed=HIGHS_LIB_DIR");
}
