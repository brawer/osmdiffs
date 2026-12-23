# `conflated.pmtiles`

*Looking to download this file rather than read about its format? See
[downloading the current output](README.md#downloading-the-current-output).*

Visualizes [`conflated.parquet`](CONFLATED_PARQUET.md) itself — every
[AllThePlaces](https://alltheplaces.xyz/) feature, matched to
[OpenStreetMap](https://www.openstreetmap.org/) or not, and the
OpenStreetMap features that may be gone — so the
*matching* step can be reviewed on its own.
It's a [PMTiles](https://protomaps.com/docs/pmtiles) archive, built with
[Tippecanoe](https://github.com/felt/tippecanoe) — see [`pmtiles.io`](https://pmtiles.io) for how to
open one in a browser, no server required.

⚠️ **This file is for visualization only** — a debugging aid for
reviewing matching/conflation, not a data product. Its structure may
change at any time, or we may stop producing it altogether, without
notice. If you need something stable to build on, use
[`conflated.parquet`](CONFLATED_PARQUET.md) instead.

## Layers

Three layers, split by whether `conflate()` found an OpenStreetMap match:

- **`matched`** — every `conflated.parquet` row whose
  [`match.relation`](CONFLATED_PARQUET.md#match) is `same`.
- **`unmatched`** — every other row with an AllThePlaces side. That
  includes `located_in` rows, such as a pharmacy inside a
  supermarket: the store is missing in OpenStreetMap, and its `osm`
  side is only the host it is in.
- **`deletion_candidate`** — every row without an AllThePlaces side:
  an OpenStreetMap feature that nothing in AllThePlaces matched, but
  that may be gone, such as a shop of a brand that AllThePlaces covers
  well nearby. These have not been checked by hand, so treat them as
  leads for review, not as closures.

Every feature carries `relation`, the row's `match.relation`, so a
style can tell `missing_in_osm` from `located_in`. Features in
`deletion_candidate` also carry `rule`, the row's
[`match.evidence.rule`](CONFLATED_PARQUET.md#match), which says why it
was flagged: `wikidata` or `name` for a brand, network or operator
that AllThePlaces has in the same country, `swiss_transit_id` for a
Swiss stop whose ID the register doesn't know, and
`swiss_transit_stop` for a Swiss stop without IDs, far from any in the
register.

A third layer, **`spider_cells`** (z0–8), summarizes where each
spider's features are; see [below](#spider_cells-z08).

Each is built as two PMTiles archives — a coarse **overview** (z0–12)
and a fine **detail** (z13–14) — merged with `tile-join`, so what a
row looks like depends on how far you're zoomed in (see below). A
feature's coordinates are rounded to 1e-7 degrees (about 1 cm at the
equator) before being written out, so raw source-data precision noise doesn't inflate the file.

## The two zoom ranges

### z0–12: the overview

**One deliberately minimal feature per row — no tags, no `fid`.** At z0
a single tile has to hold the entire planet, and every per-feature byte
counts. Tags push the tile so far past tippecanoe's size limit that
`--drop-densest-as-needed` throws away all but a few hundred features
worldwide; even a per-feature `fid` (unique, so it defeats the vector
tile's columnar value dedup) costs ~20× the low-zoom density (measured
against a full planet: full tags → ~370 features visible at z0; `+fid`
→ ~7k; overview as it stands → ~40k, a workable world map).

Geometry is `osm_geometry` (the matched OpenStreetMap shape — point,
line, or polygon) for `matched` and `deletion_candidate` rows,
`atp_geometry` for `unmatched`. Properties: `spider` (not on
`deletion_candidate`, which has no AllThePlaces side), `relation`,
`importance`, `rule` (`deletion_candidate` only), and — rows with an
OpenStreetMap feature only — `osm:type` / `osm:id`, which for a
`located_in` row is the host.

Coarse zooms show the most important rows, by their
[`importance`](CONFLATED_PARQUET.md#importance): the top 1% at z0
(`importance >= 0.99`), 4% at z1 (`>= 0.96`), 16% at z2 (`>= 0.84`),
64% at z3 (`>= 0.36`), and every row from z4 on. Each zoom shows four
times as many as the one before, since a tile splits into four, so a
tile holds about as many features at every zoom. Where a tile would
still be too large, tippecanoe's `--drop-densest-as-needed` thins it
out further. To see a row's tags, click through to the detail layer
(below): `matched` and `deletion_candidate` rows join on
`osm:type`+`osm:id`, `unmatched` rows on nearest `part: "atp"` feature
of the same `spider`.

### z13–14: the detail

**Features with their tags**, where a tile covers a few km. AllThePlaces
features carry their full `atp:*` tag set. OpenStreetMap features carry
only `osm:type`, `osm:id`, `osm:version`, `osm:name` and the keys that
say what kind of place they are (see [Properties](#properties)); a
viewer fetches their other tags from the OpenStreetMap API when someone
clicks one ([#1026](https://github.com/brawer/osmdiffs/issues/1026)).
AllThePlaces has no such API, so its tags stay. Every zoom from z13 to z14 shows every feature:
there is no random dot-dropping (`-r 1`), and only
`--drop-densest-as-needed` would thin out a tile that gets too large.
For the 2026-11-02 planet, the largest z13 tile then comes to about
240 KB gzipped (estimated in #916), well below tippecanoe's 500 KB limit.
The archive stops at z14: deeper zooms would only repeat the same
features in smaller tiles, and a z14 tile still resolves positions to
under a meter, so map clients such as MapLibre overzoom it instead
(see [the note](../notes/2026-11-15-detail-max-zoom.md)).

- A **`matched`** row yields up to three features:
  - the AllThePlaces point (`part: "atp"`),
  - the OpenStreetMap shape (`part: "osm"`),
  - a connector line between their centroids (`part: "link"`) —
    *unless* that offset is under 5 meters (too close to draw a
    meaningful line; see `MIN_CONNECTOR_LENGTH_METERS` in
    [`src/pipeline/conflated_tiles.rs`](../../src/pipeline/conflated_tiles.rs)
    for the exact, documented threshold).
- A **`located_in`** row, in the `unmatched` layer, yields the same
  three, except that the OpenStreetMap shape is the host
  (`part: "host"`). The link then shows a mapper which store to add
  the feature in.
- Any other **`unmatched`** row yields one feature: its AllThePlaces point
  (`part: "atp"`), with the full `atp:*` tag set. `conflated.parquet`
  carries no stable id for the ATP side, so a viewer that clicked the
  (id-less) overview feature finds this one by taking the nearest
  `part: "atp"` feature of the same `spider` to the click.
- A **`deletion_candidate`** row yields one feature: its OpenStreetMap
  shape (`part: "osm"`), with the few `osm:*` tags above, `rule`, and —
  for the `wikidata` and `name` rules — `local_share`.

The matched split into separate `atp`/`osm`/`link` features exists
because a single Mapbox Vector Tile feature can only be one geometry
type — "ATP point ∪ OSM shape ∪ connector line" can't be one feature —
and because showing the connector at low zoom turned out to be actively
harmful: tippecanoe's automatic zoom selection never terminates for a
connector line whose ends are nearly coincident (a *good* match), since
such a line never spatially separates from its own endpoint no matter
how far you zoom in. Bounding the detail pass to a fixed zoom range
side-steps that entirely — see
[`docs/notes/2026-08-27-connector-line-zoom-runaway.md`](../notes/2026-08-27-connector-line-zoom-runaway.md)
for the full investigation.

### `spider_cells` (z0–8)

The overview is thinned out at coarse zooms, the same way for all
spiders, so a map filtered to one spider (with a filter on `spider`)
shows only a few of its features there. `spider_cells` is for such a
map. At zoom `z`, it has one point per spider in each cell of a grid
of tiles at zoom `z + 3`, so at most 64 points of one spider in a tile.
The point lies at the centroid of the spider's AllThePlaces features
in the cell, not at the middle of the cell, so the points don't line
up on a grid, and a spider whose features are shifted shows shifted.

Properties:

- `spider` — the spider.
- `n` — the spider's features in the cell: rows of `conflated.parquet`
  with an AllThePlaces side.
- `same`, `missing_in_osm`, `located_in` — how many of them have each
  `match.relation`. Together with `n`, enough to size a point and
  colour it by its mix.
- `z` — the zoom level the point is for. Each point is in the tiles of
  that zoom only.

This layer is built in its own tippecanoe pass that never drops a
feature, and joined to the other two. It stops at z8 because that is
the highest zoom at which `--drop-densest-as-needed` still thins out
the overview somewhere; from z9 on, the overview has every feature.
On the 2026-11-02 planet, the layer has 11,406 points at z0 and 1.2
million at z8. It adds about 155 KB to the z0 tile (245 KB → 400 KB)
and 30 MB to the archive. The largest joined tile is 634 KB, at z4,
which is over tippecanoe's usual 500 KB limit, so `tile-join` runs
with `--no-tile-size-limit`.

## Properties

- `fid` — the row's ordinal in `conflated.parquet` for this pipeline
  run. On **z13–14 detail features only** (not the overview — see
  above), where it groups a matched row's up-to-three features and
  cross-references `conflated.parquet`. Stable within a run only (both
  archives are always rebuilt together); not a cross-run identifier.
- `spider` — which AllThePlaces spider produced this feature (its
  `atp.fetched.spider` in `conflated.parquet`). On every feature except
  those in `deletion_candidate`, which have no AllThePlaces side.
- `rule` — the row's `match.evidence.rule`: why a feature in
  `deletion_candidate` was flagged. In that layer only, on both
  overview and detail features.
- `local_share` — the row's `match.evidence.local_share`, rounded to
  two decimals: for a deletion candidate by brand, the share of
  OpenStreetMap features of that brand nearby that AllThePlaces
  matched. On z13–14 `deletion_candidate` features only, and only for
  the `wikidata` and `name` rules.
- `position` — the row's `match.evidence.position`: how the
  AllThePlaces position was corrected before matching, today only
  `"google_camera_coords"`. On z13–14 `part: "atp"` features only, and
  only for rows whose position was corrected.
- `position_shift_deg` — the row's `match.evidence.position_shift_deg`,
  rounded to seven decimals (about 1 cm): how many degrees of longitude
  the AllThePlaces point was moved east. Present exactly when
  `position` is.
- `matched` (`true` | `false`) — overview features only; the detail
  layer conveys the same thing through its layer name and `part`.
- `importance` — the row's `importance` from `conflated.parquet`,
  rounded to two decimals. Overview features only.
- `osm:type`, `osm:id` — the matched OpenStreetMap object. On the
  `matched` and `deletion_candidate` overview features (where they
  double as the join key to the detail layer) and the z13–14
  `osm`/`host` detail features.
- `osm:version` — the version of that OpenStreetMap object the run was
  built from (`osm.modified.version` in `conflated.parquet`). On the
  z13–14 `osm`/`host` and `deletion_candidate` detail features,
  not on the overview, where it would cost the z0 tile another value
  per feature. A viewer can fetch the object from the OpenStreetMap
  API by type and id, and compare versions to tell whether it was
  edited since.
- `osm:name`, and `osm:<key>` for every key in `osm.tags` that says
  what kind of place the feature is, such as `osm:shop` or
  `osm:amenity` (the primary keys of the OpenStreetMap wiki's
  [Map features](https://wiki.openstreetmap.org/wiki/Map_features),
  plus `club`, `police` and `advertising`; see `is_kind_key` in
  [`src/matchers/mod.rs`](../../src/matchers/mod.rs)) — z13–14
  `osm`/`host` and `deletion_candidate` detail features only, enough
  to label and style them. Other OpenStreetMap tags are not in the
  archive.
- `atp:<tag>` for every tag in `atp.tags`, as we would write it to
  OpenStreetMap (see [below](#atp-tags-ready-for-openstreetmap)) —
  z13–14 `atp` detail features only.
- `warnings` — what couldn't be made ready for OpenStreetMap in the
  `atp:*` tags (see [below](#atp-tags-ready-for-openstreetmap)),
  followed by the row's `warnings` in `conflated.parquet`, as a JSON
  string: an array of objects with `code` and `params`, such as
  `[{"code": "side_nearby", "params": ["way/123", "way/456"]}]`. See
  [Warnings](CONFLATED_PARQUET.md#warnings) for the codes. On z13–14
  `part: "atp"` features only, and only where there is any.
- `part` (`"atp"` | `"osm"` | `"link"`) — z13–14 detail features only,
  identifying which of the (up to) three a given feature is.

The `link` feature carries no tags, only `fid`, `spider`, `relation`
and `part`; `fid` ties it to its two ends. The `atp`/`osm` detail
features carry only their own side's tags (no `osm:*` on the `atp`
feature or vice versa), so a tile inspector shows unambiguously which
end of a pair you're looking at.

## AllThePlaces tags, ready for OpenStreetMap

The `atp:*` tags of a `part: "atp"` feature are the tags we would
write to OpenStreetMap, as if the spider had given them that way
([#1175](https://github.com/brawer/osmdiffs/issues/1175)). An editor
can then compare them with OpenStreetMap's tags as plain strings: a
value that differs only in notation shows as the same.
[`conflated.parquet`](CONFLATED_PARQUET.md) keeps the raw tags,
except for the one-line address, which is in its `atp.address_line`;
only the tiles change. Where the row has no `address` tags, the line
is among the `atp:*` tags, as `atp:addr:full` (or as
`atp:addr:street_address` if AllThePlaces also gave an `addr:full`).

- **Addresses.** Where the row has an
  [`address`](CONFLATED_PARQUET.md#address), its `addr:street` (the
  street's name in OpenStreetMap) and `addr:housenumber` replace
  AllThePlaces' `addr:street`, `addr:housenumber`,
  `addr:street_address` and `addr:full`, and its `addr:city` (as
  OpenStreetMap spells the city around the feature) replaces
  AllThePlaces' `addr:city`. Its `addr:unit`, `addr:building`,
  `addr:floor` and `addr:postcode`, found in the one-line address, are
  added unless AllThePlaces gives its own. `addr:country` and the
  other parts stay as they are.
  Where there is no `address` (no unique street nearby, a street
  corner, no house number), the address stays as AllThePlaces gives it.
- **`addr:unit`** without its unit word, as the `address` column
  writes a unit it found in a one-line address: `Suite 100` gives
  `100`, `Shop No. 7 & 8` and `#5 & 6` give `7;8` and `5;6`. A value
  with more than unit numbers, such as `Level 2`, `rak. 3 B-porras` or
  `Building 2 Suite 300`, stays as it is, and the feature gets the
  warning `unparsed_unit`, so that an editor looks before taking it.
- **Phone and fax numbers** (`phone`, `fax`, `contact:phone`,
  `contact:fax`) in international format, grouped as is usual in the
  country, such as `+49 30 45081234`. A number that doesn't parse
  stays as it is, and the feature gets the warning `invalid_phone` or
  `phone_without_country`.
- **`opening_hours` and `collection_times`** in the notation the edits
  write, such as `Mo-Fr 08:00-18:00` for
  `Mo 08:00-18:00; Tu-Fr 08:00-18:00`. A value that doesn't parse
  stays as it is.
- Every value is trimmed, and empty ones are left out.

Each value is cleaned by the same function that writes the `new` of a
change in [`edits.parquet`](EDITS_PARQUET.md), so whenever the edits
suggest AllThePlaces' value for a key, `new` equals the `atp:` value
byte for byte. Values that the edits never suggest, such as
placeholder numbers, values that places far apart share, or a brand's
home page, are cleaned like any other; whether a value is suggested
is up to the edits. Websites and email addresses stay as AllThePlaces
gives them, as in the edits. See
[`src/pipeline/edits/osm_ready.rs`](../../src/pipeline/edits/osm_ready.rs).

For example, AllThePlaces gives:

```text
addr:street_address=Müllerstr. 10
addr:postcode=13353
addr:city=Berlin
addr:country=DE
phone=+49 30 4508 1234
```

The nearest street named like that within 1 km is the OpenStreetMap
way with `name=Müllerstraße`, so `address` is `{"addr:street":
"Müllerstraße", "addr:housenumber": "10"}`. The `part: "atp"` feature
then carries:

```text
atp:addr:street=Müllerstraße
atp:addr:housenumber=10
atp:addr:postcode=13353
atp:addr:city=Berlin
atp:addr:country=DE
atp:phone=+49 30 45081234
```

If the matched OpenStreetMap element has `addr:street=Müllerstraße`
and `addr:housenumber=10`, both lines are the same. If it has
`addr:street=Muellerstrasse`, they differ, and an editor can offer
`Müllerstraße`. Addresses are not suggested as `changes` in
`edits.parquet` yet.
