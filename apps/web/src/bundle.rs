use axum::{
    Router,
    http::{HeaderValue, header},
    middleware::map_response,
    response::Response,
};
use sha2::{Digest, Sha256};
use std::{fs::File, io, path::Path};
use tower_http::services::ServeFile;

// The runtime image mounts this bundle read-only. Never mount a build tree
// as a directory service: it also contains sources, caches and host tools.
const FILES: &[&str] = &[
    "index.html",
    "instruments.js",
    "instruments.wasm",
    "qtloader.js",
    "qtlogo.svg",
    "favicon.ico",
];

fn identity(root: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    for name in FILES {
        for suffix in ["", ".gz"] {
            let path = root.join(format!("{name}{suffix}"));
            let meta = match path.symlink_metadata() {
                Err(e) if suffix == ".gz" && e.kind() == io::ErrorKind::NotFound => continue,
                result => result?,
            };
            if !meta.is_file() || meta.len() == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid asset: {name}{suffix}"),
                ));
            }
            hash.update(name.as_bytes());
            hash.update(suffix.as_bytes());
            hash.update(meta.len().to_le_bytes());
            io::copy(&mut File::open(path)?, &mut hash)?;
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub fn routes(root: &Path) -> io::Result<(String, Router)> {
    let entry = format!("/ui/{}/", identity(root)?);
    let mut assets = Router::new();
    for name in FILES {
        let route = if *name == "index.html" {
            entry.clone()
        } else {
            format!("{entry}{name}")
        };
        assets = assets.route_service(&route, ServeFile::new(root.join(name)).precompressed_gzip());
    }
    let assets = assets.layer(map_response(headers));
    Ok((
        entry,
        assets.route_service("/favicon.ico", ServeFile::new(root.join("favicon.ico"))),
    ))
}

async fn headers(mut response: Response) -> Response {
    let html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"text/html"));
    let cache = if !html && response.status().is_success() {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}
