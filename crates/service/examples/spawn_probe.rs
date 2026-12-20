//! Probes the client path end to end: start a service of this exact build,
//! open a project folder, print the receipt or the error.

#[cfg(windows)]
fn main() {
    let data =
        std::path::PathBuf::from(std::env::var_os("STUDIO_DATA_DIR").expect("STUDIO_DATA_DIR"));
    let project = std::env::var_os("STUDIO_PROJECT")
        .map(std::path::PathBuf::from)
        .expect("STUDIO_PROJECT");
    match studio_service::client::open_project(&data, &project) {
        Ok(reply) => println!("{reply}"),
        Err(err) => {
            eprintln!("ERR {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("windows-only probe");
    std::process::exit(2);
}
