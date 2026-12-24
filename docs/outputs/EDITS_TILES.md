# `edits.pmtiles`

*Looking to download this file rather than read about its format? See
[downloading the current output](README.md#downloading-the-current-output).
The resource is called `edits-tiles`.*

Draws [`edits.parquet`](EDITS_PARQUET.md) on a map, one point per
suggested edit, so that people can review the edits and debug the
rules that make them. It's a [PMTiles](https://protomaps.com/docs/pmtiles)
archive, built with [Tippecanoe](https://github.com/felt/tippecanoe) —
see [`pmtiles.io`](https://pmtiles.io) for how to open one in a
browser, no server required.

⚠️ **This file is for visualization only**, like
[`conflated.pmtiles`](CONFLATED_TILES.md). Its structure may change at
any time, or we may stop producing it, without notice. To build on the
edits, use [`edits.parquet`](EDITS_PARQUET.md) instead.

## Layers

Three layers: **`edits`**, the suggested edits; **`edit_count_cells`**,
how many edits of each class there are in each part of a tile, from
z0 to z12, for counting the edits in view; and **`context`**, the
AllThePlaces features that led to no edit and the OpenStreetMap
features that may be gone, from z10 on. See
[The edit count cells](#the-edit-count-cells) and
[The context layer](#the-context-layer).

The `edits` layer is built like `conflated.pmtiles` as two
archives — a coarse **overview** (z0–12) and a **detail** (z13–14) —
merged with `tile-join`. A feature's coordinates are rounded to 1e-7
degrees, about 1 cm.

Every edit is a point: at the node for an edit of a node or a create,
and at a point on the surface of the way or relation otherwise. The
tiles don't repeat the element's shape; `conflated.pmtiles` has it,
under the same `osm:type` and `osm:id`.

### z0–12: the overview

One point per edit, with only five properties:

- `icon` — the [Maki](https://github.com/mapbox/maki) or
  [Temaki](https://github.com/rapideditor/temaki) icon for the kind of
  place after the edit, such as `maki-cafe`, or empty; see
  [Icons](#icons).
- `class` — the broad kind of place after the edit, for coloring it,
  such as `food` or `infrastructure`, or empty; see
  [Classes](#classes).
- `action` — `modify` or `create`.
- `topic` — the first of the edit's `topics`, such as `contact`.
- `importance` — the edit's `importance`, rounded to two decimals.

There's no `id` here: a value that differs for every feature defeats
the vector tile's value dedup and would thin out the coarse zooms
(see [`CONFLATED_TILES.md`](CONFLATED_TILES.md#z012-the-overview)). To
get from a clicked overview point to its edit, fetch the z14 tile at
that spot and take the nearest detail point.

Coarse zooms show the most important edits, with the same filter as
`conflated.pmtiles`: `importance >= 0.99` at z0, `>= 0.96` at z1,
`>= 0.84` at z2, `>= 0.36` at z3, and every edit from z4 on. Where a
tile would still be too large, tippecanoe's `--drop-densest-as-needed`
thins it out further.

### z13–14: the detail

Every edit, with everything a mapper needs to perform it except the
element's tags and members, which a viewer fetches from the
OpenStreetMap API by `osm:type` and `osm:id` when someone clicks the
edit, as for `conflated.pmtiles`
([#1026](https://github.com/brawer/osmdiffs/issues/1026)). Every zoom
shows every edit (no random dot-dropping).

- `id` — the edit's stable `id` in `edits.parquet`.
- `action` — `modify` or `create`.
- `topics` — the edit's `topics`, joined with `;`, such as
  `contact;wikidata`.
- `icon`, `class` — as in the overview.
- `importance` — as in the overview.
- `name` — what to call the place after the edit: the first of
  `name`, `brand` and `operator` in the tags after the edit (the
  OpenStreetMap tags with `changes` applied, or for a create, the new
  node's tags). Omitted if none is set. A viewer can title a clicked
  edit with it before the OpenStreetMap API answers
  ([#1148](https://github.com/brawer/osmdiffs/issues/1148)).
- `osm:type`, `osm:id`, `osm:version` — the element and the version
  the edit was made for (`osm.modified.version`). Modifies only. An
  editor compares `osm:version` with the live element to tell whether
  it changed since.
- `changes` — the edit's `changes` as a JSON string: an array of
  objects with `key`, `old`, `new`, `reason` and `approved`, where
  `old` or `new` may be `null` (no such tag in OpenStreetMap, or
  remove the tag), and `atp`, AllThePlaces' value, for a
  `needs_review` change only. `approved` is `true` if an editor should
  start the line as *edited*, `false` if it should show it as
  *different* for a mapper to decide; today only `needs_review`
  changes are `false`. A tile built from an `edits.parquet` without
  the field says `true`. See [Reasons](EDITS_PARQUET.md#reasons) and
  [Approved](EDITS_PARQUET.md#approved). For example:

  ```json
  [{"key": "phone", "old": null, "new": "+49 30 45081234", "reason": "missing_in_osm", "approved": true},
   {"key": "opening_hours", "old": "Mo-Fr 08:00-18:00; Apr-Oct Sa 09:00-12:00", "new": "Mo-Fr 08:00-18:00; Apr-Oct Sa 09:00-12:00",
    "reason": "needs_review", "atp": "Mo-Fr 08:00-18:30", "approved": false}]
  ```
- `warnings` — the edit's `warnings` as a JSON string: an array of
  objects with `code` and `params`, such as
  `[{"code": "sources_disagree", "params": ["email"]}]`. Only on edits
  that have any; see [Warnings](CONFLATED_PARQUET.md#warnings).
- `sources` — the edit's `sources` as a JSON string: an array of
  objects with `fid`, `spider`, `fetched` (the date, such as
  `2026-11-20`) and `relation`, and `atp_ref`, `source_url`, `rule`,
  `distance_m` (rounded to 0.1 m), `position` and `position_shift_deg`
  where `edits.parquet` has them. `position` is `"google_camera_coords"`
  where the source matched at a corrected AllThePlaces position, and
  `position_shift_deg` (rounded to seven decimals, about 1 cm) how many
  degrees of longitude it was moved east, as on the `part: "atp"`
  features of [`conflated.pmtiles`](CONFLATED_TILES.md). The link
  below starts at the corrected position; subtract
  `position_shift_deg` from its longitude to get where AllThePlaces put
  the place
  ([#1114](https://github.com/brawer/osmdiffs/issues/1114)).
  `fid` is the source's row in `conflated.parquet`, so a viewer finds
  all of the source's AllThePlaces tags under that `fid` in
  [`conflated.pmtiles`](CONFLATED_TILES.md)
  ([#1138](https://github.com/brawer/osmdiffs/issues/1138)).
- `host:type`, `host:id`, `host:name` — for a create inside another
  place, the OpenStreetMap element it goes into, and its name if it
  has one.
- `detail_offset`, `detail_length` — where the block of
  [`details.zip`](DETAILS.md) with the edit is: `detail_offset` is
  where the block's deflated data starts in the file (past the entry's
  local header), and `detail_length` its length in bytes. The edit is
  in the block of its first source, the lowest `fid` among its
  `sources`, on that source's row. See
  [Details after a click](#details-after-a-click).

Where the AllThePlaces position (the centroid of `atp_geometry`) is 5
m or more from the edit's point, the detail also has a line from it to
the point, with only `id`, `action` and `part: "link"`. The points
have no `part`.

## The edit count cells

The overview leaves out edits: at z0–3 it shows only the most
important ones, and up to z7 `--drop-densest-as-needed` thins out the
densest tiles. So a map that counts the edits it draws gets numbers
that are far too low. **`edit_count_cells`** has the counts instead.

At each zoom z from 0 to 12, the layer splits every tile into a grid
of 16 × 16 cells, each a tile of zoom z + 4, so a cell is 32 pixels
wide on a 512-pixel tile. Each cell that holds an edit is one point,
at the centroid of its edits, with these properties:

- one property for each [class](#classes) that the cell has edits of,
  such as `food` or `shopping`, with how many there are: `{"food": 3,
  "shopping": 12}`. `other` counts the edits without a class. A class
  that has no edits in the cell is left out.
- `z` — the zoom that the point is for. Each point is in the tiles of
  that zoom only.

Every zoom counts every edit once, whatever the overview shows. It is
built in a tippecanoe pass of its own that never drops anything. From
z13 on, the detail has every edit, so a map counts the edits there
instead.

To count the edits in view, add up the cells whose point is in view.
The count is exact, except for the cells cut by the edge of the
view: such a cell counts fully if its point is in view, and not at
all otherwise.

On the 2026-12-02 planet run, with 1.82 million edits, the layer has
2.50 million points (908,000 at z12 and 625,000 at z11) and comes to
48 MB, about 3% of `edits.pmtiles`. The largest tile is 5.7 KB, at
z4.

## The context layer

**`context`** shows, beneath the edits, what AllThePlaces says about
places where we suggest no edit, so that a reviewer sees where the two
sources already agree, and which AllThePlaces features we left alone
and why. Each row of [`conflated.parquet`](CONFLATED_PARQUET.md) with
an AllThePlaces side that led to no edit is one point:

- **`kind: "matched"`** — AllThePlaces matched an OpenStreetMap
  feature (`same`, or a service or postal partner `located_in` its
  host), and the feature got no modify. The point is at the
  OpenStreetMap feature, like an edit.
- **`kind: "unmatched"`** — OpenStreetMap lacks the feature
  (`missing_in_osm`, or a tenant `located_in` its host), and it
  became no create. The point is at the AllThePlaces position.

Each row without an AllThePlaces side is one point too:

- **`kind: "deletion_candidate"`** — an OpenStreetMap feature that
  nothing in AllThePlaces matched, but that may be gone (see
  [deletion candidates](../notes/2026-11-05-deletion-candidates.md)).
  The point is at the OpenStreetMap feature. These are all the
  deletion candidates until the edits step suggests deleting some
  ([#1044](https://github.com/brawer/osmdiffs/issues/1044)); then the
  layer will keep only those that became no `delete` edit. On
  `conflated.pmtiles`, they are the `deletion_candidate` layer.

A deletion candidate exists because some spider lacks the feature:
its brand, network or operator is in AllThePlaces, of the same kind
and in the same country, but this place isn't. So each one is
attributed to the spiders whose features made its rule apply, as
`conflate::deletion` decides it:

- by `wikidata`, to every spider with a feature of one of the
  candidate's Wikidata IDs in its country, of a kind that the rule
  compares as the same (its match mask and main category, or for
  street furniture its finer kind: a spider of post boxes is not
  responsible for a post office);
- by `name`, likewise, to every spider with such a feature of one of
  the candidate's normalized names;
- if no spider has a feature of the same kind, as when only several
  spiders' features together made the rule apply, to every spider with
  the ID or name in the country;
- by `swiss_transit_id` or `swiss_transit_stop`, to the spiders of the
  Swiss public transport register.

This is how [`spider-stats.parquet`](SPIDER_STATS.md) counts a
brand's `deletion_candidates` and `deletion_candidates_by_name`,
except that those don't compare kinds. Where several spiders share a
brand in a country, the candidate goes to each.

There are about twice as many of these as edits, so the layer starts
at **z10**, where a tile covers about 40 km, and is built in passes of
its own: in the same pass, tippecanoe would drop edits at coarse zooms
to make room for them. Like the edits, it has an overview (z10–12) and
a detail (z13–14).

Starting earlier doesn't pay off. On the 2026-11-23 planet, a start at
z4 would keep only 8.5% of the points at z4, 25% at z5 and 51% at z6,
dropped where they are densest, and the tiles joined with the edits
would grow to 868 KB from z4 to z8, over twice the largest tile today;
z9 is the earliest start whose joined tiles stay under 500 KB. See
[the measurements](../notes/2026-12-03-context-min-zoom.md). For a
picture at country scale of where AllThePlaces is matched, see
[`conflated.pmtiles`](CONFLATED_TILES.md), which starts at z4.

### z10–12

Only `kind`, `class` (as for an edit, from the OpenStreetMap tags of a
matched feature or deletion candidate and the AllThePlaces tags
otherwise; see [Classes](#classes)) and `importance`.

### z13–14

What a viewer needs to show a clicked point:

- `fid` — the row in `conflated.parquet`, as in `conflated.pmtiles`.
- `kind`, `class`, `importance` — as in z10–12; `icon`, as for an edit.
- `reason` — why there's no edit, the same code as `no_edit.code` in
  [`details.zip`](DETAILS.md#records):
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
    `shared_position`, `twin`,
    `moved`, `matched_site`, `host_far`, `coarse_position`,
    `incomplete` or `unnamed`.

  A deletion candidate has no `reason` yet; once the edits step
  suggests deleting some, it may say why the others got no `delete`.
- `spider` — the spider of the AllThePlaces feature, or for a deletion
  candidate, the spiders it is attributed to, sorted and separated by
  `;` if there are several.
- `fetched` (the date), `relation`, and `rule` and
  `distance_m` (rounded to 0.1 m) of the match, where set.
- `position`, `position_shift_deg` — for a matched point whose
  AllThePlaces position was corrected before matching, as for a source
  of an edit: `"google_camera_coords"`, and how many degrees of
  longitude the position was moved east, rounded to seven decimals.
- `likely_shift_deg` — for an unmatched point that OpenStreetMap lacks
  (`relation: "missing_in_osm"`), if its spider's positions look like
  Google Maps camera centers (by the rule in
  [`spider-stats.parquet`](SPIDER_STATS.md#google-maps-camera-centers))
  and the spider has a `google_camera_coords_offset_deg`: how many
  degrees of longitude to **add** to the point's longitude to get
  where the place likely is, rounded to seven decimals, about `0.0022`.
  It is the negative of the spider's offset, which is AllThePlaces
  minus OpenStreetMap. Unlike `position_shift_deg`, the point was not
  moved: it stays where AllThePlaces put it, and the shift is only a
  guess, so that a viewer can warn that the place is likely 120–300 m
  east. In the 2026-12-09 release, 68 spiders met the rule, with
  13,047 places missing from OpenStreetMap.
- A deletion candidate has only `rule`, the rule that flagged it: `wikidata`,
  `name`, `swiss_transit_id` or `swiss_transit_stop`. For `wikidata`
  and `name`, `local_share` (rounded to two decimals) is the share of
  the brand's OpenStreetMap features nearby that AllThePlaces matched,
  as in `conflated.pmtiles`.
- `osm:type`, `osm:id`, `osm:version` — for a matched feature or a
  deletion candidate, which a viewer fetches from the OpenStreetMap
  API, as for an edit.
- `osm:name` — the name of a deletion candidate, which has no
  AllThePlaces tags to label it.
- `wikidata` — for a deletion candidate, the Wikidata IDs in its
  `brand:wikidata`, `operator:wikidata` and `network:wikidata`, sorted
  and separated by `;`: its keys in
  [`edits-by-key.zip`](#edits-by-keyzip).
- `host:type`, `host:id`, `host:name` — for an unmatched tenant, the
  place it is in.
- `detail_offset`, `detail_length` — where the block of
  [`details.zip`](DETAILS.md) with the point's row (by `fid`) is, as
  for an edit. See [Details after a click](#details-after-a-click).
- `atp:name`, `atp:brand` — the AllThePlaces tags that label the
  point. For the others, a viewer fetches the z14 tile of
  `conflated.pmtiles` at the point and takes the `part: "atp"` feature
  with the same `fid`, which has every AllThePlaces tag. With all of
  them here, the detail would have been 1.24 GB instead of 548 MB on
  the 2026-11-23 planet.

Where the AllThePlaces position (the centroid of `atp_geometry`) of a
matched point is 5 m or more from the point, the detail also has a
line from it to the point, with only `fid`, `kind` and
`part: "link"`, as for an edit. The points have no `part`, and an
unmatched point, already at the AllThePlaces position, has no link.
`edits-by-key.zip` leaves the links out.

On the 2026-11-23 planet, 606,020 of the 823,566 matched points get a
link, and 1,148 have a corrected position. The links make the detail
23 MB larger (545 MB to 568 MB), and its largest tile grows from 157
KB to 165 KB, so nothing is dropped. The corrected positions of the
3,065 sources of edits add 0.26 MB to the edits' detail. See
[the measurements](../notes/2026-12-05-context-links.md).

On the 2026-11-23 planet, the layer has 3.06 million points: 758,000
matched (739,000 `no_change`, 19,000 `charging_station`) and 2.30
million unmatched, mostly `kind` (1.04 million: post boxes, parcel
lockers and other kinds that we don't create), `spider_position`
(525,000), `similar_nearby` (469,000), `no_kind` (157,000) and
`shared_position` (51,000). It adds 119 MB at z10–12 and 548 MB at
z13–14, and about 6 minutes to the build: 40 s to write the layers, 1
min 9 s for the overview and 4 min for the detail, on a machine with
4 cores. These were measured without unhealthy spiders and with empty
lists of nondescript contacts, so the counts differ a little from a
production run.

The deletion candidates add 186,542 points on the same planet:
173,350 by `wikidata`, 11,815 by `name`, 1,204 by `swiss_transit_id`
and 173 by `swiss_transit_stop`. Every one is attributed to a spider,
and 90.6% to just one; most of the rest are brands that several
spiders list, such as `subway_south_america` and `subway_us` (2,209),
or fuel stations that also accept a fuel card, such as `shell` and
`duck_thru_us` (1,138). Built in the same passes as the context points
that the published `edits.pmtiles` of that run holds, they make the
overview 125 MB instead of 116 MB, and the detail 584 MB instead of
545 MB. The largest tile grows from 163 KB to 175 KB at z10 and from
157 KB to 163 KB at z13, so neither pass drops anything. The passes
take 8 s and 18 s longer. See
[the measurements](../notes/2026-12-05-context-deletion-candidates.md).

## Icons

An edit's `icon` is the icon of the
[id-tagging-schema](https://github.com/openstreetmap/id-tagging-schema)
preset that best matches the element's tags after the edit (the
OpenStreetMap tags with `changes` applied), the same presets that the
iD editor uses. The pipeline downloads the latest release from npm
with every run, and the provenance BOM of
[`edits.parquet`](EDITS_PARQUET.md#data-provenance) names it.

Matching follows iD's rules in a simplified form. A preset applies
when the element has all of the preset's `tags`, and the preset is for
points (a node or a create), areas or lines (a way), or areas or
relations (a relation). Among those, the preset with the highest
score wins: its `matchScore` (1 by default) for each tag with the
preset's value, half that for each tag that the preset allows with any
value (`shop=*`), and `matchScore` again for each matching tag of its
`addTags`. So a preset with more matching tags wins, and of two with as
many, the one with the higher `matchScore`. Presets for some countries
only, such as `amenity/townhall/barangay-PH`, are left out.

The icon is always a Maki or Temaki icon, since both sets are CC0. When
the winning preset has an icon from another set, such as Font Awesome
for `shop/convenience`, the edit gets a Maki or Temaki icon that shows
the same thing, where a short table in `src/pipeline/id_presets.rs`
has one (`maki-convenience`). Otherwise it gets the icon of the
nearest parent preset that has a Maki or Temaki one (`maki-shop` from
`shop` for `shop/variety_store`). The table covers the common icons
whose parent would mislead, such as the `tourism` preset's
`maki-attraction` for a hotel. Where there is no icon at all, as for
`amenity/childcare`, `icon` is empty, and a map draws the dot only.

## Classes

An edit's `class` says what broad kind of place it is, so that a map
can color it the way consumer maps such as Google's and Apple's do:
food in orange, shopping in blue, and so on, while street furniture
recedes. It comes from the same preset as the [icon](#icons), by the
preset's ID: a preset takes the class of the longest prefix of its ID
in a fixed table in `src/pipeline/id_presets.rs`, so
`amenity/restaurant/pizza` is `food` from `amenity/restaurant`.

| `class` | what | for example | share of edits |
| --- | --- | --- | ---: |
| `food` | eating and drinking | restaurants, cafés, bars, fast food, ice cream, bakeries | 13.3% |
| `shopping` | shops | every `shop` except bakeries and medical ones, markets | 41.8% |
| `lodging` | places to stay | hotels, motels, hostels, guest houses, holiday flats, huts, resorts | 1.4% |
| `health` | healthcare | hospitals, doctors, dentists, pharmacies, vets, hearing aids | 3.0% |
| `leisure` | going out and the outdoors | `leisure`, sports, cinemas, theatres, museums, attractions, `historic`, `natural` | 1.6% |
| `services` | every other place of interest | fuel, banks, post offices, offices, crafts, schools, places of worship | 28.0% |
| `infrastructure` | street furniture, machines and networks, rather than places one goes into | post boxes, parcel lockers, ATMs, vending machines, bike sharing, charge points, benches, toilets, hydrants, defibrillators, transit stops, parking, `man_made`, `power` | 10.8% |
| `tree` | trees | `natural=tree` | 0.0% |
| empty | no preset matches | | 0.0% |

The shares are of the 1.73 million edits of the 2026-11-23 planet run,
with id-tagging-schema 7.3.0. Infrastructure is mostly post boxes
(132,000), parcel lockers (29,000) and bike sharing stations (19,000);
services mostly fuel stations (180,000), post offices and post
partners (112,000) and banks (106,000). Only 32 edits match no preset.

## Details after a click

The points of the detail zooms, z13 and z14, of both the `edits` and
the `context` layer, carry `detail_offset` and `detail_length`, and so
does every feature of the GeoJSON keys of
[`edits-by-key.zip`](#edits-by-keyzip)
([#1322](https://github.com/brawer/osmdiffs/issues/1322)). They say
where the block of [`details.zip`](DETAILS.md) with what a viewer
shows for a click on the point is: for an edit, the block of its first
source, which also has the edit's other sources; for a context point,
the block with its row. A viewer fetches `detail_length` bytes at
`detail_offset` with one range request, inflates them as raw deflate
(`DecompressionStream('deflate-raw')` in a browser), and finds the
line whose `edit.id` is the edit's `id`, or the line with the point's
`fid`. There is no index to fetch first.

They are two properties rather than one packed number since the points
of one block share both values, so that a vector tile stores each
value once per block. Links (`part: "link"`), the overviews, and the
PMTiles keys of `edits-by-key.zip`, which have no per-feature values at
coarse zooms, don't have them. An edit whose `sources` have no `fid`,
as in an `edits.parquet` from before the edits linked their sources,
has neither.

The other properties of the points stay for now, until the viewers
read them from `details.zip`.

## `edits-by-key.zip`

*The resource is called `edits-by-key`.* It goes with the tiles, for a
map that shows only the edits of one AllThePlaces spider, or of one
Wikidata ID as brand, operator or network. The coarse zooms of
`edits.pmtiles` have only some of a key's edits, so such a map loads
every edit of the key from this archive and renders them in the
browser. A spider's file also has the spider's
[context points](#the-context-layer), the features that led to no
edit and the deletion candidates attributed to it, so that a spider
page shows all of the spider's features at every zoom, matched or
not, and where it may have lost places, where the `context` layer of the tiles
starts at z10 and has no spider to filter on below z13
([#1113](https://github.com/brawer/osmdiffs/issues/1113)). ⚠️ Like the
tiles, it's for visualization only, and may change or go away without
notice.

An edit counts for each spider among its `sources`, and for each
Wikidata ID in `brand:wikidata`, `operator:wikidata` or
`network:wikidata` before or after the edit: a create counts for the
IDs it adds, a modify for those OpenStreetMap has and those it adds. A
list such as `Q1;Q2` counts for each ID. A matched or unmatched
context point counts for its spider only; a deletion candidate for
each spider it is attributed to, and for each Wikidata ID in its
`wikidata`.

The archive is a standard ZIP, so `unzip -l` lists it and `unzip -p`
prints an entry. Every GeoJSON entry is deflated, at the highest
level; a PMTiles entry is stored as it is. Every entry is dated with
the time the inputs were current, which also dates the published
files:

- `index.json`, always the first entry, deflated: an object with
  `spider` and `wikidata`, each mapping a key (such as `denner_ch` or
  `Q680727`) to
  - `offset` — where the key's data starts in the file. This is the
    data itself, past the entry's local header.
  - `length` — the length of the data in bytes, as stored: deflated
    for GeoJSON.
  - `format` — `geojson` or `pmtiles`; see below.
  - `edits` — the number of edits.
  - `context` — the number of context points: always for a spider,
    and for a Wikidata ID that has deletion candidates.
  - `name` — for a Wikidata ID, a name to show for it, such as
    `Migros`, where OpenStreetMap or AllThePlaces has one: the most
    common in Latin script, or else the most common, as in
    [`spider-stats.parquet`](SPIDER_STATS.md). For a spider, a name
    to show for it, such as `OurAirports Data` or `Denner`: the
    `attribution:name` of its dataset attributes (or else
    `attribution:name:en`, or else the first other
    `attribution:name:*` by language tag), unless it reads as a
    credit line such as `Contains public sector information licensed under ...`;
    or else, if every one of its features refers to the same single
    brand, operator or network Wikidata ID, that ID's name. A spider
    with features that refer to several IDs, or some to none, gets no
    name this way.
- `spider/<spider>.geojson` and `wikidata/<Q-ID>.geojson`, in the
  order of the index: a GeoJSON FeatureCollection with one point per
  feature, and one feature per line, like the GeoJSON of AllThePlaces.
  The first line has `type` and `bbox`, `[west, south, east, north]`
  in degrees. For features on both sides of the antimeridian, such as
  in Fiji, `west` is greater than `east`, as
  [RFC 7946](https://www.rfc-editor.org/rfc/rfc7946#section-5.2)
  says. First come the edits, in the order of `edits.parquet`, at the
  same spot as in the tiles, with `id`, `action`, `topics` (joined
  with `;`), `icon`, `class` and `importance`, as in
  [the detail](#z1314-the-detail). Then the context points, in the
  order of the context layer (the deletion candidates last), with
  `fid`, `kind`, `reason` (but not a deletion candidate), `class` and
  `importance`, as in [the context layer's detail](#z1314). An edit
  has `action`, a context point `kind`. Both have `detail_offset` and
  `detail_length`, where their block of `details.zip` is; see
  [Details after a click](#details-after-a-click).
- `spider/<spider>.pmtiles` and `wikidata/<Q-ID>.pmtiles`, for a key
  with more than 100,000 features (edits and context points), too many
  for a browser to draw at once: a PMTiles archive from z0 to z12 with
  the layers `edits` and `context`, whose features have the
  properties of [the overview](#z012-the-overview) and of
  [the context layer's overview](#z1012), built in one Tippecanoe pass
  with `--drop-densest-as-needed`. Unlike `edits.pmtiles`, it has no
  importance filter, and the context points start at z0: the map is
  meant to show where the key's features are. Its tiles are compressed
  with gzip inside the archive, as in `edits.pmtiles`, and the archive
  is stored in the ZIP without further compression, so that a map
  reads single tiles with range requests at `offset` plus the offsets
  in the PMTiles header and directories. From z13 on, a map overzooms
  the z12 tiles, which keep every feature.

  Since that pass thins out the edits, the archive also has the
  layer `edit_count_cells` for the key's edits, as in
  [`edits.pmtiles`](#the-edit-count-cells), built in a pass of its
  own that drops nothing and joined in with `tile-join`, so that a map
  can count the key's edits in view. A key without edits has none. On
  the 2026-12-02 planet run, the spider with the most edits,
  `royal_mail_gb` (97,951 edits), gets 191,000 cells over z0–12, about
  3.6 MB at the size per cell of `edits.pmtiles`; most tiled keys get
  half as many or fewer.

A key whose data would be the same as an earlier key's, as for a
spider without context points that is the only one with edits for its
brand, isn't stored again: the index gives it the earlier key's
`offset` and `length`, and the ZIP lists it under the earlier key's
name only.

A browser needs no ZIP library, nor the central directory at the end
of the file. Fetch the start of the file with a range request: its
first 30 bytes are the local header of `index.json`, which gives the
length of the deflated index (the 4 bytes at offset 18) and where it
starts (30 plus the 2-byte lengths at offsets 26 and 28, little
endian). For a GeoJSON key, fetch `length` bytes at its `offset`, and
inflate either with `DecompressionStream('deflate-raw')`. For a
PMTiles key, give the [PMTiles](https://github.com/protomaps/PMTiles)
library a source whose range requests add `offset`. To show a clicked
feature of a GeoJSON key, fetch its block of `details.zip` at
`detail_offset`. For a clicked feature of a PMTiles key, fetch the z14
tile of `edits.pmtiles` at its position and find
the feature with its `id` (from a key's tiles, which have no `id`, the
nearest point); for a context point, find the `context` feature with
its `fid`.

On the 2026-11-23 planet, the archive is 199 MB, up from 95 MB with
edits only: the context points add 45 MB as GeoJSON, and the six keys
with tiles add 58 MB more than they would as GeoJSON. They are all
spiders: `usps_collection_boxes` (181,000 context points, 17 MB of
tiles), `gbfs` (208,000 features, 10 MB), `japan_post_jp` (160,000,
12 MB), `deutsche_post_de` (132,000, 13 MB), `royal_mail_gb` (130,000,
13 MB) and `opentransportdata_swiss` (112,000, 7.5 MB). Their largest
tile is 498 KB, at z4 for `royal_mail_gb`, and from z8 on no tile is
over 104 KB. Tippecanoe drops features at three zooms only: `gbfs`
keeps 75% at z0, `deutsche_post_de` 76% at z3 and 68% at z4, and
`royal_mail_gb` 77% at z5. The largest GeoJSON is
`little_free_library`, with 94,000 features in 1.3 MB (18 MB
inflated). No Wikidata ID has more than 100,000 edits. Building takes
2 min 28 s, against 1 min 36 s with every key as GeoJSON, on a machine
with 4 cores. See
[the measurements](../notes/2026-12-03-edits-by-key-context.md).

The deletion candidates add 208,527 points to 3,661 spider keys and
180,237 to 3,777 Wikidata keys, 227 of which have no edits. The most go
to `deutsche_post_de` (7,634), `maes_dkv` (5,994) and `shell` (3,537),
and no key crosses 100,000 features: the six keys with tiles gain
1,222 to 7,634 points each. At the 15 bytes per point that context
points take as deflated GeoJSON, they should add about 6 MB to the
archive; this is an estimate, not a measured build.

## Size

Measured on `edits.parquet` of the 2026-11-23 planet run, with its 1.73
million edits (1.13 million modifies, 594,000 creates), and
id-tagging-schema 7.3.0, on a machine with 4 cores:

- 99.9% of the edits have an icon, from 273 different icons. The
  1,935 without one are mostly childcare (870), whose preset has a
  Pinhead icon only, and about 700 edits of roads, which have no
  preset for points or areas. Without the substitute icons, 18,884
  edits had none, and 141,000 convenience stores, 29,000 phone shops
  and 23,600 gyms got a generic parent icon, as did 22,600 hotels
  `maki-attraction`.
- The archive is 986 MB: 172 MB for z0–12 and 814 MB for z13–14. The
  detail has 839,000 `link` lines beside the 1.73 million points.
- **z0** holds 23,669 edits in 43 KB, every edit with
  `importance >= 0.99`; none are dropped for size, and neither are any
  at z1.
- From z2 to z7, `--drop-densest-as-needed` thins out the densest
  tiles: the tile over Europe and Africa at z2 (2/2/1) keeps 113,800 of
  its 164,500 edits with `importance >= 0.84`, and the one over
  western Europe at z3 (3/4/2) 74,800 of 356,000. From z8 on, every
  tile has every edit. Without icons, z2 dropped nothing, and z3 kept
  86,600.
- The largest tile is 430 KB, at z3 and z5, under tippecanoe's 500 KB
  limit. The largest detail tile is 120 KB at z13 and 48 KB at z14,
  so the detail drops nothing.
- `name` makes the detail 39 MB larger. On the 2026-12-02 planet
  run, 1.78 million of the 1.82 million edits have one (every create,
  and 96% of the modifies), and the detail pass grew from 887 MB to
  926 MB. Its largest tile grows from 131 KB to 137 KB at z13 and
  from 51 KB to 54 KB at z14, so it still drops nothing. See
  [the measurements](../notes/2026-12-06-edit-names.md).
- Building takes about 8 minutes: 28 s to write the GeoJSON layers,
  1 min 51 s for the overview, 2 min 59 s for the detail, and 2 min
  46 s for `tile-join`.
