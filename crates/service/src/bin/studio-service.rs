//! The per-user Studio service: launched on demand, owns the project data.

use std::sync::{Arc, Mutex};
use studio_service::{dispatch::Service, server};

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "export-studies")
    {
        let args = std::env::args_os().skip(2).collect::<Vec<_>>();
        if args.len() != 4 || args[0] != "--data-dir" || args[2] != "--out" {
            eprintln!("Usage: studio-service export-studies --data-dir DIR --out FILE");
            std::process::exit(2);
        }
        let out = std::path::Path::new(&args[3]);
        if let Err(error) =
            studio_service::legacy_archive::export(std::path::Path::new(&args[1]), out)
        {
            eprintln!("Archive failed: {error}");
            std::process::exit(1);
        }
        println!("Exported to {}", out.display());
        return;
    }
    #[cfg(target_os = "linux")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--engine-scope")
    {
        if let Err(error) = studio_service::limits::enter() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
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
                if args.next().is_some() || !matches!(action.as_str(), "status" | "models" | "runs")
                {
                    eprintln!(
                        "Usage: studio-service [--data-dir DIR] workbench [status|models|runs]"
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
            "catalog" | "call" => {
                let result = match (arg.as_str(), args.next(), args.next()) {
                    ("catalog", None, None) => studio_service::commands::list(),
                    ("call", Some(name), None) => {
                        studio_service::commands::call(&data_dir, &name, std::io::stdin().lock())
                    }
                    _ => {
                        eprintln!(
                            "Usage: studio-service [--data-dir DIR] catalog | call NAME < arguments.json"
                        );
                        std::process::exit(2);
                    }
                };
                println!("{result}");
                if result["ok"] != true {
                    std::process::exit(1);
                }
                return;
            }
            "--socket" => socket = args.next().map(std::path::PathBuf::from).unwrap_or(socket),
            _ => {
                // A retired subcommand must not start a daemon.
                eprintln!("Unknown studio-service argument: {arg}");
                std::process::exit(2);
            }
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
