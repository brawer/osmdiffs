# Metrics cube

Every release writes a metrics cube: what became of the AllThePlaces
features, by country, class, spider and Wikidata ID. It is the
long-term record of the project metrics
([#1006](https://github.com/brawer/osmdiffs/issues/1006)); the
dashboard's history file, [`metrics-history.zip`](METRICS_HISTORY.md),
is rebuilt from the cubes with every run
([#1438](https://github.com/brawer/osmdiffs/issues/1438)).

The cube is internal. The pipeline uploads it to the **internal**
bucket (`INTERNAL_S3_*`, next to the run logs) as
`metrics/cube-<YYYYMMDD>-<hash8>.parquet`, where `<YYYYMMDD>` is the
release date and `<hash8>` the first eight hex digits of the file's
SHA-256. Garbage collection only cleans `data/` in the public bucket,
so the cubes are kept for good. There is no backfill: the history
starts with the first release that wrote a cube, 2026-12-30
(v0.10.3). Two runs whose release date is the same, such as a rerun,
write two cubes of that date, and the history takes the newer one.

## Rows

One row per (country, class, spider, Wikidata ID) that has any
features, sorted by country, class, spider and Wikidata ID, in a
single row group. The first cube, of the release of 2026-12-30
(v0.10.3), has 55,633 rows for 6,197 spiders and 254 countries, in
602KB.

- `country`: ISO 3166-1 alpha-2 code, such as `CH`, of the country at
  the feature's centroid, where AllThePlaces put it (after converting a
  Chinese datum, but before any correction for a Google Maps camera
  center). Null without a usable geometry, or in the open sea.
- `class`: the class that the map colors the feature's icon by, from
  iD's presets: `food`, `shopping`, `lodging`, `health`, `leisure`,
  `services`, `infrastructure` or `tree`. Null if no preset matches,
  mostly for features without a kind.
- `spider`: the AllThePlaces spider.
- `wikidata_id`: a brand, operator or network Wikidata ID, such as
  `Q38076`, or null.

The rows with a null `wikidata_id` count every feature once. A feature
with brand, operator or network Wikidata IDs counts once more in the
row of each ID, as in spider-stats' `brands`. So the Wikidata
breakdown doesn't add up to the total, but the other three dimensions
do: summing the rows with a null `wikidata_id` gives spider-stats'
totals for every spider, which the pipeline checks before it uploads
the cube.

## Counters

All counters are `UINT64`, never null, and mean what the columns of
the same name mean in
[`spider-stats.parquet`](SPIDER_STATS.md).

The funnel of fate:

| Column | Meaning |
|---|---|
| `dump_features` | features in the spider's file in the AllThePlaces dump |
| `not_for_osm` | left out, since their license doesn't allow them in OpenStreetMap |
| `held_back` | left out, since the spider is held back |
| `no_geometry` | left out, without a geometry |
| `bad_geometry` | left out, with a geometry we can't use |
| `no_kind` | left out, without tags that say what kind of place it is |
| `no_matcher` | of a kind that no matcher handles |
| `rows` | rows in `conflated.parquet` |
| `same` | rows that matched an OpenStreetMap feature |
| `located_in` | rows located in an OpenStreetMap feature, such as a shop in a mall |
| `missing_in_osm` | rows that matched nothing |
| `missing_no_candidate` | missing features without an OpenStreetMap feature of their kind nearby |
| `missing_rejected` | missing features whose nearby candidates the matcher rejected |
| `missing_taken` | missing features whose candidates other features of the spider took |

The addresses of the rows:

| Column | Meaning |
|---|---|
| `no_address` | no address at all, or only the country |
| `coarse` | only areas, such as a city, postcode or street |
| `fine_unparsed` | a fine address that we couldn't turn into OpenStreetMap tags |
| `fine` | a fine address that we turned into tags |
| `partly_parsed` | of `fine`, those with part of the one-line address in no tag |

The first four of these add up to `rows`.

Later releases will add create candidates, creates and edits.

## Key-value metadata

| Key | Value |
|---|---|
| `osmdiffs:release_date` | the release date, `YYYY-MM-DD`, as `version` in `datapackage.json` |
| `osmdiffs:atp_run_date` | the day the AllThePlaces run started |
| `osmdiffs:planet_date` | the day of the planet's replication timestamp |
| `osmdiffs:pipeline_version` | the version of this pipeline, such as `0.10.2` |

The dashboard marks releases where the pipeline version changed, since
code changes move the numbers as much as OpenStreetMap does.
