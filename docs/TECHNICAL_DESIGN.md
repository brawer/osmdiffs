# Technical design: `osmdiffs`

Status: Work in Progress — see [“Status”](#status) at the end of this
document for what’s still ahead.

## Objective

Compute a weekly diff between [AllThePlaces](https://alltheplaces.xyz/)
(a large, open database combining point-of-interest scrapes with
Open Government Data) and
[OpenStreetMap](https://www.openstreetmap.org/about), and turn that
diff into edit suggestions that a human can review and, if correct,
apply to OpenStreetMap.

## Background

### Why OpenStreetMap needs this

OpenStreetMap’s coverage of roads and administrative boundaries is
comprehensive. Points of interest are a different story: a shop,
restaurant, or other business only ends up on the map if a volunteer
happened to notice it and add it by hand — while most retail and
hospitality chains already publish exactly this information
themselves, as store locators and branch listings, because they want
customers to find them.

AllThePlaces exists to scrape that already-public data at scale, and
the OSM Foundation’s [Licensing Working
Group](https://osmfoundation.org/wiki/Licensing_Working_Group) has
[confirmed](https://osmfoundation.org/wiki/Licensing_Working_Group/Minutes/2023-08-14#Ticket%232023081110000064_%E2%80%94_First_party_websites_as_sources)
first-party websites as an acceptable data source for OSM.
In addition, AllThePlaces ingests various datasets, published under
clearly declared open-data licenses — municipal infrastructure,
government records, and more — so its scope reaches beyond retail
POIs, even though those still make up most of what it processes
today.

This project doesn’t apply bulk edits to OpenStreetMap, and has no
plans to: scraped data isn’t reliable enough to trust unreviewed, and
even if it were, bulk edits don’t fit how the OSM
community works — edits get proposed and reviewed by humans, not
pushed automatically by a script. What this project can do instead:
find the delta between the two datasets systematically, for the
whole planet, within a week, and turn it into edit proposals for
volunteers to review — turning “maybe someone notices eventually” into
a standing, repeatable check.

The edits this project publishes, `edits.parquet`, are data for that
review: for volunteers checking one place at a time, or for imports
that follow the
[OSM Import Guidelines](https://wiki.openstreetmap.org/wiki/Import/Guidelines),
with their community discussion and review. The project itself never
uploads to OpenStreetMap.

### What conflation is

“Conflation” is the general [GIS](https://en.wikipedia.org/wiki/Geographic_information_system)
term for combining two independently
produced geospatial datasets that describe overlapping real-world
features, so as to reconcile them into one better (or at least
cross-checked) result. It’s an old problem in GIS, going back to
combining paper maps and different survey sources long before
crowdsourced data existed; see the [OpenStreetMap wiki’s Conflation
page](https://wiki.openstreetmap.org/wiki/Conflation) for accessible
general background, including the tooling OSM’s own community already
uses for it (Hootenanny, JOSM’s Conflation plugin, Osmose). Matching
points of interest
specifically — deciding whether a point in one dataset and a point in
another dataset describe the same real-world place — is its own
well-studied sub-problem, surveyed in [Sun et al., “Conflating point of
interest (POI) data: A systematic review of matching
methods”](https://arxiv.org/abs/2310.15320) (2023). This pipeline’s
`conflate` step (below) is a POI-conflation implementation in that
sense, deliberately simple for now — see
[`src/matchers/`](../src/matchers/) for the actual matching logic, and
its own doc comments for what it does and doesn’t consider yet.

### OpenStreetMap’s data model, briefly

OpenStreetMap data is built from three element types: **nodes** (a
single point, the only element type that actually carries
latitude/longitude), **ways** (an ordered list of node references,
used for both lines and, when closed, area outlines), and
**relations** (a list of member elements — nodes, ways, or other
relations — with a role attached to each, used for anything that
doesn’t fit as a single way, from a multipolygon lake with islands to
a bus route). See the [OSM wiki’s “Elements”
page](https://wiki.openstreetmap.org/wiki/Elements) for the full
picture. The consequence that matters for this pipeline: a “place” in
OSM might be a node, or it might be a way or relation with no
coordinates of its own, only a shape built by resolving every member
down to its constituent nodes — this project has to construct real
geometry for all three cases, not just look up a point (see
`tables::feature_index` and `pipeline::osm::assemble` for how).

### Working with data bigger than RAM

A planet-scale OSM index doesn’t fit in memory on the kind of cheap
machine this pipeline is meant to run on. The pattern used throughout
[`tables`](../src/tables/) (see “Code structure” below): build the
table on disk — usually via [external
sorting](https://en.wikipedia.org/wiki/External_sorting), the
sort-chunks-then-merge technique for sorting more data than fits in
RAM — then [memory-map](https://en.wikipedia.org/wiki/Memory-mapped_file)
the finished file instead of loading it onto the heap. From there,
virtual memory does the rest: the OS keeps only the pages actually
being touched resident, backed by its page cache, so a table can be
far bigger than physical RAM without this project doing any caching of
its own. That’s not just assumed to work — it’s been verified on real,
memory-constrained hardware, including inside a container under a real
cgroup memory limit; see [“Why `conflate` doesn’t need its own
cache”](#why-conflate-doesnt-need-its-own-cache) below, and
[#711](https://github.com/brawer/osmdiffs/issues/711) for the
full sweep.

### What AllThePlaces does

AllThePlaces runs several thousand site-specific scrapers (“spiders”),
each written in Python against the [Scrapy](https://scrapy.org/)
framework — deliberately easy to write and contribute, which is a
large part of why the project has grown as far as it has. Most spiders
target one retail chain or brand’s own store-locator page, but a
growing share instead pull from Open Government Data portals under
clear open licenses, so the combined dump isn’t retail-only. It
publishes a combined weekly dump of every spider’s output as open data
(CC0), which several other projects already consume, including
OpenStreetMap-adjacent tooling and commercial mapping platforms. As
one (deliberately brief) indicator of how active the project is: as of
this writing, its
[repository](https://github.com/alltheplaces/alltheplaces) has around
16,000 commits, 800+ stars, and roughly 180 contributors.

### The OSM maintenance-tool ecosystem

Suggesting an edit is only useful if it reaches a human who can
actually review and apply it. A handful of established tools already
do this for different audiences, each with its own — unfortunately not
interchangeable — way of taking in machine-generated proposals:

- **[MapRoulette](https://maproulette.org/)** turns a batch of
  proposed changes (from an Overpass query or a GeoJSON file) into a
  “challenge”: a queue of small, independent tasks that volunteers
  work through one at a time, each reviewed and either applied or
  rejected by a human before anything touches OSM. Its audience skews
  toward “armchair mapping” — working from imagery and existing data,
  not necessarily visiting the place in person. This is the most
  direct fit for a system like this one: see its [challenge
  API](https://github.com/maproulette/maproulette-backend/blob/main/docs/challenge_api.md).
- **[Osmose](https://osmose.openstreetmap.fr/)** is a long-running
  (since 2008) quality-assurance tool: it runs its own analyzers over
  OSM data (and, for some checks, external open datasets) and surfaces
  the errors it finds for volunteers to fix. Third-party data can feed
  into it, but through writing a new analyzer plugin, not a simple
  upload endpoint — a heavier integration than MapRoulette’s.
- **[StreetComplete](https://wiki.openstreetmap.org/wiki/StreetComplete)**
  and **[Every Door](https://every-door.app/)** are mobile apps for
  surveying on the ground: StreetComplete generates its quests
  entirely from gaps it finds in OSM’s own current data (a missing tag
  on a pitch, a shop with no opening hours) and sends someone walking
  by to fill them in; Every Door is a general-purpose POI editor for
  the same on-the-ground audience. Neither currently accepts arbitrary
  externally-proposed edits the way MapRoulette does — they’re
  included here because they represent the *other* half of OSM’s
  editing audience (people checking things in person, not from a
  desk), which matters when deciding what kind of edit is worth
  proposing through which channel.

None of this is wired up yet (see “Status”): today’s outputs are
`conflated.parquet` (the raw match/no-match result; see
[`docs/outputs/CONFLATED_PARQUET.md`](outputs/CONFLATED_PARQUET.md))
and a [PMTiles](https://docs.protomaps.com/pmtiles/) archive for
visual review — not a submission to any of the above. Publishing
`conflated.parquet` itself is deliberate, not just a stopgap: how to
best turn a match into a human-reviewable edit proposal is still an
open question worth experimenting with, so the raw conflation result
is a public output in its own right — an intermediate milestone
toward this project’s actual goal, not just an internal implementation
detail.

## Technical design

### Pipeline overview

```mermaid
graph TD
    ATP_SRC@{ shape: cloud, label: "AllThePlaces weekly dump" }
    OSM_SRC@{ shape: cloud, label: "OpenStreetMap planet" }
    QRANK_SRC@{ shape: cloud, label: "QRank" }
    OSMVIEWS_SRC@{ shape: cloud, label: "OSMViews" }
    NSI_SRC@{ shape: cloud, label: "name-suggestion-index" }
    PRESETS_SRC@{ shape: cloud, label: "id-tagging-schema" }

    subgraph INPUTS [Inputs]
        ATP_SRC
        OSM_SRC
        QRANK_SRC
        OSMVIEWS_SRC
        NSI_SRC
        PRESETS_SRC
    end
    INPUTS --> FETCH_INPUTS("fetch_inputs<br/>(all in parallel)")
    FETCH_INPUTS --> ATP_ZIP[alltheplaces.zip]
    FETCH_INPUTS --> ATP_STATS[alltheplaces.stats.json]
    FETCH_INPUTS --> ATP_FALLBACKS[alltheplaces.fallbacks/]
    FETCH_INPUTS --> OSM_PBF[planet-latest.osm.pbf]
    FETCH_INPUTS --> QRANK_CSV[qrank.csv.gz]
    FETCH_INPUTS --> OSMVIEWS_TIFF[osmviews.tiff]
    FETCH_INPUTS --> NSI_JSON[nsi.json]
    FETCH_INPUTS --> PRESETS_JSON[id-presets.json]

    ATP_ZIP --> IMPORT_ATP(import_atp) --> ATP_PARQUET[alltheplaces.parquet]
    ATP_FALLBACKS --> IMPORT_ATP
    OSM_INDEX --> IMPORT_ATP
    IMPORT_ATP --> NONDESCRIPT_PHONES[alltheplaces.nondescript-phones]
    IMPORT_ATP --> NONDESCRIPT_EMAILS[alltheplaces.nondescript-emails]
    IMPORT_ATP --> NONDESCRIPT_WEBSITES[alltheplaces.nondescript-websites]
    IMPORT_ATP --> BRAND_DOMAINS[alltheplaces.brand-domains.tsv]
    ATP_STATS --> IMPORT_ATP
    IMPORT_ATP --> SPIDER_COUNTS[alltheplaces.spider-counts.tsv]
    PRESETS_JSON --> IMPORT_ATP
    IMPORT_ATP --> BREAKDOWN[alltheplaces.breakdown.tsv]
    ATP_PARQUET --> OSMVIEWS_RANKS(compute_osmviews_ranks)
    OSMVIEWS_TIFF --> OSMVIEWS_RANKS
    OSMVIEWS_RANKS --> OSMVIEWS_R[osmviews-ranks]

    OSM_PBF --> IMPORT_OSM(import_osm) --> OSM_INDEX[osm-features.index]

    ATP_PARQUET --> COLLECT_WIKI(collect_wikidata_ids)
    OSM_INDEX --> COLLECT_WIKI
    COLLECT_WIKI --> WIKIDATA[wikidata-ids]
    COLLECT_WIKI --> OSM_BRANDS[osm-brands.tsv]
    COLLECT_WIKI --> BRAND_NAMES[brand-names.tsv]
    WIKIDATA --> QRANK_QUANTILES(compute_qrank_quantiles)
    QRANK_CSV --> QRANK_QUANTILES
    QRANK_QUANTILES --> QRANK_Q[qrank-quantiles]

    ATP_PARQUET --> CONFLATE(conflate)
    OSM_INDEX --> CONFLATE
    NONDESCRIPT_PHONES --> CONFLATE
    NONDESCRIPT_EMAILS --> CONFLATE
    NONDESCRIPT_WEBSITES --> CONFLATE
    BRAND_DOMAINS --> CONFLATE
    NSI_JSON --> CONFLATE
    OSMVIEWS_TIFF --> CONFLATE
    OSMVIEWS_R --> CONFLATE
    QRANK_Q --> CONFLATE
    CONFLATE --> CONFLATED[conflated.parquet]
    CONFLATE --> DIAGNOSTICS[conflate.spider-diagnostics.tsv]
    PRESETS_JSON --> CONFLATE
    CONFLATE --> MISSING_BREAKDOWN[conflate.missing-breakdown.tsv]
    CONFLATED --> UPLOAD_CONFLATED(upload_conflated) --> S3A[("public S3")]

    CONFLATED --> SPIDER_STATS(compute_spider_stats)
    SPIDER_COUNTS --> SPIDER_STATS
    DIAGNOSTICS --> SPIDER_STATS
    ATP_STATS --> SPIDER_STATS
    OSM_BRANDS --> SPIDER_STATS
    BRAND_NAMES --> SPIDER_STATS
    SPIDER_STATS --> SPIDER_STATS_PARQUET[spider-stats.parquet]
    SPIDER_STATS_PARQUET --> UPLOAD_SPIDER_STATS(upload_spider_stats) --> S3A

    CONFLATED --> COMPUTE_METRICS(compute_metrics)
    BREAKDOWN --> COMPUTE_METRICS
    MISSING_BREAKDOWN --> COMPUTE_METRICS
    PRESETS_JSON --> COMPUTE_METRICS
    SPIDER_STATS_PARQUET --> COMPUTE_METRICS
    COMPUTE_METRICS --> METRICS_CUBE[metrics-cube.parquet]
    METRICS_CUBE --> UPLOAD_METRICS(upload_metrics) --> S3I[("internal S3")]
    S3I --> BUILD_METRICS_HISTORY(build_metrics_history)
    METRICS_CUBE --> BUILD_METRICS_HISTORY
    SPIDER_STATS_PARQUET --> BUILD_METRICS_HISTORY
    BRAND_NAMES --> BUILD_METRICS_HISTORY
    BUILD_METRICS_HISTORY --> METRICS_HISTORY[metrics-history.zip]
    METRICS_HISTORY --> UPLOAD_METRICS_HISTORY(upload_metrics_history) --> S3A

    CONFLATED --> MAKE_EDITS(make_edits)
    SPIDER_STATS_PARQUET --> MAKE_EDITS
    MAKE_EDITS --> EDITS_PARQUET[edits.parquet]
    EDITS_PARQUET --> UPLOAD_EDITS(upload_edits) --> S3A
    CONFLATED --> WRITE_DETAILS(write_details)
    EDITS_PARQUET --> WRITE_DETAILS
    WRITE_DETAILS --> DETAILS_ZIP[details.zip]
    DETAILS_ZIP --> UPLOAD_DETAILS(upload_details) --> S3A
    EDITS_PARQUET --> EXTRACT_EDITS_LAYERS(extract_edits_layers)
    PRESETS_JSON --> EXTRACT_EDITS_LAYERS
    WRITE_DETAILS --> EXTRACT_EDITS_LAYERS
    EXTRACT_EDITS_LAYERS --> RENDER_EDITS_OVERVIEW(render_edits_overview)
    EXTRACT_EDITS_LAYERS --> RENDER_EDITS_DETAIL(render_edits_detail)
    RENDER_EDITS_OVERVIEW --> JOIN_EDITS_TILES(join_edits_tiles)
    RENDER_EDITS_DETAIL --> JOIN_EDITS_TILES
    JOIN_EDITS_TILES --> EDITS_TILES[edits.pmtiles]
    EDITS_TILES --> UPLOAD_EDITS_TILES(upload_edits_tiles) --> S3A
    EDITS_PARQUET --> BUILD_EDITS_BY_KEY(build_edits_by_key)
    PRESETS_JSON --> BUILD_EDITS_BY_KEY
    CONFLATED --> EXTRACT_EDITS_CONTEXT(extract_edits_context)
    EDITS_PARQUET --> EXTRACT_EDITS_CONTEXT
    WRITE_DETAILS --> EXTRACT_EDITS_CONTEXT
    WRITE_DETAILS --> BUILD_EDITS_BY_KEY
    EXTRACT_EDITS_CONTEXT --> BUILD_EDITS_BY_KEY
    BUILD_EDITS_BY_KEY --> EDITS_BY_KEY[edits-by-key.zip]
    EDITS_BY_KEY --> UPLOAD_EDITS_BY_KEY(upload_edits_by_key) --> S3A

    CONFLATED --> UPLOAD_BOM(upload_conflated_bom) --> S3A
    UPLOAD_CONFLATED --> UPLOAD_DATAPACKAGE
    UPLOAD_SPIDER_STATS --> UPLOAD_DATAPACKAGE
    UPLOAD_EDITS --> UPLOAD_DATAPACKAGE
    UPLOAD_EDITS_TILES --> UPLOAD_DATAPACKAGE
    UPLOAD_EDITS_BY_KEY --> UPLOAD_DATAPACKAGE
    UPLOAD_DETAILS --> UPLOAD_DATAPACKAGE
    UPLOAD_BOM --> UPLOAD_DATAPACKAGE(upload_datapackage<br/>data/datapackage.json) --> S3A

    classDef process fill:#fce4ec,stroke:#ad1457,stroke-width:2px,color:#4a0e28,font-weight:bold;
    class FETCH_INPUTS,IMPORT_ATP,OSMVIEWS_RANKS,COLLECT_WIKI,QRANK_QUANTILES,IMPORT_OSM,CONFLATE,UPLOAD_CONFLATED,EXTRACT_EDITS_LAYERS,RENDER_EDITS_OVERVIEW,RENDER_EDITS_DETAIL,JOIN_EDITS_TILES,UPLOAD_EDITS_TILES,BUILD_EDITS_BY_KEY,UPLOAD_EDITS_BY_KEY,WRITE_DETAILS,UPLOAD_DETAILS,SPIDER_STATS,UPLOAD_SPIDER_STATS,COMPUTE_METRICS,UPLOAD_METRICS,BUILD_METRICS_HISTORY,UPLOAD_METRICS_HISTORY,UPLOAD_BOM,UPLOAD_DATAPACKAGE process;
```

(Pink boxes are processing steps; plain rectangles are the files they
read or write.)

Every top-level step above is logged with its own wall-clock time and
memory snapshot, regardless of success or failure — see
[`docs/LOGGING.md`](LOGGING.md). Steps are memoized against files
already in `--workdir`, so re-running the pipeline in the same
directory skips whatever it already built — including below the step
level, e.g. within `import_atp`/`import_osm`’s own sub-stages, each of
which checks its own inputs' modification times, not just whether its
output already exists (see
[#704](https://github.com/brawer/osmdiffs/issues/704)).
`pipeline.log` itself is uploaded — to the *internal* S3 bucket, not the
CDN-fronted public one — at the very end of a run no matter how the run
went (see [`upload_logs`](../src/pipeline/upload.rs)), so a failed run’s
log is never lost.

### Pipeline steps

Timings below come from two full-planet runs on production-representative
hardware, not a dev machine: a deliberately memory-constrained, bare
(uncontainerized) Hetzner cpx22 (2 vCPU / 4 GB RAM, peaking at ~174 GB
disk used) — see [#665](https://github.com/brawer/osmdiffs/issues/665)
for the full writeup — and a later, containerized Hetzner cpx42 (8 vCPU
/ 16 GB RAM, `podman run --memory=12g --cpus=6`) from the
[#711](https://github.com/brawer/osmdiffs/issues/711)/[#722](https://github.com/brawer/osmdiffs/issues/722)
`--mem-limit` sweep — see [`PRODUCTION.md`](PRODUCTION.md) for that
sweep’s full results and the recommended production configuration. The
two runs used different hardware and container configuration, so
aren’t directly comparable to each other; both are cited below where
they cover the same step. Treat the numbers below as data points
worth refreshing occasionally, not a guarantee — every run’s own
`pipeline.log` is uploaded to S3 alongside its output (see
[`LOGGING.md`](LOGGING.md)), so up-to-date numbers are always one log
fetch away.

- **`fetch_inputs`** ([`src/pipeline/inputs.rs`](../src/pipeline/inputs.rs))
  — downloads every external input in parallel, before any processing
  step runs: AllThePlaces’ latest published run
  ([`atp/fetch.rs`](../src/pipeline/atp/fetch.rs), logged as sub-step
  `fetch_inputs.atp`) and the OpenStreetMap planet dump
  ([`osm/fetch.rs`](../src/pipeline/osm/fetch.rs), `fetch_inputs.osm`;
  over plain HTTPS, a redirect straight to a well-provisioned cloud
  object store, not BitTorrent — see
  [#755](https://github.com/brawer/osmdiffs/pull/755) for why that
  switch happened), and the latest [QRank](https://qrank.toolforge.org/)
  file (`fetch_inputs.qrank`) and the latest
  [OSMViews](https://osmviews.brawer.ch/) raster
  (`fetch_inputs.osmviews`, about 560 MB). Both are discovered through
  their publisher's `datapackage.json` and checked against the SHA-256
  listed there ([`packaged.rs`](../src/pipeline/packaged.rs)). The
  latest [name-suggestion-index](https://nsi.guide) release
  (`fetch_inputs.nsi`, about 12 MB) comes from jsDelivr's npm CDN,
  checked against the SHA-256 in jsDelivr's package listing
  ([`npm.rs`](../src/pipeline/npm.rs), [`nsi.rs`](../src/pipeline/nsi.rs)); matching takes the names of
  brands, operators and networks from it
  ([`brand_names.rs`](../src/matchers/brand_names.rs)). The presets of
  [id-tagging-schema](https://github.com/openstreetmap/id-tagging-schema)
  (`fetch_inputs.id_presets`, about 350 KB) come the same way; `edits.pmtiles`
  takes the icon of each edit from them
  ([`id_presets.rs`](../src/pipeline/id_presets.rs)). Alongside, it
  reads our own published `datapackage.json` to learn which
  `spider-stats.parquet` came out last time (`fetch_inputs.previous`,
  [`previous_release.rs`](../src/pipeline/previous_release.rs)), kept
  in `previous-release.json`, and downloads that file into the workdir
  for `summarize_spider_churn`; unlike the inputs, failing to read
  either only logs a warning. For AllThePlaces spiders that are broken in the
  latest run, killed before they finished (a file in the dump, but no
  entry in `_results.json`) or down to fewer than half the features of
  their most recent healthy run, it fetches the spider's whole file from
  that run, if it is at most four weeks old, with HTTP range requests
  into the older `output.zip`: just its central directory and the one
  entry, not the gigabytes around them. Spiders that AllThePlaces
  removed don't get one, nor does a spider that a new one named
  `<spider>_*` took over from. The files go to `alltheplaces.fallbacks/`
  and what was done to `alltheplaces.fallbacks.json`, and `import_atp`
  reads them in place of the dump's files
  ([`atp/fallback.rs`](../src/pipeline/atp/fallback.rs),
  [#1010](https://github.com/brawer/osmdiffs/issues/1010)); failing to
  get them only logs a warning. Each input is hashed (SHA-256) while it streams in,
  and its provenance written to a `*.meta.json` sidecar. A broken or
  stalled connection, or a 5xx/408/429 answer, is retried with
  exponential backoff, and a download that broke off partway resumes
  with an HTTP `Range` request guarded by `If-Range`, so it starts over
  only if the file changed on the server in the meantime
  ([`download.rs`](../src/pipeline/download.rs),
  [#960](https://github.com/brawer/osmdiffs/issues/960)). A 404 for a
  file that is not there fails right away, but once the server has
  served a file, a later 404/410 for it (or any 4xx to a `Range`
  request) counts as a CDN glitch and is retried with a longer backoff
  of 10s, 30s, 60s, 120s
  ([#1007](https://github.com/brawer/osmdiffs/issues/1007)); every
  attempt and failure is logged with its URL. A download gives up after five
  failed attempts in a row without progress; then the other downloads
  are cancelled and the run aborts, and the next run resumes from the
  `.part` file left on disk. An input already in `--workdir` is reused rather than
  downloaded: when its sidecar is there along with either the raw file
  or the artifact built from it (`alltheplaces.parquet`,
  `osm-features.index`), so deleting the ~90 GB planet once its index
  is built doesn’t cost a re-download. A planet `.pbf` dropped in by
  hand without a sidecar (e.g. a regional extract for testing) is
  accepted too. Dominated by the planet download: **~28 minutes** on
  the cpx42 run below; the other inputs download alongside it.
- **`import_atp`** ([`src/pipeline/atp/`](../src/pipeline/atp/)) —
  parses every spider’s GeoJSON output out of the AllThePlaces zip, in parallel, filtering
  out any dataset not usable for OSM by its declared license or an
  explicit `use:openstreetmap` marker (`is_usable_for_osm()` in
  [`src/pipeline/atp/mod.rs`](../src/pipeline/atp/mod.rs)), converting
  positions in mainland China to WGS-84 for spiders that give them in
  GCJ-02 or BD-09 (found by comparing with the OSM index, so this step
  runs after `import_osm`; see
  [`docs/notes/2026-11-09-china-datum.md`](notes/2026-11-09-china-datum.md)),
  and writing the rest out as `alltheplaces.parquet`, sorted for spatial locality
  (see [`src/places/`](../src/places/)). While writing, it also
  external-sorts every (phone or fax number, location), (email
  address, location) and (website, location) pair by value and, in one
  streaming pass, writes the values whose places span at least 1 km
  (websites: 100 m) to
  `alltheplaces.nondescript-phones`, `alltheplaces.nondescript-emails`
  and `alltheplaces.nondescript-websites`, three `U64Set`s
  ([`nondescript/`](../src/pipeline/atp/nondescript/); emails and
  normalized websites are stored as a 64-bit hash): hotlines,
  switchboards, central or regional mailboxes, brand home pages and
  pages for a group of places that say nothing about which place a
  feature is,
  so a match on them should add little confidence. Values shared only
  by features at the same site stay usable; see
  [`notes/2026-10-24-shared-phone-numbers.md`](notes/2026-10-24-shared-phone-numbers.md)
  and
  [`notes/2026-10-24-shared-email-addresses.md`](notes/2026-10-24-shared-email-addresses.md)
  for how common either kind of sharing is, and why. It also writes
  `alltheplaces.brand-domains.tsv`, the website domains that belong to
  one brand, such as `denner.ch` for Denner
  ([`brand_domains.rs`](../src/matchers/brand_domains.rs)), so that
  conflation can tell the brand of an OSM feature that has a website
  but no `brand:wikidata`; see
  [`notes/2026-11-06-brand-domains.md`](notes/2026-11-06-brand-domains.md).
  Finally, it writes `alltheplaces.spider-counts.tsv`, which says for
  each spider how many features its file had, and how many were left
  out for their license or for having no usable geometry, or had their
  datum converted ([`spider_counts.rs`](../src/pipeline/atp/spider_counts.rs)).
  Next to it, `alltheplaces.breakdown.tsv` has the same counts by
  spider, country, class (from iD's presets) and brand, operator or
  network Wikidata ID, for the project metrics
  ([`breakdown.rs`](../src/pipeline/atp/breakdown.rs)). This parses
  every feature of the dump, also the ones left out for their license.
  It logs the totals, compared with AllThePlaces' own statistics for
  the run (`alltheplaces.stats.json`, fetched along with the zip from
  the `stats_url` in `history.json`; like any other input, the run
  stops if it can't be fetched): how many spiders had errors, and how
  many have a different number of features in the dump.
  **~3 minutes.**
- **`import_osm`** ([`src/pipeline/osm/`](../src/pipeline/osm/)) —
  does a first pass over the planet dump that
  decides, by tag, which nodes/ways/relations are even worth fully
  assembling, and which node coordinates and relation members they’ll
  need (`prune.rs`); builds real OGC geometry (point/line/polygon) for
  everything kept, resolving ways and relations down through their
  member nodes as OpenStreetMap’s data model requires (`assemble.rs`;
  see “Background” above); and writes the result into a memory-mapped
  spatial index (`OsmFeatureIndex`), queryable by S2 cell range
  without decoding every candidate (`index.rs`,
  [`src/tables/feature_index.rs`](../src/tables/feature_index.rs)).
  The index also keeps the country of each feature’s centroid, one
  byte per feature, so that later steps needn’t decode geometry to
  find it; looking them up adds about 30 seconds on the planet. An
  index in an older format is built again.
  **~4h48m** for the whole step on the #665 bare-VM run, back when the
  planet download itself went over BitTorrent and dominated that
  figure. On the newer, HTTPS-based cpx42 run, the download itself
  took **~28 minutes** — roughly 10x faster than the old BitTorrent
  baseline — with the whole step (download + SHA-256 hash + prune/
  assemble/index-build) completing in **2h24m12s**; the download and
  hash have since moved to `fetch_inputs`, with the hash now computed
  while downloading instead of in a separate pass. The two runs’
  compute-heavy portions (prune/assemble/index-build) aren’t a clean
  apples-to-apples comparison, since they ran under different CPU
  counts and memory limits.
- **`compute_osmviews_ranks`**
  ([`src/pipeline/osm_views.rs`](../src/pipeline/osm_views.rs)) — looks
  up the OSMViews `rank()` at every ATP feature's location and stores
  them sorted in `osmviews-ranks`, so any location's `rank()` can be
  turned into its quantile among the places ATP covers. Raw ranks of
  inhabited places bunch up (in Switzerland, 80% lie between 0.40 and
  0.61); quantiles spread them over 0 to 1 like the QRank quantiles.
  Used by `conflate` for the `importance` column.
- **`collect_wikidata_ids`**
  ([`src/pipeline/wikidata_ids.rs`](../src/pipeline/wikidata_ids.rs)) — collects
  every `brand:wikidata`, `operator:wikidata` and `network:wikidata`
  value on ATP and OSM features into one set, the reference population
  for ranking a feature by the QRank quantile of its brand
  ([#713](https://github.com/brawer/osmdiffs/issues/713)). Plain
  `wikidata` is left out, since on OSM it mostly points at cities,
  rivers and the like. Visits every feature in `osm-features.index`.
  On the side, it writes `osm-brands.tsv`, the number of OSM features
  per Wikidata ID, country and main category (such as
  `shop=supermarket`), and `brand-names.tsv`, one `brand`,
  `operator` or `network` name per ID and key: the most common one in
  Latin script, or else the most common one, from OSM and ATP
  ([`brand_totals.rs`](../src/pipeline/brand_totals.rs)). The spider
  stats compare ATP with the first, and show the second so that
  readers needn't look up Wikidata IDs.
- **`compute_qrank_quantiles`**
  ([`src/pipeline/qrank/mod.rs`](../src/pipeline/qrank/mod.rs)) — gives
  each ID in `wikidata-ids` that has pageviews its QRank quantile among
  those same IDs (mid-rank for ties), so brand importance can be
  combined with unrelated signals such as OSMViews. IDs without
  pageviews are left out and count as no brand: many brand items from
  the Name Suggestion Index have no Wikipedia article. Used by
  `conflate` for the `importance` column.
- **`conflate`**
  ([`src/pipeline/conflate/mod.rs`](../src/pipeline/conflate/mod.rs))
  — a single scan over AllThePlaces (the smaller of the two datasets),
  in spatial order; for each feature, builds a search cap around its
  centroid and queries `OsmFeatureIndex` for OSM candidates inside it,
  scoring each (see [`src/matchers/`](../src/matchers/)) and keeping
  the best. Opens the nondescript phone and email sets from
  `import_atp`, so that hotlines and central mailboxes never count as
  matching evidence. Writes one row per ATP feature that a matcher
  handles — matched or not — to
  `conflated.parquet`, and logs how many features of which spiders no
  matcher handles. On the side, it writes
  `conflate.spider-diagnostics.tsv` for the spider stats
  ([`diagnostics.rs`](../src/pipeline/conflate/diagnostics.rs)): why
  features found no match, and how many of a sample per spider still
  match when moved 2 km away. Why features found no match is also
  broken down by country, class and Wikidata ID, as in `import_atp`'s
  breakdown, in `conflate.missing-breakdown.tsv`, for the metrics
  cube. Each row comes with an `importance` from 0 to 1 (see
  [`src/pipeline/importance.rs`](../src/pipeline/importance.rs)): a
  weighted mean of the location's OSMViews quantile, the brand's QRank
  quantile and a coarse score for the kind of place
  (`MatchMask::importance`), turned into a quantile among all rows
  once every row is known (see
  [`notes/2026-10-27-merging-ranks.md`](notes/2026-10-27-merging-ranks.md)
  for why). See
  [`docs/outputs/CONFLATED_PARQUET.md`](outputs/CONFLATED_PARQUET.md)
  for that file’s schema. **~8 minutes** (~5 min matching, ~3 min
  writing) for 3.8M ATP features against the full OpenStreetMap
  planet, on the #665 bare-VM run. **10m37s** on the cpx42 run,
  writing 1,731,159 rows (719,507 matched).
- **`compute_spider_stats`**
  ([`src/pipeline/spider_stats.rs`](../src/pipeline/spider_stats.rs))
  — scans `conflated.parquet` once and writes `spider-stats.parquet`,
  one row per AllThePlaces spider: what became of its features, how
  they matched, how far their tags agree, and how its brands compare
  with OpenStreetMap by country. Adds the counts that `import_atp`
  and `collect_wikidata_ids` set aside, and AllThePlaces' own run
  statistics. See
  [`docs/outputs/SPIDER_STATS.md`](outputs/SPIDER_STATS.md) for the
  schema. Uploaded by `upload_spider_stats`, like the files below.
- **`compute_metrics`**
  ([`src/pipeline/metrics.rs`](../src/pipeline/metrics.rs)) — writes
  `metrics-cube.parquet`, the weekly record of the project metrics
  ([#1437](https://github.com/brawer/osmdiffs/issues/1437)): the funnel
  of fate and the addresses by country, class, spider and Wikidata ID.
  Takes the top of the funnel from `alltheplaces.breakdown.tsv`, why
  features are missing from `conflate.missing-breakdown.tsv`, and
  scans the ATP side of `conflated.parquet` for the rest. Fails unless
  the cube adds up to `spider-stats.parquet` for every spider.
  `upload_metrics` puts it in the **internal** bucket as
  `metrics/cube-<YYYYMMDD>-<hash8>.parquet`, outside the reach of
  garbage collection, where the cubes are kept for good. A release
  doesn't depend on the cube, so a failure of either step is logged
  and the run goes on. See
  [`docs/outputs/METRICS_CUBE.md`](outputs/METRICS_CUBE.md).
- **`build_metrics_history`**
  ([`src/pipeline/metrics_history.rs`](../src/pipeline/metrics_history.rs))
  — downloads the cubes of the internal bucket that the workdir doesn't
  have yet into `metrics-cubes/`, and rebuilds `metrics-history.zip`
  from all of them and this run's, for the dashboard
  ([#1438](https://github.com/brawer/osmdiffs/issues/1438)): the
  series for the world, every country and every class, directories of
  the spiders and Wikidata IDs, and each key's slice, in entries that
  the app fetches with range requests. That takes seconds.
  `upload_metrics_history` publishes it like the files below. Like the
  cube, a release doesn't depend on it, so if either step fails, the
  release goes out without it. See
  [`docs/outputs/METRICS_HISTORY.md`](outputs/METRICS_HISTORY.md).
- **`summarize_spider_churn`**
  ([`src/pipeline/spider_churn.rs`](../src/pipeline/spider_churn.rs))
  — compares `spider-stats.parquet` with last week's and logs what
  changed, for whoever reviews the run
  ([#1020](https://github.com/brawer/osmdiffs/issues/1020)): one INFO
  line with how many spiders are new, gone, down to 0 features, down
  to fewer than half (both by `fallback::breakage`, the test that
  picks spiders for older data), killed before they finished, still
  broken, out of older data because their last healthy run is now
  more than four weeks old, or back, plus which spiders use older
  data; and one WARN line per spider that lost features and had at
  least 100 last week, most lost first, and per spider whose match
  rate, (`same` + `located_in`) / `rows`, dropped by 20 points or more
  from at least 100 rows. Without last week's file, it logs that and
  goes on.
- **`review_spider_hours_contacts`**
  ([`src/pipeline/spider_hours_contacts.rs`](../src/pipeline/spider_hours_contacts.rs))
  — compares the opening hours and contacts of each spider with last
  week's ([#1042](https://github.com/brawer/osmdiffs/issues/1042)),
  and logs one WARN line per spider whose share of features with
  `opening_hours`, `phone`, `email` or `website` halved, whose share
  of values that don't parse rose by 20 points, whose agreement with
  OSM on `opening_hours` or `phone` dropped by 20 points, or whose most
  common value rose by 20 points or past 90%, and per spider that
  passed the opening-hours gate of `make_edits` last week and fails
  it this week. One
  INFO line `spider_hours_contacts: review` sums them up.
- **`make_edits`**
  ([`src/pipeline/edits/`](../src/pipeline/edits/)) — reads
  `conflated.parquet` and writes `edits.parquet`, one row per
  OpenStreetMap element with the tag changes AllThePlaces suggests for
  it: contact tags, Wikidata IDs of brands, operators and networks,
  and the service tags of postal partners
  ([plan](notes/2026-11-23-edits-parquet.md)). It skips spiders whose
  run looks broken against last week's `spider-stats.parquet` (the
  same tests as `summarize_spider_churn`), and per spider the opening
  hours that disagree with OpenStreetMap too often on matched pairs
  (the gate in `opening_hours.rs`). Two passes over
  `conflated.parquet`: the first decides the changes from the columns
  the rules need, the second reads the full OSM side of the elements
  that get an edit. See
  [`docs/outputs/EDITS_PARQUET.md`](outputs/EDITS_PARQUET.md) for the
  schema.
- **`write_details`**
  ([`src/pipeline/details.rs`](../src/pipeline/details.rs)) — writes
  `details.zip`, for every row of `conflated.parquet` what the map
  shows after a click on the place, with the edit of `edits.parquet`
  on the row of its first source. Rows are packed in `fid` order into
  blocks of up to 32 rows and 64 KB of JSON, never splitting the
  sources of an edit, and each block becomes a deflated entry of a
  ZIP64 archive written by hand, so that the step knows where each
  block's data starts, for the tiles to point to
  ([#1322](https://github.com/brawer/osmdiffs/issues/1322)). Runs
  before the tiles and `edits-by-key.zip` for that reason. The edits
  go through an external sort by their first source; a first scan of
  `conflated.parquet` serializes only the rows that are copied into
  the block of an edit whose sources aren't consecutive. See
  [`docs/outputs/DETAILS.md`](outputs/DETAILS.md) and
  [the design note](notes/2026-12-23-feature-details.md).
- **`extract_edits_layers` / `render_edits_overview` /
  `render_edits_detail` / `join_edits_tiles`**
  ([`src/pipeline/edits_tiles.rs`](../src/pipeline/edits_tiles.rs)) —
  turn `edits.parquet` into `edits.pmtiles`, a map of the suggested
  edits: one scan writes an overview layer (one point per edit, with
  four properties) and a detail layer (one point per edit with what
  the map draws, plus a line from the AllThePlaces position), each
  with the icon of the best-matching id-tagging-schema preset, which
  tippecanoe renders at z0–12 and z13–14, and `tile-join` merges
  ([plan](notes/2026-11-28-edits-map.md)). Both passes have explicit
  zoom bounds (`tiles::ZoomRange`), never tippecanoe's `-zg`, which
  doesn't terminate on near-zero-length link lines (see
  `tiles::DETAIL_MAX_ZOOM`). In the overview, a tippecanoe feature
  filter (`-j`) on the importance rounded to two decimals decides what
  coarse zooms show: the top 1% at z0, 4% at z1, 16% at z2, 64% at z3
  and everything from z4 on, with no random dot-dropping (`-r 1`) and
  `--drop-densest-as-needed` only as the safety net for oversized
  tiles; the same filter leaves that property out of the tiles. The
  detail points carry
  `detail_offset` and `detail_length`, the block of `details.zip` that
  `write_details` reports for them, and little else: a click reads
  the rest from the block
  ([#1323](https://github.com/brawer/osmdiffs/issues/1323)). See
  [`docs/outputs/EDITS_TILES.md`](outputs/EDITS_TILES.md) for the
  layer and its properties.
- **`extract_edits_context`**
  ([`src/pipeline/edits_context.rs`](../src/pipeline/edits_context.rs)) —
  a scan of `conflated.parquet` that writes the context points, one for
  each AllThePlaces feature that led to no edit and each OpenStreetMap
  feature that may be gone, with the keys of `edits-by-key.zip` that
  it is in. The map of all edits leaves them out, since there is
  nothing to do about them.
- **`build_edits_by_key`**
  ([`src/pipeline/edits_by_key.rs`](../src/pipeline/edits_by_key.rs)) —
  a second scan of `edits.parquet`, and a scan of the context points,
  that writes `edits-by-key.zip`, one deflated GeoJSON
  FeatureCollection per AllThePlaces spider (its edits, then its
  context points) and per Wikidata ID in
  `brand:`/`operator:`/`network:wikidata`, behind an `index.json` with
  each key's byte range, so that the map's filtered mode can fetch one
  key with a range request. A key of more than 100,000 features gets a
  PMTiles archive from Tippecanoe instead, stored uncompressed, so that
  the map can fetch its tiles with range requests. One compact record
  per feature and key goes through an external sort by entry and row, so
  memory stays at the sort's buffer (64 MB) and one deflate buffer;
  each key's `bbox` is bounded while spooling, with
  `geometry::bbox::BoundsBuilder`, so that it can come first.
  Entries go to a temporary file, and a key whose data
  equals an earlier key's shares it. The ZIP is written by hand, since
  the index must know where the other entries' data starts. See
  [`docs/outputs/EDITS_TILES.md`](outputs/EDITS_TILES.md#edits-by-keyzip).
- **`upload_conflated` / `upload_spider_stats` / `upload_edits` / `upload_details` / `upload_edits_tiles` / `upload_edits_by_key`**
  ([`src/pipeline/upload.rs`](../src/pipeline/upload.rs)) — push the
  data output, its tiles and the spider statistics to the public (`PUBLIC_S3_*`)
  bucket, each under a dated, content-hashed key
  `data/<stem>-<YYYYMMDD>-<hash8>.<ext>` (see
  [`PRODUCTION.md`](PRODUCTION.md#what-the-pipeline-publishes) for the
  CDN contract behind that naming). Each step also SHA-256s the file
  first (the key depends on the hash, so this can't ride the upload's
  own read); **~5.5s** for `conflated.parquet` itself at full-planet
  scale (cpx42 run), plus tens of seconds of hashing; the other two are
  not yet measured on their own.
- **`upload_conflated_bom` / `upload_datapackage`**
  ([`src/pipeline/upload.rs`](../src/pipeline/upload.rs)) — after every
  dated file is up: write `conflated-<date>-<hash8>.cdx.json` (the
  provenance BOM as a standalone file, carrying the Parquet's own
  digests) and then `data/datapackage.json` (a
  [Frictionless](https://datapackage.org/) manifest listing every file
  with size + hash, the one object at a stable key). Small; the manifest
  goes last so "listed" always implies "already uploaded".
- **`upload_logs`** (same file, pushes the run's own log to the
  *internal* `INTERNAL_S3_*` bucket) isn't wrapped by the same per-step
  timing machinery as the others (see `run_pipeline` in
  [`src/pipeline/mod.rs`](../src/pipeline/mod.rs)), so it has no
  comparable number here — it's a single small JSON file, not expected
  to be a meaningful cost either way.

### Why `conflate` doesn’t need its own cache

`OsmFeatureIndex` is memory-mapped rather than backed by an explicit
decode cache. The reasoning: since `conflate` visits ATP in spatial
order, the OSM candidates it looks up tend to cluster the same way, so
the OS/CPU page cache keeps the relevant part of a planet-scale index
resident on its own, without this project having to build and tune a
cache of its own. That depends on how the hardware actually behaves,
so it wasn’t taken on faith — it was verified by running the pipeline
on production hardware, not just a development machine, since
page-cache behavior under real memory pressure and container limits
doesn’t reliably transfer from a laptop.

On the same [#665](https://github.com/brawer/osmdiffs/issues/665)
run, peak RSS was 3.16–3.39 GiB on a 3.7 GiB box (cgroup accounting
agrees: ~3.5 GB) — and during `conflate.match` specifically, over 94%
of that was page-cache-backed (`rss_file_bytes`), not heap. That’s not
a hard ceiling the way heap-allocated memory would be: below it, the
kernel doesn’t crash, it just evicts and re-reads pages more often,
which shows up as slower wall-clock time, not an out-of-memory kill —
so it’s not moot even though the memory is “just” cache. A box with
meaningfully less RAM than the actively-touched working set erodes
exactly the speed benefit this design exists for.

That reasoning held on the #665 bare VM, but a bare VM has no
configured cgroup memory limit at all — `cgroup_current_bytes` is
normally still populated (systemd puts every service unit into its own
cgroup even outside a container), but `cgroup_max_bytes` reads `None`
without one; see
[`src/pipeline/memstats.rs`](../src/pipeline/memstats.rs)’s own doc
comment. The design’s central bet is specifically about page-cache
accounting *under* such a limit, which only a real container can
exercise. The cpx42 run cited above gave a first container data point:
under a comfortable 12 GB `podman --memory` limit, `rss_file_bytes`
again dominated during `conflate.match` (11.0 GB of 11.2 GB total
RSS), with no OOM-kill even while `cgroup_current_bytes` briefly
touched 89–90% of the limit during the later, non-`conflate` steps. A
follow-up `--mem-limit` sweep down to genuinely tight limits
([#711](https://github.com/brawer/osmdiffs/issues/711))
confirmed the design holds well below that comfortable baseline too —
see [`PRODUCTION.md`](PRODUCTION.md) for the full results and the
recommended production memory limit.

### Reproducibility and restarts

The pipeline is meant to run as a scheduled batch job — most likely a
Kubernetes `CronJob` on an ephemeral CSI volume. That volume starts
empty on a first attempt, but a restarted attempt (node failure,
pre-emption, an OOM-killed step) sees a **partially populated** workdir.
Two properties keep that safe:

- **Every step writes to a temp file and atomically renames it** into
  place once complete (`*.tmp` → `rename`). A restart therefore finds
  each intermediate either fully written (and reuses it — every step
  short-circuits when its output already exists) or absent (and redoes
  it). There is never a half-written file to trip over.
- **`conflated.parquet` is byte-reproducible.** Re-running `conflate`
  on the same inputs produces the identical file, so it doesn’t matter
  whether a restart reuses the first attempt’s copy or rebuilds it. This
  requires that nothing in the output depends on the wall clock or on
  chance:
  - The embedded CycloneDX provenance BOM
    ([`src/pipeline/provenance.rs`](../src/pipeline/provenance.rs))
    anchors every timestamp (`metadata.timestamp`, the output
    component’s `version`, the workflow’s `timeStart`/`timeEnd`) to
    `max(AllThePlaces run end, OSM planet replication)` — the
    freshness of the most-recently-updated input — rather than to
    “now”. Its `serialNumber` is a version-5 UUID derived from the
    inputs’ SHA-256s, not a random v4 UUID.
  - The Parquet row order is a total order
    ([`ParquetRow::cmp`](../src/pipeline/conflate/writer.rs)): the S2
    spatial key, then OSM id, then the ATP spider/tags, then the
    geometry bytes as a final tie-break, so co-located near-duplicate
    features can’t be reordered by parallel scheduling.
  - ZSTD compression and the Arrow writer are themselves deterministic
    for a fixed library version (pinned in the release container).

The one input this leaves is `--run_id` — a scheduler-supplied
identifier for *this execution*, distinct from the data. It is
normalised once at startup to a filesystem/URL-safe form (unsafe
character runs → `_`, plus a short hash of the original when that
changed anything, so distinct IDs can’t collide) and that value is then
used everywhere it’s written down: the BOM’s workflow `uid`, the run’s
`pipeline.log` object key, and the `workdir/run_id` sentinel. On a
restart the pipeline checks the sentinel matches — a workdir that
already belongs to a different run is refused rather than
half-overwritten. A local run without `--run_id` skips the check.

**Not reproducible, by design:** the PMTiles archives (tippecanoe runs
in parallel and stamps its own metadata — and they’re a debugging aid,
not a data product) and `pipeline.log` (wall-clock timestamps, timings,
memory snapshots — the point of a log).

### Code structure

Top-level modules (see [`src/lib.rs`](../src/lib.rs)):

| Module | Purpose |
|---|---|
| [`pipeline`](../src/pipeline/) | Orchestrates every step above, and owns their implementation: `pipeline::osm` (fetch/prune/assemble/index), `pipeline::conflate`, `pipeline::edits`, `pipeline::atp` (fetches and parses AllThePlaces’ data), plus pipeline-internal subsystems (`pipeline::provenance`, `pipeline::logging`, `pipeline::memstats`) that, despite the name, aren’t generic utilities — they’re only ever used from within `pipeline`. |
| [`tables`](../src/tables/) | On-disk, memory-mapped data structures shared across the pipeline (string pools, spatial indexes, external-sort-backed tables). |
| [`places`](../src/places/) | The `Place` type (an AllThePlaces feature) and its Parquet reader/writer. |
| [`matchers`](../src/matchers/) | Scores an OSM candidate against an ATP feature. |
| [`geometry`](../src/geometry/) | Shared geometry-construction helpers (ring-building, polygon unions, S2 coverage stats, …). |
| [`utils`](../src/utils.rs) | Small, generic helpers genuinely shared by more than one otherwise-independent part of the crate. |

Related documentation:

- [`docs/TESTING.md`](TESTING.md) — how tests are organized and what
  CI enforces.
- [`docs/LOGGING.md`](LOGGING.md) — the JSON log format every pipeline
  step writes, and where weekly-run logs end up archived.
- [`docs/SUPPLY_CHAIN_SECURITY.md`](SUPPLY_CHAIN_SECURITY.md) — SBOM,
  build provenance, and the release process’s security properties.
- [`docs/RELEASING.md`](RELEASING.md) — how to cut a release.
- [`docs/PRODUCTION.md`](PRODUCTION.md) — hardware sizing, required
  configuration, and what to monitor, for whoever eventually runs this
  somewhere real.
- [`docs/outputs/`](outputs/) — the schema of files this pipeline
  produces for public consumption.

## Status

We wanted to get the pipeline running end to end before polishing any
single piece of it. As of this writing, it does: it produces
`conflated.parquet`, a PMTiles archive of it for visual review,
per-spider statistics, and `edits.parquet` with suggested tag changes,
each uploaded to S3 at the end of a run. Edits so far cover contact
tags, Wikidata IDs and postal partners; creates, deletes and opening
hours follow [the plan](notes/2026-11-23-edits-parquet.md). What’s still ahead follows from
that same choice — several pieces are deliberately simple placeholders
until the full pipeline was proven out:

- It does not yet run on an automatic weekly schedule in production —
  see [`docs/PRODUCTION.md`](PRODUCTION.md) for what’s known so far
  about what that would take.
- Nothing yet uploads suggested edits to any of the tools described
  above — that integration (most likely MapRoulette first, given its
  API is the closest fit) is future work, not yet designed in detail.
- These matchers are implemented. `PoiMatcher` matches shops,
  restaurants, hotels, schools and fuel stations on an exact
  `brand:wikidata` tag, or on a shared phone number, email address,
  website, brand name, brand website domain or street address with a
  compatible category,
  one to one within a spider unless the features are within 25 m of
  each other or share a contact (see
  [`notes/2026-10-25-phone-and-email-matching.md`](notes/2026-10-25-phone-and-email-matching.md),
  [`notes/2026-11-05-brand-name-matching.md`](notes/2026-11-05-brand-name-matching.md),
  [`notes/2026-11-06-brand-domains.md`](notes/2026-11-06-brand-domains.md)
  [`notes/2026-11-06-website-matching.md`](notes/2026-11-06-website-matching.md)
  and [`notes/2026-11-08-exclusive-poi-matching.md`](notes/2026-11-08-exclusive-poi-matching.md));
  a candidate whose phone, email or website agrees wins over a slightly
  closer one, see
  [`notes/2026-11-25-agreeing-contacts.md`](notes/2026-11-25-agreeing-contacts.md));
  for how street addresses are compared, see
  [`notes/2026-11-17-street-addresses.md`](notes/2026-11-17-street-addresses.md)
  and [`notes/2026-11-17-address-evidence.md`](notes/2026-11-17-address-evidence.md));
  for brands that replaced others in a country, see
  [`notes/2026-11-18-former-brands.md`](notes/2026-11-18-former-brands.md)).
  `TransitMatcher` matches public transport stops, platforms and
  tracks by `ref:IFOPT`, `uic_ref` and `local_ref`, so far tuned for
  Switzerland (see
  [`notes/2026-10-30-transit-matching.md`](notes/2026-10-30-transit-matching.md)).
  `InfrastructureMatcher` matches post boxes, defibrillators, benches,
  fire hydrants, public bookcases, bicycle parking, waste baskets,
  fountains, toilets, bike-share stations, charge points and parcel
  lockers by
  distance, one to one, with a search radius and ref rules per spider
  (see
  [`notes/2026-11-05-infrastructure-matching.md`](notes/2026-11-05-infrastructure-matching.md)
  and
  [`notes/2026-11-06-hydrants-bookcases-bicycle-parking.md`](notes/2026-11-06-hydrants-bookcases-bicycle-parking.md)
  and
  [`notes/2026-11-06-waste-baskets-fountains-toilets.md`](notes/2026-11-06-waste-baskets-fountains-toilets.md)
  and
  [`notes/2026-11-22-parcel-lockers.md`](notes/2026-11-22-parcel-lockers.md)).
  `ParkingMatcher` matches car parks (`amenity=parking`) by position:
  an OSM car park that contains the ATP point, or is within 5 m, or
  within 10 m if it has the same brand or operator; one of another
  brand or operator never matches, nor does a nameless one that isn't
  public or is far too large for the ATP capacity (see
  [`notes/2026-12-13-parking-lots.md`](notes/2026-12-13-parking-lots.md)).
  Still ahead: matching by name, including CJK names (see
  [#953](https://github.com/brawer/osmdiffs/issues/953)), and
  matching trees by distance and species (see
  [#954](https://github.com/brawer/osmdiffs/issues/954)). Street lamps
  have no matcher yet either.
- There’s no per-row match-confidence signal yet. Low-zoom tiles
  select features by `importance` (see
  [#713](https://github.com/brawer/osmdiffs/issues/713)), but not by
  how sure we are of a match.
