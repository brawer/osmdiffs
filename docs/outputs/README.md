# Output files

This directory documents the files this project produces for public
consumption — what’s in them, and how to read them. (For how the
pipeline itself is built and tested, see the parent [`docs/`](../)
directory instead — those pages are for people working on the
pipeline’s code, not for people using its output.)

- [`CONFLATED_PARQUET.md`](CONFLATED_PARQUET.md) — `conflated.parquet`,
  pairing AllThePlaces features with their matching OpenStreetMap
  features.
- [`EDITS_PARQUET.md`](EDITS_PARQUET.md) — `edits.parquet`, tag
  changes to OpenStreetMap that AllThePlaces suggests, for people to
  review. Experimental: the format may change without notice.
- [`EDITS_TILES.md`](EDITS_TILES.md) — `edits.pmtiles`, a map of
  `edits.parquet`, for reviewing the suggested edits, and
  `edits-by-key.zip`, the same edits by spider and Wikidata ID, with
  each spider's features that led to no edit.
- [`DETAILS.md`](DETAILS.md) — `details.zip`, what the map of the
  edits shows after a click on a place, for every row of
  `conflated.parquet`, in blocks that a browser fetches with one range
  request.
- [`SPIDER_STATS.md`](SPIDER_STATS.md) — `spider-stats.parquet`, what
  became of each AllThePlaces spider's features, for a dashboard;
  useful for debugging.
- [`METRICS_CUBE.md`](METRICS_CUBE.md) — `metrics/cube-*.parquet`,
  the weekly record of the project metrics by country, class, spider
  and Wikidata ID. Internal: kept in the pipeline's own bucket, not
  published.
- [`METRICS_HISTORY.md`](METRICS_HISTORY.md) — `metrics-history.zip`,
  the project metrics of every release so far, rebuilt from the cubes,
  for the dashboard.

## Downloading the current output

The pipeline isn’t running in production yet (see
[`docs/TECHNICAL_DESIGN.md`](../TECHNICAL_DESIGN.md#status)), so nothing
is being published on a schedule yet. But this is only a matter of
scheduling; the update mechanism is already in place.

Discovery goes through one small file, a
[Frictionless Data Package](https://datapackage.org/) descriptor at
**`https://osmdiffs.brawer.ch/data/datapackage.json`**. Fetch it (~1 KB), read
`version` (the release date) to check for updates, and resolve each
`resources[].path` — a bare, dated filename — against the descriptor’s
own URL to get the actual download link. Every file except the
descriptor is immutable: its name carries a date and a content hash, and
`resources[].bytes` / `resources[].hash` (`sha256:…`) let you verify it.

The release date, in `version` and in every file name, is the later of
two dates: when the AllThePlaces run *finished*, and the OpenStreetMap
planet’s replication time. An AllThePlaces run is named after when it
started, but its spiders keep scraping until it finishes, often several
days later, so the finish date tells you how fresh the data really is.
`sources` names both: for example, “AllThePlaces run
2026-11-21T13:32:33Z, finished 2026-11-29T11:30:53Z”.

```sh
host=https://osmdiffs.brawer.ch
curl -s "$host/data/datapackage.json" \
  | jq -r --arg h "$host" '.resources[] | "\($h)/data/\(.path)  \(.name)"'
```

On Windows, PowerShell can do the same without `jq`, since
`Invoke-RestMethod` parses the JSON for you:

```powershell
$base = 'https://osmdiffs.brawer.ch/data'
$pkg = Invoke-RestMethod "$base/datapackage.json"
$pkg.resources | ForEach-Object { "$base/$($_.path)  $($_.name)" }
```

To download a resource and check its hash, use `curl.exe` (part of
Windows 10 and later; write `curl.exe`, not `curl`, because in Windows
PowerShell `curl` is an alias for `Invoke-WebRequest`, which is much
slower on large files):

```powershell
$r = $pkg.resources | Where-Object name -eq 'conflated'
curl.exe -fL -o $r.path "$base/$($r.path)"
$hash = (Get-FileHash $r.path -Algorithm SHA256).Hash.ToLower()
if ("sha256:$hash" -ne $r.hash) { Write-Error "hash mismatch: $($r.path)" }
```

The `sh` example above also works as is under
[WSL](https://learn.microsoft.com/windows/wsl/) or Git Bash, if you
have `jq` installed there.

The `conflated` resource is [`conflated.parquet`](CONFLATED_PARQUET.md);
`bom` is its [CycloneDX](CONFLATED_PARQUET.md#data-provenance)
provenance BOM as a standalone file. `spider-stats` is
[`spider-stats.parquet`](SPIDER_STATS.md), a debugging aid like the
tiles. `edits` is [`edits.parquet`](EDITS_PARQUET.md), whose format is
still experimental. [`edits-tiles`](EDITS_TILES.md) is a PMTiles
archive you can open right in the browser via
[`pmtiles.io`](https://pmtiles.io) (append
`#url=<the-url>&inspectFeatures=true`) — but it’s a visualization aid,
not a data product; build on `conflated.parquet` or `edits.parquet`
instead. The same goes for
[`edits-by-key`](EDITS_TILES.md#edits-by-keyzip), the edits of each
spider and Wikidata ID as GeoJSON (or, for the largest, PMTiles) in a
ZIP, for the map. And for [`details`](DETAILS.md), what the map shows after a click
on a place, in blocks of neighbours in a ZIP. And for
[`metrics-history`](METRICS_HISTORY.md), the project metrics of every
release so far, for the dashboard.

Releases up to 2026-12-21 also had `conflated-tiles`, a map of every
row of `conflated.parquet`; see [`CONFLATED_TILES.md`](CONFLATED_TILES.md)
for why it is gone and what to use instead.
