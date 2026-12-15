//! The pinned host flattens failed legs into endpoint pairs. Recover the actual
//! leg results from the same cached network before exposing a route to clients.
use serde_json::{Value, json};
use solverforge_maps::{
    BoundingBox, ConnectivityPolicy, Coord, NetworkConfig, RoadNetwork, RoutingError, SnapAccess,
    TravelMode, encode_polyline,
};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

#[derive(PartialEq)]
struct Source {
    request: String,
    files: Vec<(PathBuf, SystemTime, u64)>,
}

fn source(cache: &Path, routes: &[Value], places: &[[f64; 2]]) -> Option<Source> {
    let mut files = Vec::new();
    for entry in cache.read_dir().ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let meta = entry.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        files.push((path, meta.modified().ok()?, meta.len()));
    }
    files.sort_unstable();
    let request = super::hex_digest(&serde_json::to_vec(&(routes, places)).ok()?);
    Some(Source { request, files })
}

// Serialize access to the process-wide maps cache. Retain only the last
// checked drawing, never the entire graph, between inspections.
static LAST: Mutex<Option<(Source, Vec<Value>)>> = Mutex::new(None);

pub(super) fn check(view: &mut Value, cache: Option<&Path>, places: &[[f64; 2]]) {
    let Some(routes) = view["vehicles"].as_array_mut() else {
        return;
    };
    if routes.is_empty() {
        return;
    }
    let coords: Vec<_> = places
        .iter()
        .filter_map(|p| Coord::try_new(p[0], p[1]).ok())
        .collect();
    if !coords.is_empty()
        && coords.len() == places.len()
        && let Some(cache) = cache
        && let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
    {
        let bbox = BoundingBox::from_coords(&coords).expand_for_routing(&coords);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let key = source(cache, routes, places);
        if let Some((previous, checked)) = last.as_ref()
            && key.as_ref() == Some(previous)
        {
            routes.clone_from(checked);
            return;
        }
        // A missing or corrupt cache must not trigger a second network request.
        let config = NetworkConfig::default()
            .cache_dir(cache)
            .connectivity_policy(ConnectivityPolicy::LargestStronglyConnectedComponent)
            .overpass_url("")
            .overpass_max_retries(0);
        // The library keys its process cache by bounds, not by project directory.
        rt.block_on(RoadNetwork::clear_cache());
        if let Ok(network) = rt.block_on(RoadNetwork::load_or_fetch_for(
            &bbox,
            &config,
            TravelMode::Car,
            None,
        )) {
            for route in routes.iter_mut() {
                verify(route, Some(&network));
            }
            drop(network);
            rt.block_on(RoadNetwork::clear_cache());
            *last = key.map(|key| (key, routes.to_owned()));
            return;
        }
    }
    for route in routes {
        verify(route, None);
    }
}

fn verify(route: &mut Value, network: Option<&RoadNetwork>) {
    let mut spans = Vec::new();
    let mut gaps = Vec::new();
    let mut line = Vec::new();
    let points: Vec<_> = std::iter::once(&route["start"])
        .chain(route["stops"].as_array().into_iter().flatten())
        .chain(std::iter::once(&route["end"]))
        .collect();
    let snaps: Vec<_> = points
        .iter()
        .map(|p| {
            let coord = Coord::try_new(p["lat"].as_f64()?, p["lon"].as_f64()?).ok()?;
            network?
                .snap_road_index_with_access(coord, SnapAccess::Both)
                .ok()
        })
        .collect();
    let flush = |line: &mut Vec<Coord>, spans: &mut Vec<String>| {
        if !line.is_empty() {
            spans.push(encode_polyline(line));
            line.clear();
        }
    };
    for (i, pair) in snaps.windows(2).enumerate() {
        let reason = match (network, &pair[0], &pair[1]) {
            (Some(net), Some(from), Some(to)) => match net.route_snapped(from, to) {
                Ok(leg) => {
                    for p in leg.geometry {
                        if line.last() != Some(&p) {
                            line.push(p);
                        }
                    }
                    continue;
                }
                Err(RoutingError::NoPath { .. }) => "unreachable",
                Err(_) => "geometry_unavailable",
            },
            _ => "geometry_unavailable",
        };
        flush(&mut line, &mut spans);
        let endpoint = |j: usize| {
            let p = points[j];
            let kind = if j == 0 {
                "start"
            } else if j + 1 == points.len() {
                "end"
            } else {
                "stop"
            };
            json!({"kind":kind,"id":p["id"],"label":p["label"],"lat":p["lat"],"lon":p["lon"]})
        };
        gaps.push(json!({"leg":i,"reason":reason,"from":endpoint(i),"to":endpoint(i+1)}));
    }
    flush(&mut line, &mut spans);
    if gaps.is_empty() {
        route["path"] = json!(spans.first());
    } else if let Some(fields) = route.as_object_mut() {
        fields.remove("path");
    }
    route["access"] = Value::Array(
        snaps
            .iter()
            .map(|snap| match snap {
                Some(s) => {
                    json!({"lat":s.snapped.lat,"lon":s.snapped.lng,"meters":s.snap_distance_m})
                }
                None => Value::Null,
            })
            .collect(),
    );
    route["spans"] = json!(spans);
    route["gaps"] = json!(gaps);
}

#[cfg(test)]
mod tests {
    use super::*;
    use solverforge_maps::decode_polyline;

    #[test]
    fn disconnected_legs_never_join_their_neighbors() {
        let nodes = [
            (45., 7.6),
            (45.01, 7.61),
            (45.02, 7.6),
            (45.2, 7.9),
            (45.21, 7.9),
            (45.21, 7.91),
        ];
        let edges = [
            (0, 1),
            (1, 2),
            (2, 0),
            (3, 4),
            (4, 5),
            (5, 3),
            (4, 3),
            (5, 4),
            (3, 5),
        ]
        .map(|(i, j)| (i, j, 100., 1000.));
        let net = RoadNetwork::from_test_data(&nodes, &edges);
        let mut offset = json!({
            "start":{"lat":45.,"lon":7.6},
            "stops":[{"lat":45.011,"lon":7.61}],
            "end":{"lat":45.02,"lon":7.6}
        });
        verify(&mut offset, Some(&net));
        assert_eq!(
            decode_polyline(offset["path"].as_str().unwrap()),
            [
                Coord::new(45., 7.6),
                Coord::new(45.01, 7.61),
                Coord::new(45.02, 7.6)
            ]
        );
        assert_eq!(offset["stops"][0]["lat"], 45.011);
        assert!(offset["access"][1]["meters"].as_f64().unwrap() > 100.);
        let point =
            |i: usize| json!({"id":i,"lat":nodes[i].0,"lon":nodes[i].1,"label":format!("P{i}")});
        let inspect = |ids: &[usize], network: Option<&RoadNetwork>| {
            let mut v = json!({"start":point(ids[0]),"stops":ids[1..ids.len()-1].iter().map(|i|point(*i)).collect::<Vec<_>>(),"end":point(*ids.last().unwrap()),"path":"unsafe"});
            verify(&mut v, network);
            v
        };
        let mixed = inspect(&[1, 0, 3, 4], Some(&net));
        assert!(mixed.get("path").is_none());
        assert_eq!(mixed["gaps"][0]["reason"], "unreachable");
        assert_eq!(mixed["gaps"][0]["from"]["id"], 0);
        assert_eq!(mixed["gaps"][0]["to"]["id"], 3);
        let spans = mixed["spans"].as_array().unwrap();
        assert_eq!(spans.len(), 2);
        let first = decode_polyline(spans[0].as_str().unwrap());
        assert!(first.contains(&Coord::new(45.02, 7.6)));
        assert_eq!(first.last(), Some(&Coord::new(45., 7.6)));
        assert_eq!(
            decode_polyline(spans[1].as_str().unwrap()).first(),
            Some(&Coord::new(45.2, 7.9))
        );
        let all = inspect(&[0, 3, 0], Some(&net));
        assert_eq!(all["spans"], json!([]));
        assert_eq!(all["gaps"][0]["from"]["kind"], "start");
        assert_eq!(all["gaps"][1]["to"]["kind"], "end");
        assert_eq!(
            inspect(&[0, 1], None)["gaps"][0]["reason"],
            "geometry_unavailable"
        );
        for ids in [[0, 3, 4], [3, 4, 0]] {
            let partial = inspect(&ids, Some(&net));
            assert_eq!(partial["spans"].as_array().unwrap().len(), 1);
            assert!(partial.get("path").is_none());
            assert_eq!(partial["gaps"].as_array().unwrap().len(), 1);
        }
        let good = inspect(&[0, 0, 1], Some(&net));
        assert_eq!(good["gaps"], json!([]));
        assert_eq!(good["path"], good["spans"][0]);
        assert_eq!(
            good["path"],
            encode_polyline(&[Coord::new(45., 7.6), Coord::new(45.01, 7.61)])
        );
    }
}
