use crate::{TileLayer, make_progress_bar};
use anyhow::{Ok, Result};
use indicatif::MultiProgress;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Zoom level at which the detail pass of `edits.pmtiles` takes over
/// from its coarse overview pass, for the edits (see `edits_tiles`) and
/// the `context` layer (see `edits_context`) alike. The overview pass
/// is built up to `DETAIL_MIN_ZOOM - 1`; the detail pass starts at
/// `DETAIL_MIN_ZOOM`. There must be neither a gap nor an overlap
/// between the two ranges, or `tile-join` either leaves a hole or
/// duplicates content at the boundary zoom.
pub(crate) const DETAIL_MIN_ZOOM: u8 = 13;

/// Highest zoom level the detail pass builds. Deliberately an explicit
/// ceiling, not tippecanoe's `-zg`/`--extend-zooms-if-still-dropping`:
/// that combination keeps adding zoom levels until every crowded
/// feature has separated into its own tile, which never happens for a
/// connector line whose two ends are nearly coincident (a *good*
/// match!) -- such a line never spatially separates from its own
/// endpoint no matter how far you zoom in. An early, unbounded
/// prototype reached z19 chasing that impossible separation before an
/// unrelated internal limit stopped it (see the investigation note
/// linked from #775). [`MIN_CONNECTOR_LENGTH_METERS`] heads off most
/// such cases at the source, but this ceiling is the hard backstop
/// regardless.
///
/// z14 rather than deeper because, with every point kept at every
/// detail zoom (`-r 1`, #916), deeper zooms would only repeat the same
/// features in smaller tiles: z15 and z16 took 2.4 GB of the 4.45 GB
/// 2026-11-09 planet archive of `conflated.pmtiles`, a file we no
/// longer publish. A z14 tile resolves positions to about 0.6 m at the
/// equator, well below [`MIN_CONNECTOR_LENGTH_METERS`], and map clients
/// overzoom it beyond z14. Measurements in
/// `docs/notes/2026-11-15-detail-max-zoom.md`.
pub(crate) const DETAIL_MAX_ZOOM: u8 = 14;

/// Below this length, a link line's endpoints are close enough that
/// drawing a line between them adds no visual information to a
/// reviewer -- and is exactly the degenerate geometry
/// [`DETAIL_MAX_ZOOM`]'s doc comment describes. Comfortably above
/// typical GPS/geocoding noise (a few meters) and well below "this
/// match looks meaningfully offset" (tens of meters); real offsets
/// measured against a full-planet run ranged from ~0.2m (a coincident
/// match) up to the matcher's own ~400m search-radius cap.
pub(crate) const MIN_CONNECTOR_LENGTH_METERS: f64 = 5.0;

/// The x and y of the Web Mercator tile at `zoom` that holds
/// `(lon, lat)`, clamped to the map at the poles and the antimeridian.
pub(super) fn tile_of(lon: f64, lat: f64, zoom: u8) -> (u32, u32) {
    let n = f64::from(1u32 << zoom);
    let lat = lat.clamp(-85.051_128_78, 85.051_128_78).to_radians();
    let x = (lon + 180.0) / 360.0 * n;
    let y = (1.0 - lat.tan().asinh() / std::f64::consts::PI) / 2.0 * n;
    let clamp = |v: f64| (v.floor().max(0.0) as u32).min((1u32 << zoom) - 1);
    (clamp(x), clamp(y))
}

/// A GeoJSON feature with `geometry` and `properties`, as one line of
/// the GeoJSON Lines that tippecanoe reads.
pub(crate) fn geometry_to_geojson_line(
    geometry: &geo::Geometry<f64>,
    properties: Map<String, Value>,
) -> anyhow::Result<String> {
    let feature = geojson::Feature {
        bbox: None,
        geometry: Some(geojson::Geometry::from(geometry)),
        id: None,
        properties: Some(properties),
        foreign_members: None,
    };
    let mut line = feature.to_string();
    line.push('\n');
    Ok(line)
}

/// Which zoom levels [`render_tiles`] builds: `-Z<min> -z<max>`, an
/// explicit, non-negotiable range. Never tippecanoe's automatic `-zg
/// --extend-zooms-if-still-dropping`, which doesn't terminate on the
/// kind of degenerate geometry that [`DETAIL_MAX_ZOOM`]'s doc comment
/// describes.
pub struct ZoomRange {
    pub min: u8,
    pub max: u8,
}

/// Whether [`render_tiles`] may drop features to keep tiles small.
pub enum Thinning<'a> {
    /// `--drop-densest-as-needed`: thin out any tile that would be too
    /// large. With an `importance_attr`, also show only the most
    /// important features at coarse zooms, and leave that property out
    /// of the tiles; see [`importance_filter`].
    DropDensest { importance_attr: Option<&'a str> },
    /// `--no-feature-limit --no-tile-size-limit`: keep every feature,
    /// however large a tile gets. Only for small inputs, such as
    /// `edits_tiles::EditsLayers::cells`, whose whole point is that
    /// nothing gets dropped. With a `zoom_attr`, show each feature only
    /// at the zoom level in that property; see [`zoom_filter`].
    Never {
        zoom_attr: Option<&'a str>,
        max_zoom: u8,
    },
}

/// A tippecanoe feature filter (`-j`) that shows each feature only at
/// the zoom level in its property `attr`, for zooms up to `max_zoom`.
fn zoom_filter(attr: &str, max_zoom: u8) -> String {
    let mut any = vec![serde_json::json!("any")];
    for zoom in 0..=max_zoom {
        any.push(serde_json::json!([
            "all",
            ["==", "$zoom", zoom],
            ["==", attr, zoom]
        ]));
    }
    serde_json::json!({ "*": any }).to_string()
}

/// Share of features, by `importance` (see `pipeline::importance`),
/// that tiles show at z0. Each zoom level above that shows four times
/// as many (a tile splits into four, so features per tile stay about
/// the same), until every feature is shown from [`ALL_FEATURES_ZOOM`]
/// on. On a planet of ~4M conflated rows, 1% is ~40k features, about
/// what fits into z0 today.
const TOP_SHARE_AT_Z0: f64 = 0.01;

/// From this zoom level on, tiles show features of any importance.
const ALL_FEATURES_ZOOM: u8 = 4;

/// Rounds `importance` to one decimal for writing it into tiles, so a
/// tile holds at most 11 distinct values of it. The map only sizes and
/// orders its dots by it, for which steps of 0.1 are enough; with two
/// decimals, a z14 tile of `edits.pmtiles` was 4% larger (see
/// `docs/notes/2026-12-23-feature-details.md`).
pub(crate) fn round_importance(importance: f32) -> f64 {
    (f64::from(importance) * 10.0).round() / 10.0
}

/// The property that [`importance_filter`] chooses features by, with
/// `importance` rounded by [`filter_importance`]. Only tippecanoe reads
/// it; the tiles leave it out.
pub(crate) const FILTER_IMPORTANCE_ATTR: &str = "filter_importance";

/// Rounds `importance` to two decimals for [`importance_filter`],
/// which needs finer steps than the tiles: at z0, it keeps the top 1%.
pub(crate) fn filter_importance(importance: f32) -> f64 {
    (f64::from(importance) * 100.0).round() / 100.0
}

/// The lowest (rounded) importance that tiles show at `zoom`: 0.99 at
/// z0, 0.96 at z1, 0.84 at z2, 0.36 at z3.
fn min_importance_at_zoom(zoom: u8) -> f64 {
    let share = TOP_SHARE_AT_Z0 * 4f64.powi(i32::from(zoom));
    ((1.0 - share) * 100.0).round() / 100.0
}

/// A tippecanoe feature filter (`-j`) so that coarse zooms show the
/// most important places, rather than whatever survives density-based
/// dropping ([#713](https://github.com/brawer/osmdiffs/issues/713)).
/// `attr` names the feature property holding the rounded importance.
///
/// A filter rather than a per-feature `"tippecanoe": {"minzoom": N}`,
/// because with tippecanoe v2.49 the latter made it drop nearly all
/// features at every zoom (2 of 1,436 at z0 in a Swiss test run).
///
/// The filter also leaves `attr` out of the tiles, with an
/// `attribute-filter` that is never true: it is needed to choose the
/// features, but every byte in a tile is paid for by every pan of the
/// map. Tippecanoe's `-x` wouldn't do, since it drops the property
/// before the filter sees it.
fn importance_filter(attr: &str) -> String {
    let mut any = vec![
        serde_json::json!("any"),
        serde_json::json!([">=", "$zoom", ALL_FEATURES_ZOOM]),
    ];
    for zoom in 0..ALL_FEATURES_ZOOM {
        any.push(serde_json::json!([
            "all",
            [">=", "$zoom", zoom],
            [">=", attr, min_importance_at_zoom(zoom)]
        ]));
    }
    serde_json::json!({ "*": ["all", any, ["attribute-filter", attr, false]] }).to_string()
}

pub fn render_tiles(
    layers: &[TileLayer],
    progress: &MultiProgress,
    workdir: &Path,
    out_filename: &str,
    zoom_range: ZoomRange,
    thinning: Thinning,
) -> Result<PathBuf> {
    let out_path = workdir.join(out_filename);
    let inputs: Vec<&Path> = layers.iter().map(|layer| layer.path.as_path()).collect();
    if super::is_current(&[&out_path], &inputs)? {
        return Ok(out_path);
    }

    // Write tiles to a temporary file, which we’ll rename to the
    // final filename in an atomic operation.  However, the temporary
    // file needs to have a suffix of `.pmtiles`; otherwise, tippecanoe
    // will produce an SQLite database with MapBox Vector Tiles.
    let mut tmp_path = PathBuf::from(&out_path);
    tmp_path.add_extension("tmp.pmtiles");

    let progress_bar = make_progress_bar(progress, "tiles.render", 100, "percent");

    let mut cmd = make_tippecanoe_command(layers, workdir, &tmp_path, zoom_range, thinning)?;
    let mut child = cmd.stderr(Stdio::piped()).spawn()?;
    let stderr = child.stderr.take().expect("Failed to capture stderr");
    let stderr_reader = BufReader::new(stderr);
    for line in stderr_reader.lines() {
        let line = line?;
        if let Some(progress) = parse_progress(&line) {
            progress_bar.set_position((progress + 0.5) as u64);
        } else {
            log::info!("tippecanoe: {}", line);
        }
    }

    if !child.wait()?.success() {
        anyhow::bail!("tippecanoe failed");
    }

    std::fs::rename(&tmp_path, &out_path)?;
    progress_bar.finish();
    Ok(out_path)
}

fn make_tippecanoe_command(
    layers: &[TileLayer],
    workdir: &Path,
    out_path: &Path,
    zoom_range: ZoomRange,
    thinning: Thinning,
) -> Result<Command> {
    let mut cmd = Command::new("tippecanoe");
    // Clear all environment variables, so we don't leak secrets to an untrusted subprocess.
    cmd.env_clear()
        .env("PATH", env!("PATH"))
        .arg("--json-progress")
        .arg("--read-parallel")
        .arg("--force")
        .arg("--temporary-directory")
        .arg(std::path::absolute(workdir)?);
    let ZoomRange { min, max } = zoom_range;
    cmd.arg(format!("-Z{min}")).arg(format!("-z{max}"));
    // No random dot-dropping (`-r 1`): with an importance filter, that
    // filter decides what coarse zooms show; without one, every zoom
    // shows every point. Tippecanoe's default rate of 2.5 (or any rate
    // above 1) drops a share of points at each zoom below the base
    // zoom. In the detail pass of `conflated.pmtiles`, a file we no
    // longer publish, which then ran from z13 to z16, that hid a third of the points at z14, leaving
    // `link` lines without their host or ATP point
    // ([#916](https://github.com/brawer/osmdiffs/issues/916)).
    // `--drop-densest-as-needed` still thins out any tile that would
    // otherwise be too large.
    cmd.arg("-r").arg("1");
    match thinning {
        Thinning::DropDensest { importance_attr } => {
            if let Some(attr) = importance_attr {
                cmd.arg("-j").arg(importance_filter(attr));
            }
            cmd.arg("--drop-densest-as-needed");
        }
        Thinning::Never {
            zoom_attr,
            max_zoom,
        } => {
            if let Some(attr) = zoom_attr {
                cmd.arg("-j").arg(zoom_filter(attr, max_zoom));
            }
            cmd.arg("--no-feature-limit").arg("--no-tile-size-limit");
        }
    }
    for layer in layers.iter() {
        // Suppress empty layers; Tippecanoe fails if any input file is empty.
        let metadata = std::fs::metadata(&layer.path)?;
        if metadata.len() > 0 {
            cmd.arg(format!(
                "--named-layer={}:{}",
                layer.name,
                layer.path.display()
            ));
        } else {
            log::info!("dropping empty layer {:?}", layer);
        }
    }
    cmd.arg("--output").arg(out_path);
    Ok(cmd)
}

/// Merges PMTiles archives built at disjoint zoom ranges into one,
/// via `tile-join` (a sibling binary tippecanoe's own build already
/// produces -- see `Containerfile`). Used to combine the coarse
/// overview pass of `edits.pmtiles` (built with `ZoomRange { min: 0,
/// max: DETAIL_MIN_ZOOM - 1 }`) and its high-zoom detail pass
/// (`ZoomRange { min: DETAIL_MIN_ZOOM, max: DETAIL_MAX_ZOOM }`) into one
/// file spanning the whole range -- see `pipeline::edits_tiles`' module
/// doc comment for why that split exists. `tile-join` itself warns (not an error) about the two
/// inputs' differing max zoom; that's expected here, not a sign
/// something went wrong.
pub fn join_tiles(inputs: &[PathBuf], workdir: &Path, out_filename: &str) -> Result<PathBuf> {
    let out_path = workdir.join(out_filename);
    let input_paths: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    if super::is_current(&[&out_path], &input_paths)? {
        return Ok(out_path);
    }

    let mut tmp_path = PathBuf::from(&out_path);
    tmp_path.add_extension("tmp.pmtiles");

    let mut cmd = make_tile_join_command(inputs, &tmp_path);
    let mut child = cmd.stderr(Stdio::piped()).spawn()?;
    let stderr = child.stderr.take().expect("Failed to capture stderr");
    for line in BufReader::new(stderr).lines() {
        log::info!("tile-join: {}", line?);
    }

    if !child.wait()?.success() {
        anyhow::bail!("tile-join failed");
    }

    std::fs::rename(&tmp_path, &out_path)?;
    Ok(out_path)
}

fn make_tile_join_command(inputs: &[PathBuf], out_path: &Path) -> Command {
    let mut cmd = Command::new("tile-join");
    // Clear all environment variables, so we don't leak secrets to an untrusted subprocess.
    // `--no-tile-size-limit`: tile-join would otherwise skip any
    // joined tile over 500 KB. Each input keeps its own tiles small
    // enough, but the `edit_count_cells` layer of `edits_tiles` comes on
    // top of the overview, which already fills a tile at coarse zooms.
    cmd.env_clear()
        .env("PATH", env!("PATH"))
        .arg("--force")
        .arg("--no-tile-size-limit");
    for input in inputs {
        cmd.arg(input);
    }
    cmd.arg("--output").arg(out_path);
    cmd
}

/// Structure of the JSON record that tippecanoe writes to stderr
/// when it gets invoked with --json-progress.
#[derive(Deserialize)]
struct Progress {
    progress: f64,
}

fn parse_progress(line: &str) -> Option<f64> {
    let p: Progress = serde_json::from_str(line).ok()?;
    if p.progress >= 0.0 && p.progress <= 100.0 {
        Some(p.progress)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_of_web_mercator() {
        assert_eq!(tile_of(0.0, 0.0, 0), (0, 0));
        assert_eq!(tile_of(8.5, 47.4, 1), (1, 0));
        // Zürich, as on openstreetmap.org.
        assert_eq!(tile_of(8.5417, 47.3769, 13), (4290, 2868));
        // Clamped at the poles and the antimeridian.
        assert_eq!(tile_of(180.0, -90.0, 3), (7, 7));
        assert_eq!(tile_of(-180.0, 90.0, 3), (0, 0));
    }

    #[test]
    fn test_round_importance() {
        assert_eq!(round_importance(0.98765), 1.0);
        assert_eq!(round_importance(0.4567), 0.5);
        assert_eq!(round_importance(0.0), 0.0);
        assert_eq!(round_importance(1.0), 1.0);
        assert_eq!(filter_importance(0.98765), 0.99);
        assert_eq!(filter_importance(0.4567), 0.46);
    }

    #[test]
    fn test_min_importance_at_zoom() {
        let got: Vec<f64> = (0..ALL_FEATURES_ZOOM).map(min_importance_at_zoom).collect();
        assert_eq!(got, [0.99, 0.96, 0.84, 0.36]);
    }

    #[test]
    fn test_importance_filter() {
        let filter: serde_json::Value =
            serde_json::from_str(&importance_filter("imp")).expect("valid JSON");
        assert_eq!(
            filter,
            serde_json::json!({"*": [
                "all",
                [
                    "any",
                    [">=", "$zoom", 4],
                    ["all", [">=", "$zoom", 0], [">=", "imp", 0.99]],
                    ["all", [">=", "$zoom", 1], [">=", "imp", 0.96]],
                    ["all", [">=", "$zoom", 2], [">=", "imp", 0.84]],
                    ["all", [">=", "$zoom", 3], [">=", "imp", 0.36]],
                ],
                // Chooses by `imp`, but leaves it out of the tiles.
                ["attribute-filter", "imp", false],
            ]})
        );
    }

    #[test]
    fn test_make_tippecanoe_command_importance_filter() {
        let layers = [make_test_tile_layer("Shops", "shops.jsonl")];
        let cmd = make_tippecanoe_command(
            &layers,
            &PathBuf::from("test-workdir"),
            &PathBuf::from("test-output.pmtiles"),
            ZoomRange { min: 0, max: 12 },
            Thinning::DropDensest {
                importance_attr: Some("importance"),
            },
        )
        .expect("should not fail");
        let args: Vec<String> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let r = args.iter().position(|a| a == "-r").expect("-r");
        assert_eq!(args[r + 1], "1");
        let j = args.iter().position(|a| a == "-j").expect("-j");
        assert_eq!(args[j + 1], importance_filter("importance"));
        assert!(args.iter().any(|a| a == "--drop-densest-as-needed"));
    }

    #[test]
    fn test_make_tippecanoe_command_args() {
        let layers = [
            // Empty input file, expected to be suppressed from arguments.
            make_test_tile_layer("Empty", "empty.jsonl"),
            make_test_tile_layer("Shops", "shops.jsonl"),
        ];
        let workdir = PathBuf::from("test-workdir");
        let out = PathBuf::from("test-output.pmtiles");
        let cmd = make_tippecanoe_command(
            &layers,
            &workdir,
            &out,
            ZoomRange { min: 0, max: 12 },
            Thinning::DropDensest {
                importance_attr: None,
            },
        )
        .expect("should not fail");
        assert_eq!(cmd.get_program(), "tippecanoe");
        let args: Vec<String> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let shop_layer_arg = format!("--named-layer=Shops:{}", layers[1].path.display());
        let workdir_abs = std::path::absolute(&workdir).expect("absolute path of workdir");
        assert_eq!(
            args,
            &[
                "--json-progress",
                "--read-parallel",
                "--force",
                "--temporary-directory",
                workdir_abs.to_str().expect("workdir.to_str"),
                "-Z0",
                "-z12",
                "-r",
                "1",
                "--drop-densest-as-needed",
                &shop_layer_arg,
                "--output",
                "test-output.pmtiles"
            ]
        );
    }

    #[test]
    fn test_make_tippecanoe_command_detail_pass() {
        let layers = [make_test_tile_layer("Shops", "shops.jsonl")];
        let workdir = PathBuf::from("test-workdir");
        let out = PathBuf::from("test-output.pmtiles");
        let cmd = make_tippecanoe_command(
            &layers,
            &workdir,
            &out,
            ZoomRange { min: 13, max: 14 },
            Thinning::DropDensest {
                importance_attr: None,
            },
        )
        .expect("should not fail");
        let args: Vec<String> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(
            args.iter().any(|a| a == "-Z13"),
            "expected -Z13 in {args:?}"
        );
        assert!(
            args.iter().any(|a| a == "-z14"),
            "expected -z14 in {args:?}"
        );
        // The detail pass must keep every point at every zoom (#916).
        let r = args.iter().position(|a| a == "-r").expect("-r");
        assert_eq!(args[r + 1], "1");
        assert!(!args.iter().any(|a| a == "-j"), "no filter: {args:?}");
        assert!(!args.iter().any(|a| a == "-x"), "{args:?}");
    }

    #[test]
    fn test_make_tippecanoe_command_never_thin() {
        let layers = [make_test_tile_layer("Shops", "shops.jsonl")];
        let cmd = make_tippecanoe_command(
            &layers,
            &PathBuf::from("test-workdir"),
            &PathBuf::from("test-output.pmtiles"),
            ZoomRange { min: 0, max: 8 },
            Thinning::Never {
                zoom_attr: Some("z"),
                max_zoom: 8,
            },
        )
        .expect("should not fail");
        let args: Vec<String> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(args.iter().any(|a| a == "--no-feature-limit"));
        assert!(args.iter().any(|a| a == "--no-tile-size-limit"));
        assert!(!args.iter().any(|a| a == "--drop-densest-as-needed"));
        let j = args.iter().position(|a| a == "-j").expect("-j");
        assert_eq!(args[j + 1], zoom_filter("z", 8));
    }

    #[test]
    fn test_zoom_filter() {
        let filter: serde_json::Value =
            serde_json::from_str(&zoom_filter("z", 1)).expect("valid JSON");
        assert_eq!(
            filter,
            serde_json::json!({"*": [
                "any",
                ["all", ["==", "$zoom", 0], ["==", "z", 0]],
                ["all", ["==", "$zoom", 1], ["==", "z", 1]],
            ]})
        );
    }

    #[test]
    fn test_make_tile_join_command() {
        let inputs = [
            PathBuf::from("overview.pmtiles"),
            PathBuf::from("detail.pmtiles"),
        ];
        let out = PathBuf::from("out.tmp.pmtiles");
        let cmd = make_tile_join_command(&inputs, &out);
        assert_eq!(cmd.get_program(), "tile-join");
        let args: Vec<String> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            &[
                "--force",
                "--no-tile-size-limit",
                "overview.pmtiles",
                "detail.pmtiles",
                "--output",
                "out.tmp.pmtiles"
            ]
        );
    }

    fn make_test_tile_layer(name: &str, filename: &str) -> TileLayer {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("tests");
        path.push("test_data");
        path.push(filename);
        TileLayer {
            name: String::from(name),
            path,
        }
    }

    #[test]
    fn test_parse_progress() {
        assert_eq!(parse_progress("{\"progress\":23.5}"), Some(23.5));
        assert_eq!(parse_progress("{\"progress\":-23.5}"), None);
        assert_eq!(parse_progress("{\"progress\":123.4}"), None);
        assert_eq!(parse_progress("warning: test message"), None);
    }
}
