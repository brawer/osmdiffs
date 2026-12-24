# `details.zip`

*The resource is called `details`.* For every row of
[`conflated.parquet`](CONFLATED_PARQUET.md), `details.zip` has what
the map of the suggested edits shows after a click on the place: the
OpenStreetMap and AllThePlaces tags, the match, the address, the
warnings, and the edit we suggest. Rows are packed into blocks of
neighbours, so that the map gets everything for a click, and often for
the next clicks nearby, with one HTTP range request.

Like the tiles, it is a visualization aid, not a data product: its
structure may change, or its production may stop, without notice. For
the data, read [`conflated.parquet`](CONFLATED_PARQUET.md) and
[`edits.parquet`](EDITS_PARQUET.md). For why the file looks the way
it does, see [the design note](../notes/2026-12-23-feature-details.md).

## Container

`details.zip` is an ordinary ZIP file, so `unzip -l details.zip` lists
it and `unzip -p details.zip 0000000000.jsonl` prints a block. It has
one entry per block, named after the `fid` of the block's first row in
ten digits, such as `0000123456.jsonl`, so the entries list in `fid`
order.

* Every entry is deflated (method 8).
* Every entry's sizes and CRC-32 are in the local header in front of
  its data; there are no data descriptors. So each entry stands alone,
  and a reader that knows where an entry's compressed data starts and
  how long it is can inflate it as raw deflate, without reading any
  ZIP structure. In a browser, that is
  `new Response(bytes).body.pipeThrough(new DecompressionStream('deflate-raw'))`.
* The file uses ZIP64, as it has more entries than plain ZIP can count
  (about 185,000 on a planet). Every reader of the last twenty years
  understands that.
* Every entry is dated with the release's timestamp, so that the same
  inputs give the same file.

The map doesn't read the central directory. The points of the detail
zooms of [`edits.pmtiles`](EDITS_TILES.md#details-after-a-click), and
the features of `edits-by-key.zip`, say where
their block's data starts and how long it is, in `detail_offset` and
`detail_length`
([#1322](https://github.com/brawer/osmdiffs/issues/1322)). Without
them, a reader finds a row in the last entry whose name isn't above the
row's `fid`.

## Blocks

Rows are packed in `fid` order. Since `conflated.parquet` is sorted
along a space-filling curve, rows next to each other in `fid` order
are mostly places next to each other on the ground.

* A block has at most 32 rows, and at most 64 KB of JSON, unless one
  group of rows alone is larger; that group gets a block of its own.
* The sources of an edit form a group that is never split across
  blocks; every other row is a group of its own.
* An edit goes with the row of its first source, the one with the
  lowest `fid`. Where the `fid`s of an edit's sources aren't
  consecutive, the sources after the first consecutive run are copied
  into the block of the first source, so that one block has the edit
  and all its sources. A copied row is also in its own block, at its
  own place in `fid` order; the copy has no `edit`.

So a reader may find a `fid` in two blocks, and the lines of a block
needn't be in `fid` order.

## Records

Each line of an entry is one JSON object, for one row of
`conflated.parquet`:

```json
{"fid": 123,
 "match": {"relation": "same", "rule": "brand_name", "distance_m": 12.3},
 "atp": {"spider": "shell", "spider_name": "Shell", "fetched": "2026-11-20", "source_uri": "https://…",
         "tags": {"brand": "Shell", "…": "…"},
         "address_line": {"text": "Bahnhofstr. 12", "unparsed": []}},
 "osm": {"type": "way", "id": 456, "version": 7, "tags": {"…": "…"},
         "shape": {"coordinates": [[[8.4780629, 47.1920018], "…"]], "type": "Polygon"}},
 "address": {"tags": {"addr:housenumber": "12", "addr:street": "Bahnhofstrasse"},
             "context": {"country": {"code": "CH", "near_border": false}}},
 "warnings": [{"code": "side_nearby", "params": ["way/123"]}],
 "edit": {"id": "134206c6c7938716", "action": "modify", "sources": [123, 124],
          "proposed": [{"key": "phone", "value": "+41 44 123 45 67", "approved": true, "reason": "missing_in_osm"}],
          "warnings": [{"code": "sources_disagree", "params": ["email"]}]}}
```

A row that led to no edit has `no_edit` instead of `edit`:

```json
{"fid": 124,
 "match": {"relation": "missing_in_osm"},
 "atp": {"…": "…"},
 "no_edit": {"code": "similar_nearby", "params": ["way/456"]}}
```

What a row doesn't have is left out: there is no `atp` for an
OpenStreetMap feature that may be gone, no `osm` for a place missing
in OpenStreetMap, no `address`, `warnings` or `edit` where there are
none, and no `no_edit` where there is an edit or no reason. Tag
maps, and all other objects, are written with sorted keys.
Readers must ignore fields they don't know, so that we can add some.

* **`fid`** is the row's number in `conflated.parquet`, counted from
  0. Like there, it only holds within one release.
* **`match`** is `match.relation`, `match.evidence.rule` and
  `match.evidence.distance_m` (rounded to decimeters) of
  `conflated.parquet`; see [Match](CONFLATED_PARQUET.md#match).
* **`atp`** is the AllThePlaces feature: `spider`, the spider that
  found it; `spider_name`, a name to show for the spider (see
  [Spider names](#spider-names)); `fetched`, the date the spider fetched it (UTC);
  `source_uri`, the URL that AllThePlaces read it from, often an API
  rather than a page for people; `tags`, its OSM-style tags; and
  `address_line`, the one-line address that AllThePlaces gave, if any,
  with `unparsed`, the parts we didn't understand, as run lengths of
  code points (see
  [One-line address](CONFLATED_PARQUET.md#one-line-address)). Two more
  fields are for rows that led to no edit, for a viewer to draw:
  - `position` — for a match, where AllThePlaces put the feature (the
    centroid of `atp_geometry`), as `[longitude, latitude]` in degrees
    rounded to 1e-7, if that is 5 m or more from the point on the
    OpenStreetMap feature where the map draws it. For an edit,
    [`edits.pmtiles`](EDITS_TILES.md#z1314-the-detail) has a line from
    there.
  - `likely_shift_deg` — for a place that OpenStreetMap lacks
    (`relation: "missing_in_osm"`), if its spider's positions look like
    Google Maps camera centers (by the rule in
    [`spider-stats.parquet`](SPIDER_STATS.md#google-maps-camera-centers))
    and the spider has a `google_camera_coords_offset_deg`: how many
    degrees of longitude to **add** to the AllThePlaces position to get
    where the place likely is, rounded to seven decimals, about
    `0.0022`. It is the negative of the spider's offset, which is
    AllThePlaces minus OpenStreetMap. Unlike a corrected position (the
    warning `position_corrected`), it is only a guess, so that a viewer
    can warn that the place is likely 120–300 m east. In the 2026-12-09
    release, 68 spiders met the rule, with 13,047 places missing from
    OpenStreetMap.
* **`osm`** is the OpenStreetMap feature (for `located_in`, the host):
  `type`, `id`, `version` and `tags` as of the planet the pipeline
  read. Before uploading an edit, check that `version` is unchanged.
  `shape` is the outline of a way or relation as a GeoJSON geometry,
  simplified so that no point moves more than 0.5 m, with coordinates
  rounded to 1e-7 degrees (about 1 cm). It is left out for nodes, and
  where it would take more than 2 KB of JSON (about 1.3% of the ways
  and relations); fetch those from the OpenStreetMap API.
* **`address`** is `address` of `conflated.parquet`: `tags`, the
  `addr:*` tags to write, and `context`, what was looked up at the
  place, such as its country and state, without null fields. See
  [Address](CONFLATED_PARQUET.md#address).
* **`warnings`** are those of the row in `conflated.parquet`; see
  [Warnings](CONFLATED_PARQUET.md#warnings).
* **`edit`** is the edit of [`edits.parquet`](EDITS_PARQUET.md) whose
  first source is this row: its `id`, `action`, `sources` (the `fid`s
  of all its sources, which are all in this block), `proposed`, its
  `changes` without `old` (which is in `osm.tags`) and `atp` (which is
  in `atp.tags`): for each, `key`, `value` (the new value, or null to
  remove the tag), `approved` (false for a difference the mapper must
  settle) and `reason` (see [Reasons](EDITS_PARQUET.md#reasons)),
  sorted by key; and `warnings`, the edit's own, such as
  `sources_disagree`, if it has any (see
  [Warnings](EDITS_PARQUET.md#warnings)).

* **`no_edit`** says why the row led to no edit, in the shape of a
  warning: a `code` and `params`, so that a reader can word it in its
  own language. `params` is empty except for `similar_nearby`, where
  it names the OpenStreetMap features that made us take the place for
  one OpenStreetMap already has, such as `["way/123", "node/456"]`,
  nearest first: the nearest one of an agreeing kind, if it is close
  enough (50 m, or 100 m for large sites), and the nearest one whose
  name shares a distinctive word (see
  `match.evidence.similar_osm` in [`conflated.parquet`](CONFLATED_PARQUET.md)). Only rows with an AllThePlaces
  side have it: a match (`same` or `located_in`) whose OpenStreetMap
  feature got no modify, and a place that OpenStreetMap lacks that
  became no create. A deletion candidate has none yet; once the edits
  step suggests deleting some, it may say why the others got no
  `delete`. The codes:
  - `no_change` — matched, and the rules found nothing to change:
    OpenStreetMap already agrees, or the differences are ones we
    don't suggest edits for.
  - `unhealthy_spider` — the spider looked broken this week, so the
    edits step left out all its features.
  - `charging_station` — charge points get no edits yet.
  - `no_kind` — unmatched, and of no kind of place that we know.
  - `no_position` — unmatched, without a position.
  - for an unmatched feature that the create rules left out, the
    rule, as counted in [`spider-stats.parquet`](SPIDER_STATS.md):
    `kind` (a kind we don't create, such as post boxes),
    `similar_nearby`, `spider_position`, `spider_country_position`,
    `shared_position`, `twin`, `moved`, `matched_site`, `host_far`,
    `coarse_position`, `incomplete` or `unnamed`.

  It is not a warning: warnings say what to check
  before taking a row's data into OpenStreetMap, and there is nothing
  to check about a row we suggest nothing for.

## Spider names

`atp.spider_name` is a name to show for the spider, as the map does
in the panel after a click on a place without a brand: for example
`OpenTransportData.swiss` instead of `opentransportdata_swiss`. It
is either a string or an object:

```json
"spider_name": "OpenTransportData.swiss"
"spider_name": {"de": "Stadt Zürich", "en": "City of Zurich"}
```

* **A string** is the only name, for readers of any language.
* **An object** has one name per language, keyed by
  [BCP 47](https://www.rfc-editor.org/info/bcp47) language tag, with
  sorted keys. A reader takes the best match for its user's
  languages, else `en`, else the first by key.
* A spider without a name has no `spider_name`; readers show
  `spider` instead.

The names come from [`spider-stats.parquet`](SPIDER_STATS.md):

1. `attribution:name` of the spider's dataset attributes, whom
   AllThePlaces asks its users to credit for the data, as a string;
2. otherwise, every `attribution:name:*` whose suffix is a language
   tag, such as `attribution:name:de` and `attribution:name:en`, as
   an object;
3. otherwise, if every feature of the spider refers to the same
   single brand, operator or network Wikidata ID, that ID's name, as
   a string, such as `Denner` for `denner_ch`.

Values that read as a credit line rather than a name, such as
`Contains public sector information licensed under ...`, are passed
over. The `name` of a spider in the index of
[`edits-by-key.zip`](EDITS_TILES.md) is the same name, always as a
string: the English one, or else the first by language tag.
