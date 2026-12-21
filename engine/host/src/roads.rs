//! Roads from solverforge-maps: the network, the travel between a plan's places
//! and the road geometry of its routes.
//!
//! A model that travels lists its places ([`crate::Model::places`]). The host
//! loads the road network around them (cached on disk in the request's
//! `roads.cache_dir`, fetched from OpenStreetMap the first time), snaps each place
//! to the road it can be driven to and from, and measures every pair along the
//! roads, at each road's own speed (its `maxspeed`, else its road class). Only
//! the area's largest strongly connected road network is kept, so every place
//! can be driven to and from every other; places far from it, and pairs no road
//! connects in a network a test provides, come back as issues so nothing is
//! dropped without a word. Views draw each route along the same roads.

use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
pub use solverforge_maps::TravelMode;
use solverforge_maps::{
    BoundingBox, ConnectivityPolicy, Coord, NetworkConfig, NetworkRef, RoadNetwork, RoutingError,
    SnapAccess, SnappedCoord, TravelTimeMatrix, UNREACHABLE, encode_polyline,
};

use crate::model::Issue;
use crate::protocol::EngineError;
use crate::traffic::{Traffic, TravelPeriod, map_slowdowns};

/// Where a request keeps road networks between calls.
#[derive(Debug, Clone, Deserialize)]
pub struct RoadsConfig {
    pub cache_dir: PathBuf,
    #[serde(default)]
    pub offline: bool,
}

/// A place a plan travels to or from: `[lat, lng]` and what to call it in an issue.
#[derive(Debug, Clone)]
pub struct Place {
    pub point: [f64; 2],
    pub label: String,
}

/// Travel between places measured along the roads; `None` where no road leads.
#[derive(Debug, Clone, PartialEq)]
pub struct RoadMatrix {
    pub locations: Vec<[f64; 2]>,
    pub seconds: Vec<Vec<Option<i64>>>,
    pub meters: Vec<Vec<Option<i64>>>,
    /// How far each place is from the road it was snapped to; `None` when no road is near.
    pub snapped: Vec<Option<f64>>,
    /// The travel of each busy period that slows roads, measured with its slowdowns.
    pub periods: Vec<TravelPeriod>,
    /// The travel of each other mode than the car's the plan's vehicles use.
    pub modes: Vec<ModeTravel>,
}

/// Travel by bicycle or on foot between a matrix's locations, on that mode's
/// own paths and at its own speed; `null` where no way leads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeTravel {
    pub mode: TravelMode,
    pub seconds: Grid,
    pub meters: Grid,
}

/// What a plan's travel stands on now.
pub enum Travel {
    /// A matrix the dataset brought itself: used as given, never replaced.
    Given,
    /// Road travel measured earlier.
    Roads(RoadMatrix),
    /// Nothing yet.
    Missing,
}

/// One value per ordered pair of places, `None` where no road leads.
type Grid = Vec<Vec<Option<i64>>>;

/// A place farther than this from the nearest road is reported.
pub const FAR_FROM_ROAD_M: f64 = 150.0;

fn unavailable() -> EngineError {
    EngineError::new(
        "roads_unavailable",
        "this model travels on roads and the request names no road network cache",
    )
}

fn coord(point: [f64; 2]) -> Result<Coord, EngineError> {
    Coord::try_new(point[0], point[1]).map_err(|error| {
        EngineError::new(
            "invalid_plan",
            format!("{point:?} is not a [latitude, longitude] place: {error}"),
        )
    })
}

enum Network {
    Loaded(NetworkRef),
    Provided(Arc<RoadNetwork>),
}

impl Deref for Network {
    type Target = RoadNetwork;

    fn deref(&self) -> &RoadNetwork {
        match self {
            Network::Loaded(network) => network,
            Network::Provided(network) => network,
        }
    }
}

/// The road network around `points`, loaded from the cache or fetched once.
pub struct Roads {
    runtime: tokio::runtime::Runtime,
    network: Network,
}

impl Roads {
    pub fn load(config: Option<&RoadsConfig>, points: &[[f64; 2]]) -> Result<Self, EngineError> {
        Self::load_for(config, points, TravelMode::Car)
    }

    /// The network around `points` travelled in `mode`: by car, bicycle or on foot.
    pub fn load_for(
        config: Option<&RoadsConfig>,
        points: &[[f64; 2]],
        mode: TravelMode,
    ) -> Result<Self, EngineError> {
        let bbox = area(points)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| EngineError::new("roads_failed", error.to_string()))?;
        if let Some(network) = provided(points) {
            return Ok(Self {
                runtime,
                network: Network::Provided(network),
            });
        }
        let config = config.ok_or_else(unavailable)?;
        std::fs::create_dir_all(&config.cache_dir).map_err(|error| {
            EngineError::new(
                "roads_failed",
                format!("cannot use {}: {error}", config.cache_dir.display()),
            )
        })?;
        // Only the roads every other road can be driven to and from: a place by a
        // private lane or a cut-off fragment snaps to the city's network instead,
        // and is reported by how far that is.
        // Maps coalesces loads within a process. Studio runs each cell in a
        // separate process; serialize disk loads per mode so a smaller area cannot
        // read a covering file while another worker is still writing it.
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(config.cache_dir.join(format!("roads-{mode:?}.lock")))
            .and_then(|file| {
                file.lock()?;
                Ok(file)
            })
            .map_err(|error| EngineError::new("roads_failed", error.to_string()))?;
        let mut settings = NetworkConfig::default()
            .cache_dir(&config.cache_dir)
            .connectivity_policy(ConnectivityPolicy::LargestStronglyConnectedComponent);
        if config.offline {
            // Maps falls back to overpass_url when the endpoint list is empty.
            // Remove both so a stale or corrupt cache cannot trigger a request.
            settings.overpass_endpoints.clear();
            settings.overpass_url.clear();
            settings.overpass_max_retries = 0;
        }
        let network = runtime
            .block_on(RoadNetwork::load_or_fetch_for(&bbox, &settings, mode, None))
            .map_err(|error| {
                if config.offline && matches!(error, RoutingError::Network(_)) {
                    return EngineError::new(
                        "roads_unavailable",
                        "No usable road network covers this area. Road downloads are off in Settings → Network.",
                    );
                }
                EngineError::new(
                    "roads_failed",
                    format!("the road network could not be loaded: {error}"),
                )
            })?;
        drop(lock);
        Ok(Self {
            runtime,
            network: Network::Loaded(network),
        })
    }

    /// Every place snapped to a road it can be driven to and from, and the
    /// travel between each pair, at usual speeds and during each busy period of
    /// `traffic` that slows roads; with an issue per place far from a road and
    /// per place no road reaches or leaves.
    pub fn matrix(
        &self,
        places: &[Place],
        traffic: &[Traffic],
    ) -> Result<(RoadMatrix, Vec<Issue>), EngineError> {
        let coords = places
            .iter()
            .map(|p| coord(p.point))
            .collect::<Result<Vec<_>, _>>()?;
        let (seconds, meters, table) = self.measure(&self.network, &coords);
        let mut periods = Vec::new();
        for period in traffic.iter().filter(|t| !t.slowdowns.is_empty()) {
            let slowdowns = map_slowdowns(period)
                .map_err(|message| EngineError::new("invalid_plan", message))?;
            let slowed = self.network.slowed(&slowdowns);
            let (seconds, meters, _) = self.measure(&slowed, &coords);
            periods.push(TravelPeriod {
                id: period.id.clone(),
                seconds,
                meters,
                slowdowns: period.slowdowns.clone(),
            });
        }
        let matrix = RoadMatrix {
            locations: places.iter().map(|p| p.point).collect(),
            seconds,
            meters,
            snapped: table
                .locations()
                .iter()
                .map(|snap| Some(snap.snap_distance_m).filter(|m| m.is_finite()))
                .collect(),
            periods,
            modes: Vec::new(),
        };
        let issues = issues(places, &matrix);
        Ok((matrix, issues))
    }

    /// Travel in this network's mode between every pair of `places`.
    pub fn mode_travel(
        &self,
        places: &[Place],
        mode: TravelMode,
    ) -> Result<ModeTravel, EngineError> {
        let coords = places
            .iter()
            .map(|p| coord(p.point))
            .collect::<Result<Vec<_>, _>>()?;
        let (seconds, meters, _) = self.measure(&self.network, &coords);
        Ok(ModeTravel {
            mode,
            seconds,
            meters,
        })
    }

    /// Seconds and meters between every pair of `coords` on `network`, and the
    /// table they come from.
    fn measure(&self, network: &RoadNetwork, coords: &[Coord]) -> (Grid, Grid, TravelTimeMatrix) {
        let access = vec![SnapAccess::Both; coords.len()];
        let table = self
            .runtime
            .block_on(network.compute_matrix_with_access(coords, &access, None));
        let n = coords.len();
        let cell = |value: Option<i64>| value.filter(|&v| v != UNREACHABLE && v >= 0);
        let seconds: Grid = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        if i == j {
                            Some(0)
                        } else {
                            cell(table.get(i, j))
                        }
                    })
                    .collect()
            })
            .collect();
        let meters: Grid = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        if i == j {
                            Some(0)
                        } else if seconds[i][j].is_some() {
                            cell(table.distance_meters(i, j))
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .collect();
        (seconds, meters, table)
    }

    /// The drawn shape of one route through `points` in order: the unbroken
    /// stretches of road, the legs no road connects, and where each point
    /// meets the road. A leg whose ends cannot snap, or whose routing fails
    /// for any other reason than having no path, is `geometry_unavailable`;
    /// a leg the roads answer with no path is `unreachable`. A failed leg is
    /// never drawn as a straight line between its ends.
    pub fn route_geometry(&self, points: &[[f64; 2]]) -> RouteGeometry {
        let snaps: Vec<Option<SnappedCoord>> = points
            .iter()
            .map(|&point| {
                coord(point).ok().and_then(|c| {
                    self.network
                        .snap_road_index_with_access(c, SnapAccess::Both)
                        .ok()
                })
            })
            .collect();
        let mut spans: Vec<String> = Vec::new();
        let mut gaps: Vec<LegGap> = Vec::new();
        let mut line: Vec<Coord> = Vec::new();
        let flush = |line: &mut Vec<Coord>, spans: &mut Vec<String>| {
            if !line.is_empty() {
                spans.push(encode_polyline(line));
                line.clear();
            }
        };
        for (leg, pair) in snaps.windows(2).enumerate() {
            let reason = match (pair[0], pair[1]) {
                (Some(from), Some(to)) => match self.network.route_snapped(&from, &to) {
                    Ok(route) => {
                        for point in route.geometry {
                            if line.last() != Some(&point) {
                                line.push(point);
                            }
                        }
                        continue;
                    }
                    Err(RoutingError::NoPath { .. }) => GapReason::Unreachable,
                    Err(_) => GapReason::GeometryUnavailable,
                },
                _ => GapReason::GeometryUnavailable,
            };
            flush(&mut line, &mut spans);
            gaps.push(LegGap { leg, reason });
        }
        flush(&mut line, &mut spans);
        let access = snaps
            .into_iter()
            .map(|snap| {
                snap.map(|s| SnapPoint {
                    lat: s.snapped.lat,
                    lon: s.snapped.lng,
                    meters: s.snap_distance_m,
                })
            })
            .collect();
        RouteGeometry {
            spans,
            gaps,
            access,
        }
    }
}

/// The drawn shape of one route along the roads.
#[derive(Debug, Clone, Serialize)]
pub struct RouteGeometry {
    /// Encoded polylines, one per unbroken stretch of road.
    pub spans: Vec<String>,
    /// Legs no road connects, in order.
    pub gaps: Vec<LegGap>,
    /// Per point, in the order given: where it meets the road and how far
    /// away that is, or `None` when it has no road at all.
    pub access: Vec<Option<SnapPoint>>,
}

/// A leg no road connects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegGap {
    /// Zero-based hop: the leg from this point to the next.
    pub leg: usize,
    pub reason: GapReason,
}

/// Why a leg has no road.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GapReason {
    /// The roads answer with no path between the snapped ends.
    Unreachable,
    /// The leg could not be measured at all: an end with no road to snap to,
    /// or a routing failure of any other kind.
    GeometryUnavailable,
}

/// Where a place meets the road.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SnapPoint {
    pub lat: f64,
    pub lon: f64,
    /// Straight-line distance from the place to the snapped point, in meters.
    pub meters: f64,
}

/// Whether two `[lat, lng]` places are the same, up to the last bits a JSON
/// round trip may change.
pub fn same(a: &[f64; 2], b: &[f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// Each point once, in first-seen order: the places a network is loaded for.
pub fn unique(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for &point in points {
        if !out.iter().any(|p| same(p, &point)) {
            out.push(point);
        }
    }
    out
}

/// The area [`Roads::load`] asks solverforge-maps for, given `points`.
fn area(points: &[[f64; 2]]) -> Result<BoundingBox, EngineError> {
    let coords = unique(points)
        .into_iter()
        .map(coord)
        .collect::<Result<Vec<_>, _>>()?;
    if coords.is_empty() {
        return Err(EngineError::new("invalid_plan", "the plan has no places"));
    }
    Ok(BoundingBox::from_coords(&coords).expand_for_routing(&coords))
}

type Provided = Vec<(Vec<[f64; 2]>, Arc<RoadNetwork>)>;

static PROVIDED: Mutex<Provided> = Mutex::new(Vec::new());

/// Makes [`Roads::load`] use `network`, for this process, whenever every place
/// it loads for is one of `points`, instead of the cache or OpenStreetMap; the
/// latest provided wins. Tests use it to choose a plan's roads; the product
/// never calls it.
pub fn provide(points: &[[f64; 2]], network: RoadNetwork) {
    PROVIDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push((unique(points), Arc::new(network)));
}

fn provided(points: &[[f64; 2]]) -> Option<Arc<RoadNetwork>> {
    let all = PROVIDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    all.iter()
        .rev()
        .find(|(covered, _)| points.iter().all(|p| covered.iter().any(|c| same(c, p))))
        .map(|(_, network)| network.clone())
}

/// A network with one node per distinct point and a road between every ordered
/// pair `leg` returns `(seconds, meters)` for, provided for that area.
pub fn provide_complete(
    points: &[[f64; 2]],
    leg: impl Fn([f64; 2], [f64; 2]) -> Option<(f64, f64)>,
) {
    let nodes = unique(points);
    let mut edges = Vec::new();
    for (i, &a) in nodes.iter().enumerate() {
        for (j, &b) in nodes.iter().enumerate() {
            if i != j {
                if let Some((seconds, meters)) = leg(a, b) {
                    edges.push((i, j, seconds, meters));
                }
            }
        }
    }
    let at: Vec<(f64, f64)> = nodes.iter().map(|p| (p[0], p[1])).collect();
    provide(&nodes, RoadNetwork::from_test_data(&at, &edges));
}

/// What the roads say about the places: each one far from any road, and each
/// one no road connects with most of the others, by the label `places` gives it.
pub fn issues(places: &[Place], matrix: &RoadMatrix) -> Vec<Issue> {
    let at = |point: &[f64; 2]| matrix.locations.iter().position(|l| same(l, point));
    let mut out = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for place in places {
        let Some(i) = at(&place.point) else { continue };
        if seen.contains(&i) {
            continue;
        }
        seen.push(i);
        match matrix.snapped.get(i).copied().flatten() {
            None => out.push(Issue::warning(
                "no_road",
                format!("{} has no road near it", place.label),
            )),
            Some(m) if m > FAR_FROM_ROAD_M => out.push(Issue::warning(
                "far_from_road",
                format!("{} is {} from the nearest road", place.label, distance(m)),
            )),
            Some(_) => {}
        }
        let n = matrix.locations.len();
        if n < 2 {
            continue;
        }
        let cut = (0..n)
            .filter(|&j| {
                j != i && (matrix.seconds[i][j].is_none() || matrix.seconds[j][i].is_none())
            })
            .count();
        if cut == n - 1 {
            out.push(Issue::warning(
                "unreachable",
                format!("No road connects {} with any other place", place.label),
            ));
        } else if cut * 2 > n - 1 {
            out.push(Issue::warning(
                "unreachable",
                format!(
                    "No road connects {} with {cut} of the other {} places",
                    place.label,
                    n - 1
                ),
            ));
        }
    }
    out
}

fn distance(meters: f64) -> String {
    if meters >= 1000.0 {
        format!("{:.1} km", meters / 1000.0)
    } else {
        format!("{} m", meters.round() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_read_in_meters_then_kilometers() {
        assert_eq!(distance(317.4), "317 m");
        assert_eq!(distance(1240.0), "1.2 km");
    }

    fn place(point: [f64; 2], label: &str) -> Place {
        Place {
            point,
            label: label.into(),
        }
    }

    #[test]
    fn travel_follows_the_roads_and_says_what_it_cannot_reach() {
        let (a, b, c) = ([45.0, 7.6], [45.01, 7.61], [45.02, 7.6]);
        let (d, e, g) = ([45.2, 7.9], [45.21, 7.9], [45.21, 7.91]);
        let points = [a, b, c, d, e, g];
        // A one-way loop a -> b -> c -> a, and apart from it, as large, d, e and g
        // joined both ways (snapping prefers a larger network, so equal sizes stay apart).
        provide_complete(&points, |x, y| {
            let loop_hop = (x == a && y == b) || (x == b && y == c) || (x == c && y == a);
            let apart = [d, e, g].contains(&x) && [d, e, g].contains(&y);
            (loop_hop || apart).then_some((100.0, 1000.0))
        });
        let roads = Roads::load(None, &points).unwrap();
        let far = [45.0, 7.64];
        let places = [
            place(a, "Depot"),
            place(b, "Visit B"),
            place(c, "Visit C"),
            place(d, "Visit D"),
            place(e, "Visit E"),
            place(g, "Visit G"),
            place(far, "Visit F"),
        ];
        let (matrix, issues) = roads.matrix(&places, &[]).unwrap();
        assert_eq!(matrix.seconds[0][..3], [Some(0), Some(100), Some(200)]);
        assert_eq!(
            matrix.seconds[1][0],
            Some(200),
            "b reaches a around the loop"
        );
        assert_eq!(matrix.meters[0][2], Some(2000));
        assert_eq!(matrix.seconds[0][3], None, "no road joins the loop and d");
        let messages: Vec<&str> = issues.iter().map(|i| i.message.as_str()).collect();
        assert!(
            messages.contains(&"No road connects Visit D with 4 of the other 6 places"),
            "{messages:?}"
        );
        assert!(
            messages
                .iter()
                .any(|m| m.starts_with("Visit F is ") && m.ends_with(" from the nearest road")),
            "{messages:?}"
        );
        let drawn = roads.route_geometry(&[b, a]);
        assert!(drawn.gaps.is_empty(), "{:?}", drawn.gaps);
        let path =
            solverforge_maps::decode_polyline(drawn.spans.first().map(String::as_str).unwrap());
        assert_eq!(
            (path.first(), path.last()),
            (Some(&Coord::new(b[0], b[1])), Some(&Coord::new(a[0], a[1])))
        );
        assert!(
            path.contains(&Coord::new(c[0], c[1])),
            "b to a drives through c: {path:?}"
        );
    }

    #[test]
    fn a_busy_period_measures_travel_on_its_slowed_roads() {
        use crate::traffic::Slowdown;
        use solverforge_maps::RoadClass;
        // a - b by a primary road (60 s), b - c residential (60 s), a - c a
        // motorway (150 s): city streets win until the rush slows them.
        let (a, b, c) = ([44.0, 8.0], [44.0, 8.01], [44.01, 8.01]);
        let roads = [
            (0, 1, 60.0, 800.0, RoadClass::Primary),
            (1, 2, 60.0, 1_100.0, RoadClass::Residential),
            (0, 2, 150.0, 3_000.0, RoadClass::Motorway),
        ];
        let edges: Vec<_> = roads
            .iter()
            .flat_map(|&(x, y, s, m, k)| [(x, y, s, m, k), (y, x, s, m, k)])
            .collect();
        let at = [(a[0], a[1]), (b[0], b[1]), (c[0], c[1])];
        provide(&[a, b, c], RoadNetwork::from_test_data_classed(&at, &edges));
        let rush = Traffic {
            id: "rush".into(),
            from: "07:30".into(),
            to: "09:00".into(),
            days: Vec::new(),
            slowdowns: vec![Slowdown {
                factor: 2.0,
                roads: vec!["primary".into(), "residential".into()],
                area: None,
            }],
        };
        let quiet = Traffic {
            id: "quiet".into(),
            slowdowns: Vec::new(),
            ..rush.clone()
        };
        let roads = Roads::load(None, &[a, b, c]).unwrap();
        let places = [place(a, "Depot"), place(c, "Visit C")];
        let (matrix, _) = roads.matrix(&places, &[rush, quiet]).unwrap();
        assert_eq!(
            (matrix.seconds[0][1], matrix.meters[0][1]),
            (Some(120), Some(1_900))
        );
        assert_eq!(
            matrix.periods.len(),
            1,
            "a period without slowdowns is not measured"
        );
        let period = &matrix.periods[0];
        assert_eq!(period.id, "rush");
        assert_eq!(
            (period.seconds[0][1], period.meters[0][1]),
            (Some(150), Some(3_000))
        );
    }

    #[test]
    fn a_request_without_a_cache_says_roads_are_unavailable() {
        let error = Roads::load(None, &[[12.5, 3.25]]).err().unwrap();
        assert_eq!(error.code, "roads_unavailable");
    }

    // Several cases share coordinates but have deliberately different connectivity.
    fn isolated_roads(network: RoadNetwork) -> Roads {
        Roads {
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
            network: Network::Provided(Arc::new(network)),
        }
    }

    #[test]
    fn disconnected_legs_never_join_their_neighbors() {
        let coords = [
            [45., 7.6],
            [45.01, 7.61],
            [45.02, 7.6],
            [45.2, 7.9],
            [45.21, 7.9],
            [45.21, 7.91],
        ];
        let nodes: Vec<(f64, f64)> = coords.iter().map(|p| (p[0], p[1])).collect();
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
        let roads = isolated_roads(RoadNetwork::from_test_data(&nodes, &edges));
        let at = |i: usize| coords[i];
        let offset = roads.route_geometry(&[at(0), [45.011, 7.61], at(2)]);
        assert!(offset.gaps.is_empty(), "{:?}", offset.gaps);
        assert_eq!(
            solverforge_maps::decode_polyline(offset.spans.first().map(String::as_str).unwrap()),
            vec![
                Coord::new(45., 7.6),
                Coord::new(45.01, 7.61),
                Coord::new(45.02, 7.6)
            ]
        );
        assert!(offset.access[1].as_ref().unwrap().meters > 100.);
        let mixed = roads.route_geometry(&[at(1), at(0), at(3), at(4)]);
        assert_eq!(mixed.spans.len(), 2, "{:?}", mixed);
        assert_eq!(
            mixed.gaps,
            vec![LegGap {
                leg: 1,
                reason: GapReason::Unreachable
            }]
        );
        let all = roads.route_geometry(&[at(0), at(3), at(0)]);
        assert_eq!(all.spans, Vec::<String>::new());
        assert_eq!(
            all.gaps,
            vec![
                LegGap {
                    leg: 0,
                    reason: GapReason::Unreachable
                },
                LegGap {
                    leg: 1,
                    reason: GapReason::Unreachable
                },
            ]
        );
        for ids in [[0usize, 3, 4], [3, 4, 0]] {
            let pairs: Vec<[f64; 2]> = ids.iter().map(|i| at(*i)).collect();
            let partial = roads.route_geometry(&pairs);
            assert_eq!(partial.spans.len(), 1, "{:?}", partial);
            assert_eq!(partial.gaps.len(), 1);
        }
        let good = roads.route_geometry(&[at(0), at(0), at(1)]);
        assert!(good.gaps.is_empty(), "{:?}", good.gaps);
        assert_eq!(good.spans.len(), 1);
        assert_eq!(
            solverforge_maps::decode_polyline(&good.spans[0]),
            vec![Coord::new(45., 7.6), Coord::new(45.01, 7.61)]
        );
    }

    /// A place that cannot snap at all must say so, not invent a straight
    /// line: a coordinate no map has joins both of its legs as unavailable.
    #[test]
    fn a_stop_that_cannot_snap_is_geometry_unavailable() {
        let coords = [[45.0, 7.6], [45.01, 7.61]];
        let nodes: Vec<(f64, f64)> = coords.iter().map(|p| (p[0], p[1])).collect();
        let edges = [(0usize, 1usize)].map(|(i, j)| (i, j, 100., 1000.));
        let roads = isolated_roads(RoadNetwork::from_test_data(&nodes, &edges));
        let drawn = roads.route_geometry(&[[45.0, 7.6], [95.0, 200.0], [45.01, 7.61]]);
        assert_eq!(drawn.spans, Vec::<String>::new());
        assert_eq!(drawn.gaps.len(), 2);
        assert!(
            drawn
                .gaps
                .iter()
                .all(|g| g.reason == GapReason::GeometryUnavailable),
            "{drawn:?}"
        );
        assert_eq!(drawn.access[1], None);
    }

    /// A leg whose ends snap but have no path is never drawn as a straight
    /// line between its ends.
    #[test]
    fn a_failed_leg_is_never_a_straight_line() {
        // A node with no incident road is not a snap target. Use two
        // disconnected roads with access in both directions at each end.
        let nodes = [(45., 7.6), (45.01, 7.61), (45.2, 7.9), (45.21, 7.91)];
        let edges = [(0, 1), (1, 0), (2, 3), (3, 2)].map(|(i, j)| (i, j, 100., 1000.));
        let roads = isolated_roads(RoadNetwork::from_test_data(&nodes, &edges));
        let drawn = roads.route_geometry(&[[45.0, 7.6], [45.2, 7.9]]);
        assert!(drawn.access.iter().all(|s| s.as_ref().unwrap().meters < 1.));
        assert_eq!(drawn.spans, Vec::<String>::new());
        assert_eq!(
            drawn.gaps,
            vec![LegGap {
                leg: 0,
                reason: GapReason::Unreachable
            }]
        );
    }
}
