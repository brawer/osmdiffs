# Metrics history

*The resource is called `metrics-history`.* It is the history of the
project metrics ([#1006](https://github.com/brawer/osmdiffs/issues/1006))
for the dashboard: what became of the AllThePlaces features in every
release so far, by country, class, spider and Wikidata ID. ⚠️ Like the
tiles, it's for visualization only, and may change or go away without
notice. The long-term record is the internal
[metrics cubes](METRICS_CUBE.md), and every run rebuilds this file from
all of them: the cubes in the internal bucket, and the one of the run
itself. Where several cubes are of the same release, as after a rerun,
or when the AllThePlaces run didn't move and a newer planet gave the
same release date
([#1230](https://github.com/brawer/osmdiffs/issues/1230)), the one
uploaded last wins, so that week drops out of the history. Without an internal bucket, as in a local
run, the history has the run's own release only.

## Container

The archive is a standard ZIP, so `unzip -l` lists it and `unzip -p`
prints an entry. Every entry is JSON, deflated at the highest level,
and dated with the time the inputs were current, which also dates the
published files. The same cubes always give the same bytes.

A browser needs no ZIP library, as for
[`edits-by-key.zip`](EDITS_TILES.md#edits-by-keyzip). Fetch the start
of the file with a range request: its first 30 bytes are the local
header of `index.json`, which gives the length of the deflated index
(the 4 bytes at offset 18) and where it starts (30 plus the 2-byte
lengths at offsets 26 and 28, little endian). Every other entry is
found by an `offset`, where its data starts in the file, past the
entry's local header, and a `length`, the length of the deflated data:
fetch `length` bytes at `offset`, and inflate them with
`DecompressionStream('deflate-raw')`.

So the front page of the dashboard costs the manifest and one range
request, and a spider or brand page two more small ones.

## Series

Every number comes in a series: columnar JSON with `dates`, the release
dates (`YYYY-MM-DD`, as `version` in `datapackage.json`) in which the
key has a row of the cube, oldest first, and one array for each
counter of the cube, such as

```json
{"dates": ["2026-12-30", "2027-01-06"], "dump_features": [1203, 1210], "same": [801, 806], ...}
```

The counters mean what the [cube's](METRICS_CUBE.md#counters) mean. A
release that is in `index.json` but not in a series counts 0 for every
counter of that series. A counter that a release's cube doesn't have
yet, since it was added later, is `null` in that release.

As in the cube, a feature counts once in the series without a Wikidata
ID, and once more for each of its brand, operator and network Wikidata
IDs. So the series by country, class and spider add up to the world,
but the series by Wikidata ID don't.

## `index.json`

Always the first entry. An object with:

- `counters` — the names of the counters, in the cube's order.
- `releases` — every release in the history, oldest first, with its
  `date`, `atp_run` (the day the AllThePlaces run started), `planet`
  (the day of the planet's replication timestamp) and
  `pipeline_version`. The dashboard marks releases where the pipeline
  version changed, since code changes move the numbers as much as
  OpenStreetMap does.
- `world` — the series of all features.
- `countries` — a series for every country, by ISO 3166-1 alpha-2
  code, such as `CH`; `""` for the features without a country.
- `classes` — a series for every class, such as `food`; `""` for the
  features without a class.
- `regions` — the countries in the history, by region: UN M49 codes,
  such as `"419": ["AR", "BR", ...]` for Latin America and the
  Caribbean. The regions are Africa (`002`), Oceania (`009`), Northern
  America (`021`), Asia (`142`), Europe (`150`) and `419`, and every
  country is in one, as in
  [Unicode CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/territory_containment_un_m_49.html).
  For the series of a region, add up those of its countries; for a
  region of a spider or Wikidata ID, filter its slice by them.
- `files` — where `spider.json`, `wikidata.json`, `country/<CC>.json`
  and `region/<M49>.json` are, each as an `offset` and `length`.

## `spider.json` and `wikidata.json`

The directories, for list pages, sorting and sparklines, fetched only
when someone opens those views. Each maps a key (a spider, such as
`denner_ch`, or a Wikidata ID, such as `Q680727`) to:

- `offset`, `length` — where the key's slice is.
- `name` — a name to show for the key, where this run has one, as in
  `edits-by-key.zip`'s index.
- `latest` — the key's latest release: its `date`, and the headline
  counters `dump_features`, `rows`, `same`, `located_in` and
  `missing_in_osm`. For a spider, these are its totals; for a Wikidata
  ID, the features with that ID. A key that is gone from the latest
  release has an older `date`.
- `sparkline` — `rows`, `same` and `located_in` over the last 13
  releases of `releases` (fewer if the history is shorter), with 0
  where the key has no row.

## `spider/<spider>.json` and `wikidata/<Q-ID>.json`

The key's whole slice of the cubes: an object with `series`, a list of
series, one for each combination of the other dimensions that has a
row in some release, so that the browser can filter and sum by any mix
of them. Each series has the other dimensions too, `null` where the
cube has none:

- for a spider: `country`, `class` and `wikidata`. The series with a
  `null` `wikidata` add up to the spider's totals; the others come on
  top.
- for a Wikidata ID: `country`, `class` and `spider`.

The dimensions are strongly correlated, so slices are small: in the
first release with a cube (2026-12-30), a spider had 9 combinations
of country and Wikidata ID on average, and 895 at most
(`marriott_hotels`).

## `country/<CC>.json`

For every country, not a full slice (the US alone has about 4,100
rows in the cube), but an object with:

- `classes` — the country's series by class, `""` for none.
- `spiders` — for each spider with features in the country, its
  `latest` numbers there, as in the directories, for a top list.
- `wikidata` — likewise for each Wikidata ID.

## `region/<M49>.json`

The same object as for a country, for every region in `regions`, such
as `region/419.json`: its series by class, and the `latest` numbers of
its spiders and Wikidata IDs, each summed over the region's countries.
`latest` is of the last release in which the key had features anywhere
in the region.
