//! The per-user Studio service: launched on demand, owns the project data.

use std::sync::{Arc, Mutex};
use studio_service::{dispatch::Service, server};

fn main() {
    let mut data_dir = std::env::var_os("STUDIO_DATA_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(Into::into))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share"))
        })
        .unwrap_or_default()
        .join("solverforge-studio");
    let mut socket = default_socket();
    if cfg!(windows) && std::env::var_os("STUDIO_DATA_DIR").is_none() {
        data_dir = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_default()
            .join("SolverForge")
            .join("Studio");
    }

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            #[cfg(target_os = "linux")]
            mode @ ("evaluate-holdout" | "rehearse-holdout") => {
                use std::io::Read;
                let (Some(root), Some(expected), None) = (args.next(), args.next(), args.next())
                else {
                    eprintln!(
                        "Usage: studio-service {mode} PRIVATE_DIRECTORY REQUEST_SHA256 < request.json"
                    );
                    std::process::exit(2);
                };
                let mut bytes = Vec::new();
                let result = std::io::stdin()
                    .take(16 << 20)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())
                    .and_then(|_| {
                        Service::evaluate_holdout(
                            std::path::Path::new(&root),
                            &expected,
                            &bytes,
                            mode == "rehearse-holdout",
                        )
                        .map_err(|e| e.message)
                    });
                match result {
                    Ok(report) => println!("{report}"),
                    Err(error) => {
                        eprintln!("Holdout evaluation refused: {error}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            #[cfg(target_os = "linux")]
            mode @ ("export-holdout" | "import-holdout") => {
                use sha2::{Digest, Sha256};
                let (Some(selection), None) = (args.next(), args.next()) else {
                    eprintln!("Usage: studio-service [--data-dir DIR] {mode} SELECTION_SHA256");
                    std::process::exit(2);
                };
                let export = || -> std::io::Result<()> {
                    let worker = std::env::current_exe()?.with_file_name("route-trial");
                    let mut digest = Sha256::new();
                    std::io::copy(&mut std::fs::File::open(worker)?, &mut digest)?;
                    let mut args = serde_json::json!({"selection":selection,"worker":format!("{:x}",digest.finalize())});
                    let op = if mode == "import-holdout" {
                        use std::io::Read;
                        let mut bytes = Vec::new();
                        std::io::stdin().take(2_097_153).read_to_end(&mut bytes)?;
                        if bytes.len() > 2_097_152 {
                            return Err(std::io::Error::other("Holdout report exceeds 2 MiB"));
                        }
                        args["report"] = serde_json::from_slice(&bytes)?;
                        "study.import_holdout"
                    } else {
                        "study.handoff"
                    };
                    let reply = studio_service::client::request(&data_dir, op, None, args)?;
                    if reply["ok"] != true {
                        return Err(std::io::Error::other(
                            reply["error"]
                                .as_str()
                                .unwrap_or("Handoff denied")
                                .to_owned(),
                        ));
                    }
                    serde_json::to_writer(
                        std::io::stdout().lock(),
                        if mode == "import-holdout" {
                            &reply
                        } else {
                            &reply["packet"]
                        },
                    )?;
                    Ok(())
                };
                if let Err(error) = export() {
                    eprintln!("{mode}: {error}");
                    std::process::exit(1);
                }
                return;
            }
            "export-dispatch" => {
                let (Some(destination), None) = (args.next(), args.next()) else {
                    eprintln!("Usage: studio-service export-dispatch NEW_DIRECTORY");
                    std::process::exit(2);
                };
                match studio_service::optimizer::export_dispatch(&destination, Some(&data_dir)) {
                    Ok(path) => println!("Exported dispatch source to {path}"),
                    Err(error) => {
                        eprintln!("Dispatch export failed: {}", error.message);
                        std::process::exit(1);
                    }
                }
                return;
            }
            "workbench" => {
                let action = args.next().unwrap_or_else(|| "status".into());
                if args.next().is_some()
                    || !matches!(action.as_str(), "status" | "install" | "models" | "runs")
                {
                    eprintln!(
                        "Usage: studio-service [--data-dir DIR] workbench [status|install|models|runs]"
                    );
                    std::process::exit(2);
                }
                let reply = studio_service::client::workbench_command(&data_dir, &action);
                println!("{reply:#}");
                if reply["ok"] != true {
                    std::process::exit(1);
                }
                return;
            }
            "--data-dir" => {
                data_dir = args
                    .next()
                    .map(std::path::PathBuf::from)
                    .unwrap_or(data_dir)
            }
            "--mcp" => {
                let (Some(project), None) = (args.next(), args.next()) else {
                    eprintln!(
                        "Expected --data-dir DIR --mcp PROJECT. Reconnect legacy registrations in Hermes."
                    );
                    std::process::exit(2);
                };
                if studio_service::mcp::serve(&data_dir, project).is_err() {
                    eprintln!("Studio MCP transport closed");
                    std::process::exit(1);
                }
                return;
            }
            "--socket" => socket = args.next().map(std::path::PathBuf::from).unwrap_or(socket),
            _ => {}
        }
    }

    let listener = match server::bind(&socket) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("studio-service: cannot bind {}: {err}", socket.display());
            std::process::exit(1);
        }
    };
    // Only the socket owner can mark previous workers interrupted or recover jobs.
    let service = match Service::open(&data_dir) {
        Ok(service) => service,
        Err(err) => {
            eprintln!("studio-service: {err}");
            std::process::exit(1);
        }
    };
    service.resume_workbench();
    println!("studio-service: listening on {}", socket.display());
    if let Err(err) = server::serve(listener, Arc::new(Mutex::new(service))) {
        eprintln!("studio-service: {err}");
        std::process::exit(1);
    }
}

fn default_socket() -> std::path::PathBuf {
    std::env::var_os("STUDIO_SOCKET")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("XDG_RUNTIME_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_default()
                .join("solverforge-studio/service.sock")
        })
}
