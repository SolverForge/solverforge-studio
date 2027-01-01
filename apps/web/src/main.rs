//! Studio browser host. The instrument build needs no workspace.
mod workspace;
use axum::{Router, response::Redirect, routing::get};
use std::{io, path::PathBuf};

mod bundle;
mod pi;

#[tokio::main(worker_threads = 2)]
async fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: studio-web SITE [--container [--workspace]] | studio-web --check-pi | studio-web --export-sample DIR",
        )
    };
    let root = PathBuf::from(args.next().ok_or_else(usage)?);
    if root == std::path::Path::new("--export-sample") {
        let destination = args.next().ok_or_else(usage)?;
        if args.next().is_some() {
            return Err(usage());
        }
        return studio_service::optimizer::export_dispatch(
            destination.to_str().ok_or_else(usage)?,
            None,
        )
        .map(|_| ())
        .map_err(|e| io::Error::other(e.message));
    }
    if root == std::path::Path::new("--check-pi") {
        if args.next().is_some() {
            return Err(usage());
        }
        return pi::check();
    }
    let address = match args.next() {
        None => "127.0.0.1:8087",
        Some(flag) if flag == "--container" => "0.0.0.0:8080",
        _ => return Err(usage()),
    };
    let workspace = match args.next() {
        None => false,
        Some(flag) if flag == "--workspace" && args.next().is_none() => true,
        _ => return Err(usage()),
    };
    let (mut entry, assets) = bundle::routes(&root)?;
    if workspace {
        entry.push_str("?workspace");
    }
    // A bookmarked entry from an older image can reload. Missing scripts or
    // WASM must still return 404 rather than silently mixing two builds.
    let latest = get(move || async move { Redirect::temporary(&entry) });
    let app = Router::new()
        .route("/", latest.clone())
        .route("/ui/{build}/", latest)
        .merge(assets);
    let app = if workspace {
        workspace::attach(app)?
    } else {
        app
    };
    let listener = tokio::net::TcpListener::bind(address).await?;
    eprintln!("studio-web: serving UI on {}", listener.local_addr()?);
    #[cfg(unix)]
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            #[cfg(unix)]
            tokio::select! {
                _ = term.recv() => (),
                _ = tokio::signal::ctrl_c() => (),
            }
            #[cfg(not(unix))]
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
