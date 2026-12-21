//! Cached cartography only. The engine supplies all travel and route geometry.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

#[derive(Deserialize)]
struct Network<'a> {
    version: u32,
    nodes: Vec<Node>,
    #[serde(borrow)]
    edges: Vec<Edge<'a>>,
}
#[derive(Deserialize)]
struct Node {
    lat: f64,
    lng: f64,
}
#[derive(Deserialize)]
struct Edge<'a> {
    from: usize,
    to: usize,
    road_class: Option<&'a str>,
}

const SIDE: usize = 4096;
struct Cached {
    file: PathBuf,
    modified: SystemTime,
    image: String,
}
static LAST: Mutex<Option<Cached>> = Mutex::new(None);

/// Locate the smallest local network for the requested travel mode. Maps
/// validates the graph and its routing margin before using it for travel.
pub(super) fn covering(
    cache: &Path,
    places: &[[f64; 2]],
    mode: &str,
) -> Option<(PathBuf, [f64; 4])> {
    if places.is_empty() {
        return None;
    }
    fs::read_dir(cache)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let key = name.strip_suffix(".json")?;
            let (area, saved_mode) = key.split_once('~').unwrap_or((key, "car"));
            if saved_mode != mode || !entry.file_type().ok()?.is_file() {
                return None;
            }
            let [s, w, n, e]: [f64; 4] = area
                .split('_')
                .map(str::parse)
                .collect::<Result<Vec<_>, _>>()
                .ok()?
                .try_into()
                .ok()?;
            (s < n
                && w < e
                && s >= -90.
                && n <= 90.
                && w >= -180.
                && e <= 180.
                && places
                    .iter()
                    .all(|[lat, lon]| (s..=n).contains(lat) && (w..=e).contains(lon)))
            .then(|| (entry.path(), [s, w, n, e]))
        })
        .min_by(|(_, a), (_, b)| {
            let area = |v: &[f64; 4]| (v[2] - v[0]) * (v[3] - v[1]);
            area(a).total_cmp(&area(b))
        })
}

pub(super) fn layer(cache: &Path, places: &[[f64; 2]]) -> Option<Value> {
    let (path, [s, w, n, e]) = covering(cache, places, "car")?;
    let meta = path.metadata().ok()?;
    let modified = meta.modified().ok()?;
    if meta.len() > super::MAX_ROADS_BYTES {
        return None;
    }
    let mut last = LAST.lock().ok()?;
    if !last
        .as_ref()
        .is_some_and(|c| c.file == path && c.modified == modified)
    {
        let image = render(&fs::read(&path).ok()?, [s, w, n, e])?;
        *last = Some(Cached {
            file: path,
            modified,
            image,
        });
    }
    Some(json!({"south":s,"west":w,"north":n,"east":e,"image":last.as_ref()?.image}))
}

fn render(bytes: &[u8], [s, w, n, e]: [f64; 4]) -> Option<String> {
    let network: Network = serde_json::from_slice(bytes).ok()?;
    if network.version != 8 {
        return None;
    }
    let extent = (SIDE - 1) as f64;
    let mercator = |lat: f64| lat.clamp(-85.051129, 85.051129).to_radians().tan().asinh();
    let top = mercator(n);
    let height = top - mercator(s);
    let nodes: Vec<_> = network
        .nodes
        .iter()
        .map(|p| {
            (
                ((p.lng - w) / (e - w) * extent).round() as i32,
                ((top - mercator(p.lat)) / height * extent).round() as i32,
            )
        })
        .collect();
    let mut pixels = vec![0u8; SIDE * SIDE];
    for edge in network.edges {
        let &(x, y) = nodes.get(edge.from)?;
        let &(u, v) = nodes.get(edge.to)?;
        let ink = match edge.road_class.unwrap_or("") {
            "motorway" | "trunk" | "primary" => 3,
            "secondary" | "tertiary" => 2,
            _ => 1,
        };
        let steps = x.abs_diff(u).max(y.abs_diff(v)).max(1);
        if steps > SIDE as u32 {
            continue;
        }
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps);
            let col = (x as f64 + (u - x) as f64 * t).round() as i32;
            let row = (y as f64 + (v - y) as f64 * t).round() as i32;
            if (0..SIDE as i32).contains(&col) && (0..SIDE as i32).contains(&row) {
                let p = &mut pixels[row as usize * SIDE + col as usize];
                *p = (*p).max(ink);
            }
        }
    }
    if !pixels.iter().any(|p| *p > 0) {
        return None;
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, SIDE as u32, SIDE as u32);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_palette(vec![0, 0, 0, 164, 180, 196, 198, 213, 225, 228, 236, 245]);
        encoder.set_trns(vec![0, 43, 78, 118]);
        encoder
            .write_header()
            .ok()?
            .write_image_data(&pixels)
            .ok()?;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}
