# Feature details for the map

OSMDiffs compares OpenStreetMap (OSM) with AllThePlaces (ATP), a
project that collects store locations from the websites of chains and
brands. Where the two differ, the pipeline suggests edits to OSM.
A web app, [osmdiffs-app](https://github.com/brawer/osmdiffs-app),
shows the edits on a map. A mapper clicks a place, sees what OSM and
ATP each say about it, settles the differences, and uploads the edit
to OSM.

After a click, the app shows the place's OSM tags, its ATP tags, the
edit we suggest, any warnings for the mapper, and the address with
its context (such as country and state) and the parts we couldn't
parse. More will follow. This note proposes one file for all of that,
`details.zip`, and explains its design. It replaces the lookup file
proposed in [#1292](https://github.com/brawer/osmdiffs/issues/1292).
Once the app uses it, we can stop publishing `conflated.pmtiles`
([#1115](https://github.com/brawer/osmdiffs/issues/1115)).

## Background

The files this note refers to:

* **`conflated.parquet`** has one row for each ATP place we matched to
  OSM, or found missing there, and for each OSM place that may be
  gone. A row's number in the file is its `fid`. See
  [`CONFLATED_PARQUET.md`](../outputs/CONFLATED_PARQUET.md).
* **`edits.pmtiles`** is the map the app draws: one point per suggested
  edit, and one per place without an edit, cut into
  [vector tiles](https://github.com/mapbox/vector-tile-spec) and
  packed into a [PMTiles](https://docs.protomaps.com/pmtiles/)
  archive. The browser fetches the tiles it needs with HTTP range
  requests, which ask for a byte range of a file. We write z14 for
  zoom level 14, and so on. At z13 and z14, the detail zooms, a point
  carries everything the app needs for its edit. See
  [`EDITS_TILES.md`](../outputs/EDITS_TILES.md).
* **`conflated.pmtiles`** has every row of `conflated.parquet` as
  vector tiles. Today, the app uses it only to look up all ATP tags of
  a clicked place. For that, it downloads a whole z14 tile, and up to
  eight neighbouring ones if the place isn't in the first.

## Goals

* **Little egress.** We serve the files from
  [bunny.net](https://bunny.net/pricing/cdn/), which charges for the
  bytes it sends to browsers, called egress (0.01 EUR per GB in Europe and North America, three
  to six times that elsewhere), but nothing per request.
* **Little latency.** A click should take one request at most. People
  often click places near each other, so one request should also
  bring what nearby places need.

All numbers below come from the release of 2026-12-09, with 5.93
million rows in `conflated.parquet`. Sizes are compressed with
deflate, the method of ZIP and gzip, unless we say otherwise. That
release has no `warnings` and no `address.context` yet. Warnings are
rare, so they should add little. The address context will grow by the
city, the postcode and the neighbourhood, some with localized names.
But places next to each other mostly share all of these, so once the
rows are grouped by position (see below), deflate stores a block's
context about once, and it should add little too.

## Where the bytes go

Clicks are cheap, whatever format we pick for them. We simulated 1,000
sessions of ten clicks each, where every click picks one of the 30
places nearest to the one before. In every layout we tried, a session
cost 9 to 30 KB (see below). At 0.01 EUR per GB, that is a few
millionths of a euro.

Panning the map costs far more. We sampled 400 z14 tiles of
`edits.pmtiles` at random rows of `conflated.parquet`, so busy areas
were sampled more often, as people look there more. A tile was 6.0 KB
on average. Of that, 34% were the properties `changes`, `sources` and
`warnings`, which the app needs only after a click, yet every pan
downloads them. Moving them into `details.zip` saves more than any
choice about the click file itself.

So we can pick the click file's layout for latency, as long as each
request stays small.

## Blocks of neighbours

`conflated.parquet` is sorted along a
[Hilbert curve](https://en.wikipedia.org/wiki/Hilbert_curve), a line
that winds through the map so that places close on the line are
close on the ground. Consecutive rows are a median of 115 m apart
(75th percentile: 381 m). So a block of consecutive rows is a block of
neighbours. That helps twice:

* After one click, a click on a nearby place often finds its row in a
  block the app already has.
* Neighbours compress better together, because nearby places tend to
  share brands, streets and tag values:

| 32 rows of JSON | Bytes per row |
| --- | ---: |
| uncompressed | 861 |
| each row compressed alone | 461 |
| 32 random rows together | 272 |
| 32 consecutive rows together | 153 |

We tried several block sizes, and compared them with blocks of one
map tile each. Each row became one record with the ATP tags, the OSM
tags, the match and the address (see [Records](#records)). The table
gives what the first click of a session downloads, and how many
requests and kilobytes a session of ten clicks takes:

| Blocks of | First click | Requests per session | KB per session |
| --- | ---: | ---: | ---: |
| 16 rows | 2.9 KB | 4.0 | 12 |
| **32 rows** | **5.0 KB** | **3.0** | **15** |
| 64 rows | 8.6 KB | 2.3 | 20 |
| z14 tiles | 10.0 KB | 2.8 | 18 |
| z16 tiles | 2.2 KB | 5.1 | 9 |

We take blocks of about 32 rows. Map tiles do no better. A z14 tile
is large where places are dense, which is where most clicks happen. A
z16 tile is small, but a session needs more of them.

These records lacked some of what [Records](#records) plans: the
edit, and the OSM shape. With both, blocks of 32 rows grow by a fifth:

| Record | Mean block | First click | KB per session | All blocks |
| --- | ---: | ---: | ---: | ---: |
| as in the table above | 4.9 KB | 5.0 KB | 15 | 0.91 GB |
| with the edit | 5.6 KB | 5.6 KB | 17 | 1.04 GB |
| with the edit and the shape | 5.9 KB | 6.0 KB | 18 | 1.09 GB |

The comparisons in the rest of this note were made on the smaller
records; their outcome doesn't change.

## One request per click

In the design that #1292 proposed, the app would have found a block
through an array of offsets: one range request for the block's
offset, then one for the block. For blocks of 32 rows, that array
would have been 1.5 MB, too large to load when the app starts, so
every click would have taken two requests.

Instead, each point at the detail zooms of `edits.pmtiles` gets two
properties:

* `detail_offset`: where its block's compressed bytes start in
  `details.zip`;
* `detail_length`: how many bytes they are.

A click then takes one range request, with nothing to fetch first.

We could also pack both into one number, such as
`offset × 2²⁰ + length`, but two properties are clearer, and cost
little more. A vector tile keeps a table of each layer's distinct
values, and a feature refers to each of its properties by two small
numbers: the index of the key and the index of the value. Points of
the same block share their offset and length, so the table holds them
once per block either way. What a second property adds is the two
index numbers on every point, about 2 bytes before compression. As
neighbouring points repeat the same indices, gzip shrinks that
further. For a z14 tile with around 50 edits, that is a few dozen
bytes on 4 to 6 KB, under 1%.

As the tiles point to the blocks, blocks needn't all have the same
number of rows. An edit can have several sources, such as two car
brands sold by one dealership, or an ATM feed and the store that hosts
the ATM. To bring all of them in one request, the writer packs rows
in groups: the sources of one edit form a group, and every other row
is a group of its own. A group is never split. The writer closes a
block when it has 32 rows, or when the next group would take it
past 64 KB of uncompressed JSON. A group that alone exceeds the cap
gets a block of its own.

The cap bounds what a single click can cost. With the full records
(and the limit on shapes in [Records](#records)), blocks of 32 rows
had a median of 36 KB of JSON, 54 KB at the 99th percentile, and
108 KB at most. A cap of 64 KB, about 11 KB deflated, splits only 421
of the 185,000 blocks, so it hardly changes the measurements above. A
cap of 48 KB would split 5,669 blocks, and one of 32 KB most of them.

The cap works because groups are small. Of the 2.04 million edits of
2026-12-09, 195,000 have more than one source, at most 23. No row is
a source of more than one edit, and the largest group has 25 KB of
JSON. The largest single row has 37 KB. So no group comes near the
cap.

The group must be an edit's sources, not all rows for one OSM
element. Many shops in a mall are each `located_in` the mall, and
have an edit of their own; one mall had 111 rows, with 120 KB of
JSON.

One wrinkle: for 39,000 edits, 20% of those with several sources, the
sources aren't next to each other in `fid` order. In the worst case,
they are 820,000 rows apart. This is because `conflated.parquet`
sorts a row by its ATP position, and by the position of its OSM
element only where the row has no ATP side.
[#1317](https://github.com/brawer/osmdiffs/issues/1317) proposes the
other way round: the OSM element's position first, and the ATP
position only where there is no OSM element. In a simulation, 98% of
the edits with several sources then had consecutive `fid`s, and the
rest were at most 103 rows apart. The writer copies the rows of
those few edits into the block of the edit's first source.

## Alternatives considered

* **PMTiles with custom payloads.** PMTiles can hold
  any bytes per tile, and the app already reads it. But to find a
  tile, a reader needs the archive's directory. At z16 there would be
  1.87 million tiles, listed in about 450 directory parts of some 16
  KB each. The first click in a new area would fetch the archive
  header, a directory part and the tile: three requests, where the
  directory weighs more than the data. The app would also have to work
  out the tile from the clicked point, whose position the vector tile
  has rounded; near tile edges, that can give the wrong tile.
* **[FlatGeobuf](https://flatgeobuf.org/)** stores features
  uncompressed, and finds them by walking a spatial index, one request
  per level.
* **GeoParquet** with small row groups, so that a reader fetches
  little per click: the file's footer grows with every group. While
  writing up #1292, we measured 236 KB for the 41 groups of
  `edits.parquet`, about 6 KB per group, so a footer for groups of 32
  rows would be about 1 GB.
* **SQLite over HTTP** reads one database page per request.

## The container

`details.zip` is an ordinary ZIP file with one entry per block. Each
entry is named after the first `fid` of its block, in ten digits, such
as `0000123456.jsonl`. So the entries list in `fid` order, and to find
a row, take the last entry whose name isn't above the row's `fid`.
Anyone can look into the file with `unzip`.

The app never reads the ZIP structures. `detail_offset` points past
the entry's header, right at the compressed data, which the browser
inflates with `DecompressionStream('deflate-raw')`. The writer must:

* use ZIP64, since the file has about 185,000 entries, more than plain
  ZIP's limit of 65,535;
* write each entry's sizes into the header in front of it, not into a
  data descriptor after it, so that every entry stands alone;
* compute the CRC-32 checksum that ZIP requires; the app ignores it.

The headers and the central directory add about 20 MB, some 2% of the
file. No click downloads them.

### Compression

Entries are deflated, ZIP's usual method. Every browser can inflate
that without extra code. We measured alternatives on the same blocks
of 32 rows:

| Encoding | Mean block |
| --- | ---: |
| JSON, deflate | 5.00 KB |
| JSON, zstd level 19 | 4.80 KB |
| JSON, zstd with a 32 KB trained dictionary | 3.73 KB |
| JSON, zstd with a 110 KB trained dictionary | 3.33 KB |
| JSON, brotli level 11 | 4.31 KB |
| JSON, brotli level 9 | 4.71 KB |
| string table and numeric references, deflate | 5.75 KB |
| JSON, tags shared by OSM and ATP first, deflate | 4.99 KB |
| JSON, one merged tag map, deflate | 5.16 KB |

**Zstd** helps only with a dictionary, and then by a third. But no
browser's `DecompressionStream` reads zstd, so the app would need its
own decoder and the dictionary (40 KB deflated, for the larger one),
to save about 5 KB per session. That pays off only if browsers keep
both cached for many sessions, which means keeping the dictionary
unchanged across releases. If it ever does pay off, a ZIP entry
already says how it is compressed (method 93 is zstd), so the file
needs no format flag of its own.

**Brotli** at its highest level makes our blocks 14% smaller than
deflate (4.31 KB instead of 5.00 KB), mostly thanks to the dictionary
of common web strings built into every brotli decoder. Firefox and
Safari can already read brotli with `DecompressionStream`, but Chrome
can't yet; see [Chromium issue
463397980](https://issues.chromium.org/issues/463397980). Once it
can, brotli would need no extra code in the app. ZIP has no
registered method number for brotli, though, so the file would then
have to say elsewhere how its entries are compressed, for instance in
`datapackage.json`.

**A string table**, as in vector tiles or OSM's PBF format, lists each
distinct string once and refers to it by number. It does worse
here: deflate already replaces a repeated string by a short reference,
and the table separates each key from its value, which breaks pairs
like `"amenity":"cafe"` that repeat as a whole.

**Tags shared by OSM and ATP first.** When a place has both, 34% of
its ATP tags have the same key and value in OSM. Writing these first,
in the same order on both sides, should give deflate one long match
instead of several short ones. It doesn't help: with sorted keys, the
shared tags already come in the same order, and moving them to the
front breaks the sorted runs that neighbouring rows have in common.
A single map with both values where they differ is worse still.

So we write JSON with tag maps in sorted key order, and deflate it.
Sorted keys make the output deterministic and easy to diff, and
compress at least as well as any other order we tried. Deflate isn't
the smallest encoding, but every browser can inflate it without
extra code, and the other encodings would save only a few KB per
session. We may switch to brotli once Chrome can read it.

## Records

Each entry has one JSON object per line, one for each row of
`conflated.parquet` in its block:

```json
{"fid": 123,
 "match": {"relation": "same", "rule": "brand_name", "distance_m": 12.3},
 "atp": {"spider": "shell", "fetched": "2026-11-20", "source_uri": "…", "tags": {…},
         "address_line": {"text": "…", "unparsed": [12, 5]}},
 "osm": {"type": "way", "id": 456, "version": 7, "tags": {…}, "shape": {…}},
 "address": {"tags": {…}, "context": {…}},
 "warnings": [{"code": "…", "params": ["…"]}],
 "edit": {"id": "…", "action": "modify", "sources": [123, 124],
          "proposed": [{"key": "phone", "value": "+41 44 …", "approved": true, "reason": "missing_in_osm"}]}}
```

A row that led to no edit has `"no_edit": {"code": "similar_nearby", "params": ["way/456"]}`
instead of `edit`.

* **`atp`** is missing for OSM places that may be gone, **`osm`** for
  places missing in OSM, and **`edit`** where we suggest none. ATP
  calls its scrapers spiders; `spider` names the one that found the
  place.
* **`osm.tags`** are the tags when the pipeline ran, so that the app
  can show them right away. Before uploading an edit, the app still
  fetches the element from the OSM API and checks that `version` is
  unchanged.
* **`osm.shape`** is the outline of a way or relation as GeoJSON,
  simplified to 0.5 m, with coordinates rounded to 1e-7 degrees
  (about 1 cm). Today the app fetches it from the OSM API, a request
  of its own. Here, it comes with the tags, and only places that get
  clicked pay for it. Of the 2.78 million OSM elements in
  `conflated.parquet`, 957,000 aren't nodes. Their shapes have a
  median of 225 bytes of JSON, 2.4 KB at the 99th percentile, and
  42 KB at most. Together, they make blocks only 5% bigger (see
  [Blocks of neighbours](#blocks-of-neighbours)). But the few large
  ones, such as a big campus or a park, would bloat their blocks, so
  `shape` is left out where it would exceed 2 KB of JSON, for 12,000
  elements (1.3%). For those, the app fetches the shape from the OSM
  API, as it does today. The outline is a hint drawn on the map, and
  its arrival moves nothing else on screen, so the delay matters
  less there than for the rest of the panel. Drawing outlines before
  any click would need them in `edits.pmtiles` instead, where every
  pan pays for them.
* **`address`** has what we found for the address, from OSM:
  `tags`, the `addr:*` tags to write, with a street that OSM
  confirmed, and `context`, what a formatter needs besides them, from
  OSM's boundaries. `context` will grow, for example by the city, the
  postcode and the neighbourhood.
* **`atp.address_line`** is what the store gave: `text`, the one-line
  address in ATP, and `unparsed`, which parts of it we didn't
  understand, as run lengths of code points (see
  [`CONFLATED_PARQUET.md`](../outputs/CONFLATED_PARQUET.md#one-line-address)).
  The app can show the line with those parts marked, so a mapper sees
  what got lost. It is missing where ATP gave the address in separate
  tags. `conflated.parquet` makes the same split since
  [#1318](https://github.com/brawer/osmdiffs/issues/1318); before, it
  had `line` and `unparsed` in its `address`.
* **`edit`** goes with the row of its first source. `sources` lists the
  `fid`s of all its sources, which are in the same block.
* **`edit.proposed`** replaces `changes` of `edits.pmtiles`. The app
  merges the OSM and ATP tags and highlights where they differ; the
  mapper must settle each difference before uploading. Of each change,
  `proposed` keeps `value` (null removes the tag), `approved` (false
  for a difference the mapper must settle) and `reason`. It drops
  `old`, which is in `osm.tags`, and `atp`, which is in `atp.tags`.
  The parquet files keep both sides apart, but the app can blur them:
  ATP has already turned the store's web pages into OSM tags, so there
  is little use in showing the store's own wording.
* **`no_edit`** says why a place led to no edit, such as "OSM has a
  similar place nearby", which the map shows after a click. It has
  the shape of a warning, a `code` with `params`, so that the app can
  word it in the reader's language. For `similar_nearby`, `params`
  names the similar OSM elements, such as `way/456`, so that the app
  can link to them or outline them; the other codes have none yet.
  It is a field of its own rather than a warning: warnings say what
  to check before taking a row's data into OSM, and the app shows
  them in a box at the top of the panel, but there is nothing to
  check about `no_change`. The codes
  are those of `reason` in the `context` layer, which leaves the tiles
  in stage 8 ([#1335](https://github.com/brawer/osmdiffs/issues/1335)).
  Deletion candidates have none yet.
* **Unknown fields** must be ignored by readers, so that we can add
  fields without a new format.

### Warnings for corrected positions

Today, `edits.pmtiles` says that we moved an ATP position copied from
a Google Maps camera by putting `position` and `position_shift_deg`
into `sources`. In `details.zip`, this becomes a regular warning,
`position_corrected`, with the params `["google_camera",
"0.0001234"]`: the cause, and the shift in degrees of longitude.

Positions in mainland China that we converted from the Chinese
coordinate systems GCJ-02 or BD-09 (see
[`2026-11-09-china-datum.md`](2026-11-09-china-datum.md)) aren't
marked anywhere today. They would get the warning `datum_converted`,
with the params `["gcj02"]` or `["bd09"]`.

## What stays in the tiles

Every byte in a tile is paid for by every pan, so a tile should only
hold what the map needs before anyone clicks. We measured each
property by leaving it out of the same sample of z14 tiles of
2026-12-09, after `changes`, `sources` and `warnings` had already
gone (3.78 KB per tile on average):

| Property | What the app does with it | Without it |
| --- | --- | ---: |
| `id` | selects an edit, and finds it again from a shared link | −10.7% |
| `osm:type`, `osm:id`, `osm:version` | finds a place from an old link by OSM element | −10.0% |
| `importance` | sizes the dots, and orders them and their icons | −6.4% |
| `name` | titles the panel until the OSM API answers | −5.3% |
| `topics` | shows badges in the panel | −1.7% |
| `name`, `osm:*` and `topics` together | | −16.9% |

* **`name`, `osm:type`, `osm:id` and `osm:version` move** to
  `details.zip`, which has them all. The panel gets the name in the
  same request as the tags, so it no longer needs one up front. An old
  link by OSM element has a position, so the app can look the element
  up in the blocks of the points near it.
* **`topics` goes.** The app drops topics from its user interface,
  both the badges in the panel and the bars of edits per topic on a
  key's page, as they add clutter more than they help. `edits.parquet`
  keeps its `topics`.
* **`importance` stays, rounded to one decimal** instead of two
  (−3.9%). Tippecanoe uses it at build time to choose the edits of
  the coarse zooms, which doesn't need it in the tiles. But the map
  also uses it while drawing: bigger dots for more important edits,
  drawn on top, with their icons placed first. Steps of 0.1 are
  enough for that.
* **`id` stays for now.** A shared link names an edit by its `id`, and
  the line from the ATP position to the edit carries it too. The app
  could find an edit from a link in the blocks of the points near it,
  as for an OSM element, and the line could carry `detail_offset`
  instead. That would save another 10%, but needs more changes in the
  app; we can do it later.
* **`action`, `icon` and `class` stay**: the map colours, filters and
  draws icons by them, and they repeat so much that they cost little.

So the detail points of `edits.pmtiles` keep `id`, `action`, `icon`,
`class`, `importance`, and the new `detail_offset` and
`detail_length`. The overview's `topic` goes too, since the app
doesn't use it. The points of the `context` layer, for places without
an edit, also get `detail_offset` and `detail_length`, and lose what
`details.zip` has.

### In `edits-by-key.zip`

When the map shows only one spider or one Wikidata ID, it draws that
key's features from
[`edits-by-key.zip`](../outputs/EDITS_TILES.md#edits-by-keyzip)
instead of `edits.pmtiles`. A key with up to 100,000 features is a
GeoJSON file that the app loads whole; a larger key is a PMTiles
archive of its own, from z0 to z12.

* **GeoJSON keys** get `detail_offset` and `detail_length` on every
  feature, edits and context points alike. A click then fetches the
  block directly. Today, it first fetches the z14 tile of
  `edits.pmtiles` at the clicked point, to find the edit's details
  there, so this saves a request. Features keep `id` (edits) and
  `fid` (context points), to find their record in the block, and
  `action`, `kind`, `icon`, `class` and `importance` for drawing,
  with `importance` rounded as in the tiles. `reason` of the context
  points moves to `details.zip`, like the rest of what the panel
  shows.
* **`topics`** goes from the GeoJSON keys too, since the app no
  longer shows topics.
* **PMTiles keys** follow the overview of `edits.pmtiles`: they drop
  `topic` and round `importance`. Their features have no `id`, since
  a value that differs for every feature would defeat the shared
  value table of vector tiles at coarse zooms. So a click there still fetches the z14
  tile of `edits.pmtiles` first, and then the block, two requests.
  Adding `detail_offset` and `detail_length` at z12 only, which keeps
  every feature and is overzoomed from z13 on, would save that
  request where people click most; we should measure what it costs
  first.

## Measured after slimming

With stage 8 done
([#1323](https://github.com/brawer/osmdiffs/issues/1323)), we measured
again on the release of 2026-12-21, whose tiles already had
`detail_offset` and `detail_length` but still every other property.
We sampled 400 z14 tiles of `edits.pmtiles` at random rows of
`conflated.parquet`, as above, and re-encoded each tile twice with the
same encoder: once as published, once with only the properties that
the slimmed tiles keep, `importance` rounded to one decimal, both
gzipped. Re-encoding makes a tile 3% larger than tippecanoe's, so the
table gives the published size and the share that slimming keeps:

| z14 tile, mean | Published | Slimmed | Kept |
| --- | ---: | ---: | ---: |
| whole tile | 6.44 KB | 2.15 KB | 33% |
| `edits` layer alone | | | 27% |
| `context` layer alone | | | 45% |

The published tiles were 6.44 KB, against 6.0 KB on 2026-12-09, before
stage 6 added the offsets. Slimming takes a z14 tile to about a third,
smaller than the 3 KB we expected, since the `context` layer lost its
tags, match and OpenStreetMap element too, which the estimate left
out. With `importance` at two decimals, the slimmed tiles would be 7%
larger (2.37 KB instead of 2.21 KB, re-encoded).

The coarse zooms still choose their edits by `importance` rounded to
two decimals, as before. That finer value goes to tippecanoe in a
property of its own, and the same feature filter that chooses by it
leaves it out of the tiles (an `attribute-filter`, since tippecanoe's
`-x` would drop the property before the filter sees it).

## Measured with the larger address context

v0.10.1 added the city, the neighbourhood and the postcode to
`address.context`
([#1352](https://github.com/brawer/osmdiffs/issues/1352),
[#1353](https://github.com/brawer/osmdiffs/issues/1353),
[#1354](https://github.com/brawer/osmdiffs/issues/1354)), the city
and neighbourhood with their names in several languages. We measured
its `details.zip` against that of v0.10.0, both for the release of
2026-12-21 ([#1324](https://github.com/brawer/osmdiffs/issues/1324)):

| | v0.10.0 | v0.10.1 |
| --- | ---: | ---: |
| `details.zip` | 1.13 GB | 1.26 GB |
| blocks | 185,616 | 194,920 |
| rows per block, mean | 31.9 | 30.5 |
| blocks cut short by the 64 KB cap | 1,042 | 31,533 |
| JSON per block, mean | 39.8 KB | 50.9 KB |
| deflated block, mean | 5.97 KB | 6.35 KB |
| deflated block, p50 / p99 / max | 5.9 / 9.4 / 23.3 KB | 6.3 / 9.7 / 21.5 KB |

`address.context` grew from 141 to 534 bytes of JSON per row, in a
sample of 400 blocks; `city` alone takes 277, mostly its `names`. So a
block's JSON grew by 28%. Neighbours share their city, though, and
deflate stores it about once per block, so a deflated block grew by
only 6%. The cap, which rarely mattered before, now cuts 16% of the
blocks short of 32 rows (counted as blocks with fewer rows and more
than 56 KB of JSON), and the file has 5% more blocks.

We keep blocks of 32 rows and the cap of 64 KB. A click still costs
about 6 KB, and a block at most 22 KB. A larger cap would give back
the 5% of blocks, but each click would then inflate and parse more
JSON, for a saving that a session of ten clicks hardly notices.

**The names of the state** then raised the cap to 128 KB. Many states
have a `name:<lang>` in dozens of languages, two of the 47 in our
sample in more than 150. We added OSM's names to 240 blocks of the
release of 2026-12-21. Their JSON grew by 77%, from 51 to 91 KB per
block, but deflated they grew by only 20%, from 6.9 to 8.3 KB, as
neighbours share their state. With the cap of 64 KB, 196 of the 240
blocks would have been too large for their rows.

**Only the state's official languages** then brought the cap back to
64 KB ([#1375](https://github.com/brawer/osmdiffs/issues/1375)). We
keep the state's names in its official languages, from
[local-official-languages](https://github.com/brawer/local-official-languages),
compared by language, so that the Japanese readings stay. Simulated
on the same 240 blocks, that is 52.2 KB of JSON per block, 6.84 KB
deflated, and 20 blocks over 64 KB, against 196 with all names.
Pruning the names of the city and neighbourhood too would leave one,
but the app shows those in the reader's language, so they stay until
the app can get the other languages from Wikidata, as it does for
brands.

## Implementation plan

Each stage can ship on its own, and the app keeps working after
each one. The pipeline ([osmdiffs](https://github.com/brawer/osmdiffs))
publishes old and new properties side by side until the app
([osmdiffs-app](https://github.com/brawer/osmdiffs-app)) has
switched, so that a release of one never has to wait for the other.
Each stage says which of the two it changes. [#1319](https://github.com/brawer/osmdiffs/issues/1319) tracks
the stages.

1. **Pipeline: sort by OSM position first**
   ([#1317](https://github.com/brawer/osmdiffs/issues/1317)). Change
   the sort key of `conflated.parquet`. Nothing else changes, as `fid`
   only holds within a run.
2. **Pipeline: move the one-line address into `atp`**
   ([#1318](https://github.com/brawer/osmdiffs/issues/1318)). In
   `conflated.parquet`, `address.line` and `address.unparsed` become
   `atp.address_line`. This breaks the schema, so it bumps the minor
   version.
3. **Pipeline: warnings for corrected positions**
   ([#1320](https://github.com/brawer/osmdiffs/issues/1320)). Add
   `position_corrected` and `datum_converted` to the warnings of
   `conflated.parquet` and `edits.parquet`, and document them in
   [`CONFLATED_PARQUET.md`](../outputs/CONFLATED_PARQUET.md#warnings).
   `edits.pmtiles` keeps `position` and `position_shift_deg` in
   `sources` until stage 8.
4. **App: show the new warnings**
   ([osmdiffs-app#156](https://github.com/brawer/osmdiffs-app/issues/156)). Word `position_corrected` and
   `datum_converted` in the app's languages, and draw the link from
   the corrected position as before, now taking the shift from the
   warning.
5. **Pipeline: write `details.zip`**
   ([#1321](https://github.com/brawer/osmdiffs/issues/1321)). A new step after the edits. It
   must run before tippecanoe builds `edits.pmtiles` and before the
   step that writes `edits-by-key.zip`, since both need the offsets.
   It packs the rows of `conflated.parquet`, with their edits, into
   blocks as described above, and writes the ZIP.
   It returns the offset and length of each row's block, for the next
   stage. Publish the file in `datapackage.json` as resource `details`,
   and document its format in a new `docs/outputs/DETAILS.md`. Test
   that `unzip -t` accepts the file, and that every row and every edit
   is in the block that the step says.
6. **Pipeline: point the tiles to the blocks**
   ([#1322](https://github.com/brawer/osmdiffs/issues/1322)). Add `detail_offset`
   and `detail_length` to the detail zooms of `edits.pmtiles`, in both
   the `edits` and the `context` layer. Add them also to the features
   of the GeoJSON keys in `edits-by-key.zip`, which the app draws when
   filtering by spider or Wikidata ID (see [In
   `edits-by-key.zip`](#in-edits-by-keyzip)). Keep all other
   properties for now.
7. **App: read `details.zip`**
   ([osmdiffs-app#157](https://github.com/brawer/osmdiffs-app/issues/157)). On a click, whether on the map of
   `edits.pmtiles` or on a filter's features from `edits-by-key.zip`,
   fetch the block with one range request, inflate it with
   `DecompressionStream('deflate-raw')`, and cache it by offset.
   Keep the prefetch that the app does today: start the request when
   the pointer goes down on a place, and open the panel when it comes
   up, so that the time in between hides the round trip. A press that
   ends elsewhere has fetched a block that stays in the cache. The
   panel takes the OSM tags and shape from the record, and fetches the
   element from the OSM API only before an upload. The merge view reads `edit.proposed`, and the panel's title
   comes from the record. Find a place from an old link by OSM element
   in the blocks of the points near it. Drop topics from the user
   interface: the badges in the panel, and the bars per topic on a
   key's page. Stop reading `conflated.pmtiles`, the `changes`,
   `sources`, `warnings`, `name`, `osm:*` and `topics` of the tiles,
   and the `topics` and `reason` of `edits-by-key.zip`. For a release
   without a `details` resource, keep the present code path.
8. **Pipeline: slim the tiles**
   ([#1323](https://github.com/brawer/osmdiffs/issues/1323)). Remove `changes`, `sources`,
   `warnings`, `name`, `osm:type`, `osm:id`, `osm:version` and
   `topics` from `edits.pmtiles`, and the overview's `topic`. Round
   `importance` to one decimal. Remove whatever `details.zip` has from
   the `context` layer. Do the same in `edits-by-key.zip`: drop
   `topics` and the context points' `reason` from the GeoJSON keys,
   and `topic` from the PMTiles keys, and round `importance` in both.
   Stop publishing `conflated.pmtiles`, and close
   [#1115](https://github.com/brawer/osmdiffs/issues/1115). Measure the
   tiles again. From the measurements above, we expect a z14 tile to
   shrink from 6.0 KB to about 3 KB, roughly half.
9. **App: remove the old code path**
   ([osmdiffs-app#158](https://github.com/brawer/osmdiffs-app/issues/158)). Once every release that the app
   offers has `details.zip`, delete the code that reads
   `conflated.pmtiles` and the moved tile properties, and its tests.
10. **Pipeline: grow the context**
    ([#1324](https://github.com/brawer/osmdiffs/issues/1324)). As `address.context` gets the
    city, the postcode and the neighbourhood, check that the blocks
    stay about as small as measured here. Done in v0.10.1: a deflated
    block grew by 6%; see
    [Measured with the larger address context](#measured-with-the-larger-address-context).
11. **App: format addresses with the new context**
    ([osmdiffs-app#159](https://github.com/brawer/osmdiffs-app/issues/159)). Use the city,
    postcode and neighbourhood of `address.context` when formatting
    addresses.
