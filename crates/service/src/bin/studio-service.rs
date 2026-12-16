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

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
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
