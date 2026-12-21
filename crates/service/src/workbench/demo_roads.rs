//! The stock routing demos' road networks, pinned and published by SolverForge.
//!
//! The public Overpass service refuses heavy automated queries, so the demos
//! never ask it for their roads: their networks come from this repository's
//! `demo-roads` release, checked against a SHA-256 pin, and land in the same
//! solverforge-maps cache any other area uses. A cached network that covers
//! the places always wins, and nothing else is contacted when the pinned
//! download fails.
use crate::dispatch::ServiceError;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

/// One pinned network. The file name is solverforge-maps' cache key, the
/// area's bounding box as south_west_north_east.
pub(super) struct Pinned {
    pub name: &'static str,
    /// SHA-256 of the gzip body.
    pub pin: &'static str,
    /// Size of the gzip body.
    pub bytes: u64,
}

const PINNED: [Pinned; 2] = [
    // Field service routing, "Turin, two days".
    Pinned {
        name: "44.8751_7.1076_45.8869_7.9297.json",
        pin: "b7e25dbbc7d31363db1b33074be8d6c7d37e4340aea6762119c6993e2673a7c3",
        bytes: 32_271_935,
    },
    // Pickup and delivery routing, "Milan, two days".
    Pinned {
        name: "45.3345_9.0268_45.6008_9.3499.json",
        pin: "3ba120152a38e85b9c803d028ff334e6b1be519fc942ae6cd76012a6b4b57d93",
        bytes: 16_127_518,
    },
];

const RELEASE_URL: &str =
    "https://github.com/SolverForge/solverforge-studio/releases/download/demo-roads";

impl Pinned {
    pub fn url(&self) -> String {
        format!("{RELEASE_URL}/roads-{}.gz", self.name)
    }

    fn area(&self) -> [f64; 4] {
        let mut corners = [0.0; 4];
        for (corner, value) in corners
            .iter_mut()
            .zip(self.name.trim_end_matches(".json").split('_'))
        {
            *corner = value.parse().unwrap_or(f64::NAN);
        }
        corners
    }

    /// What the road status discloses before the download.
    pub fn source(&self) -> Value {
        json!({
            "kind": "solverforge",
            "url": self.url(),
            "bytes": self.bytes,
            "sha256": self.pin,
            "bbox": self.area(),
        })
    }
}

/// The pinned network that covers every place, when one does.
pub(super) fn covering(places: &[[f64; 2]]) -> Option<&'static Pinned> {
    if places.is_empty() {
        return None;
    }
    PINNED.iter().find(|pinned| {
        let [s, w, n, e] = pinned.area();
        places
            .iter()
            .all(|[lat, lon]| (s..=n).contains(lat) && (w..=e).contains(lon))
    })
}

/// The pinned network by its file name, as a run's config records it.
pub(super) fn named(name: &str) -> Option<&'static Pinned> {
    PINNED.iter().find(|pinned| pinned.name == name)
}

/// Downloads, verifies and unpacks `pinned` into the road cache, unless it
/// is already there.
pub(super) fn install(cache_dir: &Path, pinned: &Pinned) -> Result<(), ServiceError> {
    cache(cache_dir, pinned, download)
}

fn cache(
    cache_dir: &Path,
    pinned: &Pinned,
    download: impl FnOnce(&str) -> Result<Vec<u8>, ServiceError>,
) -> Result<(), ServiceError> {
    let name = pinned.name;
    let target = cache_dir.join(name);
    if target.is_file() {
        return Ok(());
    }
    // Parallel runs may need the same network before any of them has it.
    let storage = |e: std::io::Error| ServiceError::new("storage", e.to_string());
    std::fs::create_dir_all(cache_dir).map_err(storage)?;
    let lock = std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache_dir.join(format!("{name}.lock")))
        .map_err(storage)?;
    lock.lock().map_err(storage)?;
    if target.is_file() {
        return Ok(());
    }
    let url = pinned.url();
    let body = download(&url)?;
    let actual = super::hex_digest(&body);
    if actual != pinned.pin {
        return Err(ServiceError::new(
            "checksum_mismatch",
            format!("expected sha256 {} for {name}, got {actual}", pinned.pin),
        ));
    }
    let partial = cache_dir.join(format!("{name}.part"));
    let unpack = || -> Result<(), ServiceError> {
        let mut file = std::io::BufWriter::new(std::fs::File::create(&partial).map_err(storage)?);
        let mut gzip = flate2::read::GzDecoder::new(&body[..]);
        std::io::copy(&mut gzip, &mut file)
            .map_err(|e| ServiceError::new("roads_unavailable", format!("{url}: {e}")))?;
        std::io::Write::flush(&mut file).map_err(storage)?;
        drop(file);
        std::fs::rename(&partial, &target).map_err(storage)
    };
    let result = unpack();
    if result.is_err() {
        let _ = std::fs::remove_file(partial);
    }
    result
}

fn download(url: &str) -> Result<Vec<u8>, ServiceError> {
    let unavailable = |e: &dyn std::fmt::Display| {
        ServiceError::new(
            "roads_unavailable",
            format!("Could not download {url}: {e}"),
        )
    };
    // A dropped connection or a flapping resolver is retried twice.
    let fetch = || -> Result<Vec<u8>, ureq::Error> {
        ureq::get(url)
            .header("User-Agent", "solverforge-studio")
            .call()?
            .body_mut()
            .with_config()
            .limit(super::MAX_ROADS_BYTES)
            .read_to_vec()
    };
    let mut attempt = 0;
    loop {
        match fetch() {
            Ok(body) => return Ok(body),
            Err(e) if attempt == 2 => return Err(unavailable(&e)),
            Err(_) => {
                attempt += 1;
                std::thread::sleep(Duration::from_secs(2 * attempt));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("demo-roads-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_demo_places_find_their_pinned_network() {
        let milan = covering(&[[45.4642, 9.19], [45.5, 9.2]]).unwrap();
        assert_eq!(milan.name, "45.3345_9.0268_45.6008_9.3499.json");
        assert_eq!(named(milan.name).unwrap().pin, milan.pin);
        assert!(covering(&[[45.4642, 9.19], [45.7, 9.67]]).is_none());
        assert!(covering(&[]).is_none());
        assert_eq!(
            milan.source()["bbox"],
            json!([45.3345, 9.0268, 45.6008, 9.3499])
        );
    }

    #[test]
    fn a_body_unpacks_only_when_it_matches_its_pin() {
        let dir = scratch("pin");
        let body = gzip(br#"{"version":8,"nodes":[],"edges":[]}"#);
        let pin: &'static str = Box::leak(crate::workbench::hex_digest(&body).into_boxed_str());
        let good = Pinned {
            name: "1_2_3_4.json",
            pin,
            bytes: body.len() as u64,
        };
        let bad = Pinned {
            name: "5_6_7_8.json",
            pin: "0000",
            bytes: 0,
        };
        let refused = cache(&dir, &bad, |_| Ok(body.clone())).unwrap_err();
        assert_eq!(refused.code, "checksum_mismatch");
        assert!(!dir.join(bad.name).exists());
        cache(&dir, &good, |url| {
            assert!(url.ends_with("/demo-roads/roads-1_2_3_4.json.gz"), "{url}");
            Ok(body.clone())
        })
        .unwrap();
        let unpacked = std::fs::read_to_string(dir.join(good.name)).unwrap();
        assert!(unpacked.starts_with(r#"{"version":8"#));
        // Present already: nothing is downloaded again.
        cache(&dir, &good, |_| panic!("downloaded a cached network")).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
