fn main() {
    pkg_config::Config::new()
        .exactly_version("1.12.0")
        .cargo_metadata(false)
        .probe("highs")
        .expect("install HiGHS 1.12.0 or run bash ci/highs.sh");
}
