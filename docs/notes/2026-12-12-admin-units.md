# Admin units: a table of cities, districts and neighbourhoods

*December 2026. Tracking issue:
[#1188](https://github.com/brawer/osmdiffs/issues/1188); related:
[#1185](https://github.com/brawer/osmdiffs/issues/1185) and
[#1198](https://github.com/brawer/osmdiffs/issues/1198).*

The conflated output should spell the city, district, neighbourhood and
state of an AllThePlaces (ATP) address the way OpenStreetMap (OSM)
spells them. That needs a lookup: which named areas of OSM is this
point inside? This note describes a new table that answers this
question: the *admin-unit table*, built by `import_osm` next to the
street-name index. It also says what the first pipeline run with the
table should tell us.

In this first step, `conflate` looks units up for every ATP feature
and logs what it finds, but the output does not change. Using the units
in the `address` column comes later, once the logs have confirmed the
assumptions below.

## Background

### What the addresses need

- **City names (#1188).** ATP often gives `addr:city` in another form
  than OSM: other case, missing accents, abbreviations, or a district
  where OSM tags the city. We want to replace it by the name of the
  OSM unit that the feature lies in.
- **Turkish neighbourhoods (#1188).** A Turkish address names its
  neighbourhood (*mahalle*). Today we look for the name among
  neighbourhood names within about 1 km. Containment would be
  better: is the feature inside the mahalle of that name?
- **States and provinces (#1185).** ATP always says `addr:state`, but
  Japan, for example, uses `addr:province`. Knowing which state-level
  unit the feature is in tells us both the key and the spelling.
- **One-line addresses (#1198).** Lines like `Rio de Janeiro - RJ,
  20765-000` hold the city and state. If we know the names of the
  units around the feature, we can recognise these parts.

### How OSM maps areas

OSM maps a municipality, district or state as a *boundary relation*: a
relation tagged `boundary=administrative`, whose `admin_level` (2 to
12) says how high up it is. Its members are the ways that make up its
border, with the role `outer` or `inner`. A municipality and its
neighbour share the ways of their common border.

What each `admin_level` means varies by country. In Switzerland, 4 is
a canton and 8 a municipality; in Japan, 4 is a prefecture and 7 a
city; in Turkey, 8 is a mahalle. The
[OSM wiki](https://wiki.openstreetmap.org/wiki/Tag:boundary%3Dadministrative#admin_level)
has the full table. That is why this table keeps the level of each
unit, and why its consumers will need a per-country choice of level.

Boundary relations often have other members too. `admin_centre` and
`label` are nodes (the town hall, a label position). `subarea` points
to the relations of the units inside (a prefecture lists its cities).
These members are not part of the border, and must not go into the
polygon: a `subarea` inside its parent would otherwise be punched out
as a hole.

Besides boundaries, OSM has *place areas*: a closed way or a
multipolygon relation tagged `place=suburb`, `place=neighbourhood`,
`place=village` and so on. They often exist where there is no
boundary, for example for neighbourhoods. The table takes those too.

### Why not put units into the feature index

The feature index (`osm-features.index`) holds the OSM features that
ATP features might match: shops, restaurants, fuel stations. Units
don't belong there. They are not candidates for matching, the index
finds a feature only near its centroid, and the planet's boundaries
would add 4–8 GB to it. A separate table, with simplified polygons, is
about 1 GB.

## Sizes we expect

Measured on five regional extracts (Japan, Brazil Sudeste,
Switzerland, Kenya, Massachusetts) and scaled to the planet's 773,000
`boundary=administrative` relations:

| | Planet estimate |
|---|---:|
| relations, by `admin_level`: 8 / 9 / 10 | 258,000 / 184,000 / 249,000 |
| relations at all other levels | 82,000 |
| full geometry, as WKB (Well-Known Binary, 16 bytes per vertex) | 6–12 GB |
| geometry simplified to 50 m | 0.7–1.4 GB |
| distinct nodes on boundary ways | 180–340 million |

Place areas add about 100,000 relations and a few hundred thousand
closed ways, most of them small. The relation counts are from
[taginfo](https://taginfo.openstreetmap.org/keys/admin_level); the
sizes were measured with a pyosmium script on the extracts, see the
pull request that added this note.

## How the table is built

The planet file is big (about 90 GB), and decompressing it is the
expensive part of reading it. So, as for the street-name index, most
of the work rides along with passes over the planet that `prune`
makes anyway. Only one pass over the ways and one over the relations
are new.

1. **`prune`, relation pass.** Collect the IDs of every unit relation
   (a named `boundary=administrative` relation with an `admin_level`,
   or a named `place` multipolygon), and the IDs of its member ways
   with role `outer`, `inner` or none.
2. **`prune`, way pass.** Keep the IDs of the nodes of those ways, and
   of the nodes of every named, closed `place` way.
3. **`prune`, node pass.** Keep the positions of those nodes
   (`osm-prune.admin-coords`).
4. **`import_osm.admin`, way pass (new).** Turn every member way into a
   line, simplify it with Douglas–Peucker by 5 m, and store it by way
   ID. A way belongs to 3.4 unit relations on average, so simplifying it
   once here saves stitching work later (#1229). A named, closed `place` way becomes a
   unit right away.
5. **`import_osm.admin`, relation pass (new).** For each unit relation,
   stitch its member lines into a polygon with the same
   `GeometryBuilder` that the feature index uses, simplify and grow it,
   cover it with S2 cells (see below), and write it to the table.

The temporary files of steps 2–4 hold the boundary nodes: we expect 3–
5.5 GB for their positions and about as much again for their IDs and
member lines. The workdir's peak, 192 GB in December 2026, should grow
by less than 10 GB.

### Simplification, and growing

A polygon is simplified with the Douglas–Peucker algorithm, which
drops the vertices that lie closer than a tolerance to the line
through their neighbours. The tolerance is 1% of the square root of
the polygon's area, but at least 5 m and at most 200 m. A mahalle of
0.5 km² keeps detail to about 7 m; a municipality of 20 km² to about
45 m; a canton to 200 m.

A simplified border can cut through the original unit, and a feature
in the cut-off part would then not be found in its unit. That is worse
than the opposite mistake, so the simplified polygon is grown outwards
by its tolerance, plus the 5 m by which its member ways were
simplified, plus a margin of 5 m. Since Douglas–Peucker keeps every
dropped vertex within its tolerance of the simplified line, the grown
polygon contains the whole original one: a feature inside a unit is
always found in it. The price is that a feature up to that far outside
a unit, often in the unit next door, is found in both. For checking
and filling in names, a second candidate is harmless.

The buffer keeps sharp corners (miter joins), but it cuts many gentle
corners into two points close together, which would double the
vertices. A second Douglas–Peucker pass with a tolerance of 1 m merges
them again; it moves the border by less than the 5 m margin.

Why Douglas–Peucker and not Visvalingam–Whyatt, which cartographers
tend to prefer because Douglas–Peucker leaves spiky shapes? Growing
needs a bound on how far simplification moved the border, and only
Douglas–Peucker gives one. Visvalingam–Whyatt drops vertices by the
area of the triangle they span: a sliver 1 km long and 2 m wide has
little area and would be cut off. Nobody looks at these polygons, so
the spikes don't matter.

### The S2 covering

To find the units around a point fast, without reading every polygon,
each unit is covered by up to 32 [S2 cells](https://s2geometry.io/devguide/s2cell_hierarchy),
plus 4 for each polygon beyond its first, up to 256 in all.
S2 divides the Earth into a hierarchy of cells: 6 at level 0, each
split into 4 at the next level, down to level 30. Cells of all levels
can be numbered so that a cell and everything inside it form one
contiguous range of numbers.

The `s2` crate can't cover polygons, but it can cover rectangles. So
we cover the bounding box of each polygon of the unit with a few cells,
merge them with S2's cell-union normalization, coarsen them to half the
budget, and then refine them with `geo`. (Until #1229, this started
from the bounding box of the whole unit, which for the United States
and France, whose islands span the globe, gave about 30 cells of level
2 or 3 and no interior ones.)

- A cell whose bounding rectangle doesn't touch the polygon is dropped.
  If no edge of the polygon touches the rectangle, the rectangle lies
  wholly inside or outside it, and its center tells which.
- A cell whose bounding rectangle lies inside the polygon is kept and
  marked *interior*: every point in it is in the unit.
- Any other cell is on the border. While the unit has room for more
  cells, the largest border cell is split into its four children, down
  to level 16 (about 150 m).

The table holds one row per (cell, unit), sorted by cell number.

### Lookup

For a point, take its S2 cell at each level that the table uses, and
binary-search the rows for that cell. A row marked *interior* is a hit
right away; for any other row, test whether the point is inside the
unit's polygon.

The polygon test runs right on the memory-mapped file, without
decoding anything. Coordinates are stored as degrees times 10⁷ in
`i32`, half the size of WKB's `f64`, about 1 cm apart, and the test is
exact integer arithmetic. It is the classic even–odd test: a ray from
the point towards the east crosses the border an odd number of times
if the point is inside. To look at only the edges that the ray can
cross, the polygon's latitude span is cut into bands of equal height,
about one per two edges, and each band lists the edges that reach into
it. The point's band is found by one division; a test then looks at
about 5 edges.

### The antimeridian

`GeometryBuilder` unwraps a polygon across the antimeridian, so that
its longitudes run on beyond ±180° instead of jumping: Fiji comes out
as 177° to 182°. The covering wraps the polygon's bounding box back
into ±180° for the S2 coverer, and relates each cell to the polygon at
its own longitude and 360° east and west. A lookup likewise tries the
point at its longitude and 360° east and west.

The builder lines up every part of a unit with the first member way it
got, which can push longitudes far out: if the United States started
in Guam at 144° E, Puerto Rico would end up at 294°. The table's
`i32` coordinates only reach ±214.7°. So before writing, the unit is
shifted by 360° where that brings it closer to zero, and if it still
doesn't fit, each of its polygons is shifted on its own. A unit that
still doesn't fit is left out and logged, never clamped. A test checks
this on a very coarse copy of the country's OSM polygon, started from
four places.

OSM maps some areas differently: as rings in plain longitude and
latitude, with edges along the ±180° meridians. Antarctica
(relation 2186646) runs along 60° S from 180° to −180°, down the −180°
meridian, back along 85.05° S, and up the 180° meridian. Unwrapping
tears such a ring apart, and the builder leaves open lines. So when
that happens, the member lines are stitched again as they are, at
shared end points without any shifting; if that closes every line,
its result is used instead. A test checks this on a coarse copy of
Antarctica. The build log counts these units as
`relations_stitched_planar`, and units that span all longitudes as
`units_around_pole`. (Antarctica itself is tagged `boundary=continent`,
so it isn't a unit; but claims or other areas there may be mapped the
same way.)

### Corner cases

Even–odd counting needs no special cases for collinear or repeated
vertices, vertical edges, or holes that touch their outer ring;
horizontal edges are dropped, and the half-open test `(y0 > y) != (y1
> y)` counts a vertex at the point's latitude exactly once. A point
right on a border may count either way, which growing makes moot.

Three cases need care, and each has a test. Douglas–Peucker doesn't
preserve topology, so a hole can end up outside its outer ring, or a
ring can cross itself; the buffer in the growing step resolves both.
Overlapping parts of one unit would cancel out under even–odd, so they
are merged, by the buffer or, if it fails, by a union. And a unit at a
pole grows past ±90°, which the covering clamps.

## Trying it on two extracts

Built from the Swiss and Japanese extracts of November 2026 with the
ignored test `admin_extract` in `src/pipeline/osm/admin.rs`. Lookups
were timed on a grid of 160,000 points over the extract, one thread.

| | Switzerland | Japan |
|---|---:|---:|
| units | 3,339 | 25,391 |
| table size | 4.7 MB | 22.2 MB |
| polygon vertices | 232,000 | 781,000 |
| boundary node positions kept by `prune` | 0.83 million | 3.5 million |
| `prune` + `import_osm.admin`, 4 cores | 14 s + 14 s | 48 s + 33 s |
| lookup, mean / p99 | 0.96 / 2.0 µs | 0.89 / 2.8 µs |
| polygon tests per lookup | 5.4 | 1.5 |
| edges looked at per polygon test | 5.1 | 4.0 |

At 0.8–1.4 KB per unit, the planet's 1 million or so units would take
about 1–1.4 GB. A first version stored the polygons as WKB and kept the
last 256 decoded ones per thread: it was slightly larger (5.0 and
21.7 MB) and six to eight times slower (5.6 and 7.0 µs); without the
cache, 26 µs. The cell budget trades table size for speed; with WKB,
16 cells per unit were 10% smaller and 40% slower than 32, and 64
cells 20% larger and 20% faster. For the planet's ATP features, at
about 1 µs each, all lookups together should take well under a CPU
minute.

## File format

`osm-admin-units.table`, memory-mapped by `conflate`. All numbers are
little-endian; arrays start at multiples of 8 bytes.

```text
header (160 bytes): magic "admunit3", then 19 u64s: counts, the bit
  set of the cell levels in use, the version of the name folding, and
  the offsets of the arrays below
units:  per unit, 48 bytes: OSM feature id (u64), polygon offset (u64),
        polygon length (u32), kind (u16), match key count (u16),
        first match key (u32), `name` (u32), `ref` (u32), first
        single-language name (u32), their count (u32), reserved (u32)
hashes: the FNV-1a hashes (u128) of the match keys; each unit's sorted
outputs: per match key, the name that a match gives (u32 string
        index), with its kind in the top two bits
names:  pairs of string indices (u32): language and name, such as
        `fr` and `Bienne`
kinds:  string indices (u32) of the kinds, such as "admin_level=8"
        or "place=suburb"
cells:  row count cell ids (u64), sorted
rows:   row count unit indices (u32), aligned with `cells`; the top
        bit marks an interior cell
starts: string count + 1 byte offsets (u64) into `chars`
chars:  the UTF-8 bytes of all strings
geoms:  the polygons, one after the other, each at a multiple of 8
        bytes
```

Each polygon:

```text
header (32 bytes): bounding box as west, south, east, north (i32),
  vertex count, band count, index width (2 or 4), reserved (u32)
vertices:    longitude, latitude (i32) per vertex; the rings one after
             another, each closed by repeating its first vertex
band starts: band count + 1 indices into `edges`
edges:       per band, the index of the first vertex of each edge that
             reaches into the band; the edge runs to the next vertex
```

Indices are `u16` when they all fit, which on both extracts was every
polygon, and `u32` otherwise. Horizontal edges are left out, since an
eastward ray never crosses one.

### Names

For output, a unit keeps its `name`, its `ref` (see below), and its
names in single languages (`name:fr=Bienne`), as OSM spells them.

For matching, a unit keeps a *match key* for every name it has, of
three kinds:

| Kind | OSM keys |
|---|---|
| current | `name`, `name:<lang>`, `official_name`, `int_name`, and for units at `admin_level` 6 or lower `ref` and `ISO3166-2` |
| alternative | `alt_name`, `short_name`, `loc_name`, `nat_name`, `reg_name` |
| historic | `old_name` |

Each of these may also come in a language (`old_name:fr`), and a value
may list several names, separated by `;` (`alt_name=Bienne;Biel`).

A match key is the name folded by `matchers::street::match_key`:
lowercased, without accents, with Latin letters such as `ł` or `ø`
written in ASCII, and with its words joined by single spaces.
`ZÜRICH`, `Zürich` and `Zurich` all give `zurich`. Chinese and
Japanese words are joined without spaces, so `東京都 千代田区` and
`東京都千代田区` give the same key. In Japanese, `ヶ`, `ヵ`, and `が`
or `か` between kanji give `ケ` (`霞ヶ関`, `霞が関`), and old kanji give
their new forms (`飛驒` and `飛騨`, `澤` and `沢`). A Turkish
neighbourhood whose name ends in `Mahallesi`, `Mah.` or `Mh.` also gets
a key without that word, since addresses often leave it out.

The keys are folded when the table is built, so at query time only the
query needs folding. The table stores only each key's 128-bit FNV-1a
hash, sorted per unit, so a lookup is a binary search over a few
integers, without touching any strings. 64 bits would almost do: with
some 500 keys around a point and 10⁹ queries in a planet run, a false
match would happen about once in 30 million runs. With 128 bits, it is
about 10⁻²⁷ per run, for 8 more bytes per key.
FNV-1a is fixed by its specification; Rust's `DefaultHasher` is not,
and may change between releases. The header records the version of
the folding, `MATCH_KEY_VERSION`, and the table is rebuilt when it
changes.

Each key also says which name a match on it should give: a name in one
language gives itself (`Bienne`); other names give the `name` in their
language, so `old_name:en` gives `name:en`; all else gives the unit's
`name`. So an old name is written as the current one. A unit's code
gives itself: `ref`, or else the `ISO3166-2` code without the country
(`NSW` for `AU-NSW`), since in many countries `addr:state` is that
code rather than the name.

## What the next pipeline run should tell us

`import_osm.admin` and `conflate` log these numbers, so that one run on
the planet shows whether the assumptions above hold.

| Assumption | Logged as |
|---|---|
| about 773,000 boundary relations, plus place areas | `built admin-unit table`: `units`, `units_by_kind` |
| 180–340 million boundary nodes | `collected admin nodes`, `collected admin coordinates` |
| polygons can be built for nearly all relations | `relations_without_geometry` |
| every unit's longitudes fit in `i32` | `units_beyond_max_longitude` (should be 0), `units_around_pole` |
| the table is about 1 GB | `bytes`, `geometry_bytes` |
| the extra passes take about 10 minutes | `import_osm.admin` step timing |
| a lookup takes about a microsecond, with binary search | `admin units: lookups`: `lookup_ns_mean`, `lookup_ns_p50`, `lookup_ns_p99`, `lookup_ns_max` (every 64th lookup is timed) |
| a lookup needs a few polygon tests | `interior_hits`, `polygon_tests` |
| a polygon test looks at a few edges | `edge_tests` per `polygon_tests` |
| growing doesn't add many vertices | `vertices_after_simplify`, `vertices_after_grow` |
| ATP's `addr:city` is the name of a unit, at a level that depends on the country | `admin units: addr:city`: `exact`, `current`, `alternative`, `historic`, `none`, `top_kinds_by_country` |
| ATP's `addr:state` and `addr:province` are the name or `ref` of a unit | `admin units: addr:state`: same fields |

`top_kinds_by_country` lists, for the 40 countries with the most ATP
features that have `addr:city`, the three kinds of unit that carry that
name most often. `CH:10500:admin_level=8:9120:place=suburb:310` would
say: 10,500 Swiss features have `addr:city` and some unit around them;
for 9,120 of them, a municipality has that name, and for 310 a
suburb. Countries are separated by `;`. This is the per-country table
that #1188 needs.

## Measured on the planet (v0.9.9, December 2026)

The v0.9.9 run of 2026-12-14 (planet 2026-12-07, ATP run
`2026-12-05-13-32-33`) logged:

| Assumption | Expected | Measured |
|---|---|---|
| units | about 773,000 boundary relations, plus place areas | 1,044,733 units from 819,167 relations and 227,762 closed `place` ways; `admin_level` 8 / 9 / 10: 252,390 / 181,473 / 229,048 |
| boundary nodes | 180–340 million | 159.4 million |
| node IDs and positions kept by `prune` | 3–5.5 GB for positions | 1.3 GB of IDs, 2.6 GB of positions; member lines 2.6 GB |
| polygons for nearly all relations | | 2,196 relations without geometry (0.27%); 20 logged as "could not build a polygon" |
| longitudes fit in `i32` | 0 beyond | 0 beyond; 13 units around a pole; 198 relations stitched along the antimeridian |
| table size | about 1 GB | 1.22 GB, of which 0.76 GB geometry |
| growing adds few vertices | | 262.7 million vertices before simplifying, 53.77 million after, 53.94 million after growing (+0.3%) |
| the workdir's peak grows by less than 10 GB | | by 5.9 GB, from 192.2 to 198.1 GB |
| the extra passes take about 10 minutes | | `import_osm.admin` took **84 minutes**, and `import_osm.prune` 18 minutes more than in v0.9.8 (50 against 32) |
| a lookup takes about a microsecond | | mean 25 µs, p50 16 µs, p99 0.5 ms, max 26 ms; 5.7 million lookups, so about 2.5 CPU minutes in all |
| a lookup needs a few polygon tests | | 8.6 polygon tests per lookup, 5.2 edges per test, 5.4 units found per lookup |

So the table and the disk are as planned, but the time is not.
`import_osm.admin` is eight times slower than expected, and lookups
25 times slower than on the Swiss and Japanese extracts.

## Measured on the planet (v0.9.10, December 2026)

*[#1229](https://github.com/brawer/osmdiffs/issues/1229).*

Timing all 2,924 unit relations of the Swiss extract showed where the
84 minutes went: 81% into assembling polygons, almost all of it in
two loops that were quadratic in a ring's vertices (geo 0.33's
polygon validity check and the duplicate-ring key), and 15% into the
covering. v0.9.10 fixes both loops
([#1233](https://github.com/brawer/osmdiffs/pull/1233), then geo 0.34
in [#1235](https://github.com/brawer/osmdiffs/pull/1235)), covers each
polygon of a unit on its own
([#1234](https://github.com/brawer/osmdiffs/pull/1234)), simplifies
every member way once before stitching
([#1236](https://github.com/brawer/osmdiffs/pull/1236)), and drops the
2,000-coordinate cap of the geometry builder, so large units keep
their detail ([#1237](https://github.com/brawer/osmdiffs/pull/1237),
[#1239](https://github.com/brawer/osmdiffs/pull/1239)).

The v0.9.10 run of 2026-12-17 had the same inputs as v0.9.9 (planet
2026-12-07, the same ATP run) and logged:

| | v0.9.9 | v0.9.10 |
|---|---|---|
| `import_osm.admin` | 83.8 minutes | **10.7 minutes** |
| `import_osm.prune` | 50.0 minutes | 57.0 minutes |
| vertices before simplifying / after / after growing | 262.7 / 53.8 / 53.9 million | 211.2 / 72.0 / 64.5 million |
| member lines | 2.60 GB | 1.38 GB |
| table | 1.22 GB, 0.76 GB geometry, 28.41 million rows | 1.38 GB, 0.91 GB geometry, 28.79 million rows |
| relations without geometry | 2,196 | 2,230 |
| relations stitched along the antimeridian | 198 | 336 |
| workdir peak | 198.1 GB | 199.2 GB |
| lookup mean / p50 / p90 / p99 / max | 25 µs / 16 µs / 66 µs / 0.5 ms / 26 ms | 20 µs / 8 µs / 33 µs / 0.26 ms / 184 ms |
| polygon tests per lookup | 8.6 | 7.8 |
| edge tests | 256.5 million | 222.6 million |

The step now takes the 10 minutes it was planned for. The table is
13% larger because the big units keep more of their vertices. Lookups
got faster but are still about 20 times slower than on the extracts.
With 5.7 million lookups, that is about 2 CPU minutes per run, so it
doesn't matter for the run time yet. It will once more columns depend
on the lookups.

Many other steps of this run were 1.3–1.5 times slower than in
v0.9.9, on the same inputs and including ones whose code didn't
change, so the host was probably slower too (see [`PRODUCTION.md`](../PRODUCTION.md)). The 10.7 minutes
may be an overestimate.

For `addr:city`, 2,331,769 ATP values are the exact name of a unit
around the feature, 980,822 its current name in another form, 56,456
an alternative and 1,416 a historic name, and 915,163 name no unit.
For `addr:state` and `addr:province` together: 2,407,311 exact,
205,833 current, 53,732 alternative, 2,638 historic and 304,198 none.
The conventions that OSM uses for `addr:state` are in
[`2026-12-13-state-conventions.md`](2026-12-13-state-conventions.md).

## Normalizing `addr:city`

*December 2026, [#1188](https://github.com/brawer/osmdiffs/issues/1188).*

The `address` column now carries `addr:city`, spelled as OSM's own
addresses spell the city around the feature, whenever ATP gives
`addr:city` and the column is filled. The edits and the tiles take it
in place of ATP's value (`osm_ready_tags`).

### Which unit is the city

The planet run showed that the kind of unit that ATP's city names
depends on the country, and the issue proposed a table by country.
But the convention also differs within countries: Berlin is a state
(`admin_level=4`) where the rest of Germany uses municipalities
(`8`); Turkey uses the province (`4`) and puts the district into
`addr:district`; in Greater London, OSM's `addr:city` is the post town
`London`, which names Greater London (`5`), and
the boroughs (`8`) are rarely used. A table by country would get
these wrong. So, as for the state conventions (#1185), `conflate`
learns from OSM's own features, in the same pass over the feature
index (`osm_addresses::learn`). For every OSM feature with `addr:city`,
it looks up the units at its centroid and counts, unit by unit:

- `inside`: features with `addr:city` that lie in the unit;
- `named`: those whose `addr:city` names the unit, by exact name,
  `ref` or `name:<lang>`, or by match key. If a value names several
  units (the city and the canton of Zürich), the most local boundary
  wins, then any boundary over a place area;
- the spellings of those values, with counts.

A unit's *share* is `named / inside`, once at least 10 features lie in
it. Berlin's is close to 1; Charlottenburg's, Germany's or a London
borough's is close to 0.

### The rules

For ATP's `addr:city`, `CityNames::normalize` finds the unit that it
names, the same way, and then:

1. If OSM rarely uses that unit (share below 5%), as for a Berlin
   district or a London borough, the most local *larger* unit around
   the feature with a share of at least 50% gives the name: `Berlin`
   for `Berlin-Neukölln`, `London` for `Ealing`, `İstanbul` for
   `FATİH`. Most local, because polygons are grown by up to 200 m,
   so a village just outside Berlin is found in Berlin too. A city for
   a value that names its state is never taken: ATP's value may then be
   a postal town.
2. Otherwise, ATP's value stays if at least 3 OSM features, and at
   least 10% of those that name the unit, spell it that way: both
   `Zurich` and `Zürich` are in use in Zürich, and in a bilingual city
   both languages would be. Else the spelling that most of them use is
   taken, if at least 3 do: `SAO PAULO` and `Sao Paulo` become `São
   Paulo`, `Geneva` becomes `Genève`.
3. Without such OSM features, a historic name gives the current one,
   and other case or accents give the unit's name (`OERLIKON` gives
   `Oerlikon`). Other differences stay as written, since without
   evidence we can't tell: `Stalden VS` (the Swiss postal name) is not
   turned into `Stalden (VS)`, the municipality's `name`.
4. If no unit is named, the place nodes of `osm-places.table` are
   tried, cities and towns within about 18 km, other places within
   about 2 km. They fix only case and accents (`BASEL` gives `Basel`);
   a node that has the value as another name confirms it as written.
   The first version also took the node's `name` for any of its names,
   which turned `Barnet` into `Chipping Barnet` and `Le Châble VS`
   into `Le Châble`, where OSM's addresses agree with ATP.
5. Otherwise the column has no `addr:city`, and ATP's own value stays
   in the tiles and edits.

In Switzerland, the result loses the canton that tells places of the
same name apart: `Stalden VS` and `Stalden (VS)` give `Stalden`,
`Pfäffikon (SZ)` gives `Pfäffikon`. The codes are those of the 26
cantons, after a space or `/` or in brackets at the end. On the Swiss
extract, this changes 1,636 of the 38,227 cities in the column
(`Reinach BL`, `Wetzikon ZH`, `Carouge GE`). OSM's own addresses
often keep the canton: 382 of the 6,246 matched OSM features with a
city have one, so exact agreement with them falls from 93.6% to
90.2%, while ignoring the canton on both sides it rises to 96.1%.

If ATP's city has a canton, as in `Stalden (VS)` or `Wil SG`, the
column also gets it as `addr:state=VS`, unless ATP has an `addr:state`
of its own, and only if the feature lies in the canton of that `ref`.
`Stalden` alone gives no `addr:state`. On the Swiss extract, 1,548 of
the cities in the column came with a canton, and 393 of those features
had no `addr:state`, so they get one. OSM itself rarely tags
`addr:state` in Switzerland (1 of their matched OSM features has it).
The log line `admin units: ATP addr:city normalized` counts
`canton_state`, and `canton_elsewhere` for a canton the feature isn't
in.

A value written without umlauts, such as `ZUERICH` or `Duedingen`, is
also tried with `ue`, `oe` and `ae` read as `ü`, `ö` and `ä`, if it
names nothing otherwise.

### What gets logged

- `admin units: learned addr:city from OSM`: values, matched, units
  with a share of at least 50% (`units_city`) and below 5%
  (`units_rare`), and `elapsed_ms` of the shared pass; then `admin
  units: OSM addr:city in XX` with the kinds of unit named, for 40
  countries.
- `admin units: ATP addr:city normalized`, and `... in XX` for 40
  countries: the outcome (`how`: `same`, `respelled`, `larger_unit`,
  `place_node`, `rare_unit`, `unknown`, `no_units`), agreement with
  the matched OSM feature before and after (`osm_same_before`,
  `osm_same_after`, over all ATP features with `addr:city`, not only
  those with an `address`), and the most common rewrites.

### Evaluation

Seven regional runs with the ATP run of 2026-12-05. The measure is
agreement with the `addr:city` of the matched OSM feature, for rows
whose `address` has a city and whose OSM feature has one. "Fixed" are
values that the rules changed to OSM's; "worse" are values where ATP
agreed with OSM and the rules changed it.

| region | rows | agree before | after | fixed | worse |
|---|---:|---:|---:|---:|---:|
| Switzerland | 6,246 | 5,526 (88.5%) | 5,846 (93.6%) | 321 | 1 |
| Berlin | 2,690 | 2,535 (94.2%) | 2,682 (99.7%) | 147 | 0 |
| Greater London | 4,679 | 3,439 (73.5%) | 3,838 (82.0%) | 399 | 0 |
| Massachusetts | 5,907 | 5,092 (86.2%) | 5,638 (95.4%) | 546 | 0 |
| Brazil Sudeste | 1,330 | 416 (31.3%) | 1,301 (97.8%) | 885 | 0 |
| Turkey | 1,591 | 324 (20.4%) | 1,373 (86.3%) | 1,050 | 1 |
| Japan | 0 | | | | |

Japan has no `address` column, since Japanese ATP addresses rarely
name a street. Over all its ATP features, the log line `admin units:
ATP addr:city in JP` counts agreement with the matched OSM feature
going from 3,963 to 4,114 of 6,347: `Osaka` becomes `大阪市`, `Kyoto`
`京都市`, through the units' English names and the spelling OSM's
features use. Switzerland is with the umlaut reading; the other
regions ran before it was added, which should matter only in Berlin.

The single worse case in Switzerland is `Holderbank` → `Holderbank AG`,
which most OSM features there use; in Turkey `Istanbul` → `İstanbul`,
where one OSM feature lacks the dotted İ. Where the rules change a
value and still disagree with OSM, the ATP feature is mostly in
another town than its matched OSM feature claims (`Zurich` for a shop
that OSM puts in `Wallisellen`), or OSM's value is itself unusual
(`Keçiören/Ankara`, `São paulo`).

What changes, by region: in Massachusetts, Brazil and Turkey, mostly
letter case and accents (`BOSTON`, `SAO PAULO`, `İSTANBUL`); in
London, case plus boroughs and districts to `London`; in Berlin,
`BERLIN` and districts such as `Berlin-Neukölln` to `Berlin`; in
Turkey, 3,584 districts (`FATİH`, `Nilüfer`) to their province. In the
Berlin extract, `Gosen` (in Brandenburg) also went to `Berlin`,
because the extract cuts off the boundary of its municipality
`Gosen-Neu Zittau`; on the planet, that more local unit would win.

### Compared with libpostal

On the same rows, libpostal (its `expand_address` with the toponym
component) was asked whether ATP's and OSM's values are the same
place:

| region | ATP ≠ OSM | we fix | libpostal: same | both | only we | only libpostal |
|---|---:|---:|---:|---:|---:|---:|
| Switzerland | 1,010 | 321 | 341 | 283 | 38 | 58 |
| Berlin | 633 | 147 | 134 | 132 | 15 | 2 |
| Greater London | 1,585 | 399 | 360 | 353 | 46 | 7 |
| Massachusetts | 845 | 546 | 565 | 546 | 0 | 19 |
| Brazil Sudeste | 931 | 885 | 903 | 885 | 0 | 18 |
| Turkey | 1,396 | 1,050 | 818 | 788 | 262 | 30 |

libpostal only says whether two strings may mean the same; its
output is lower-case and transliterated (`sao paulo`), so it can't
give OSM's spelling, which is what the column needs. Where it says
"same" and we change nothing, most cases are ATP values in capitals
outside the extract (`NASHUA`, `RICKMANSWORTH`), where we find no
unit; German values without umlauts (`ZUERICH`, `DUEDINGEN`), which
the umlaut reading now handles; and Swiss abbreviations such as `b.`
for `bei`. Where only we fix, the value names a district (`Camden`,
`Berlin-Neukölln`, `KAĞITHANE`) or another language (`Geneva`,
`Berne`, `Berlino`): libpostal doesn't know that these are London,
Berlin, İstanbul, Genève and Bern.

### The city of a one-line address

For a feature without `addr:city`, the city now comes from its
one-line address (`addr:street`, `addr:street_address` or `addr:full`,
as for the street), if the line has a comma or semicolon
(`CityNames::city_in_line`). The candidates are the parts after the
first comma, last first, each also cut at ` - ` and `/`, without
words that hold digits (postcodes), and then also without a trailing
two-letter code (`Boston MA`). So `Spitalgasse 2, 8001 Zuerich,
Schweiz` gives `Schweiz`, then `Zuerich`. A line names many places
that aren't its city, such as malls, neighbourhoods (`Jardim
Sulacap`), states and countries, so the rules are stricter than for
`addr:city`:

1. First, the first candidate that names a unit with a share of at
   least 50%, spelled as for `addr:city`, or a unit that OSM rarely
   uses inside such a unit, which gives the larger one (`Charlottenburg`
   gives `Berlin`). A unit without enough OSM features for a share
   never counts.
2. Only then a city or town node (not a suburb or village). `676 Main
   Street, Reading, Boston, Massachusetts` is in the unit Reading,
   not in Boston, which is a city node 18 km away.
3. Last, a unit that OSM doesn't use for `addr:city`, if a city or
   town node has its name too, the most local first. `Route de Meyrin
   127, 1219 GENEVA` lies in Vernier, outside the city of Geneva, so
   `GENEVA` names only the canton; the city node `Genève`, whose
   `name:en` is `Geneva`, gives `Genève`.
4. A place node found by another of its names (`name:en`, `alt_name`)
   gives its `name`: `GENEVA` gives `Genève`, `Biel` gives
   `Biel/Bienne`. But the node's name without the words in front
   stays, as OSM uses those too (`Barnet` for `Chipping Barnet`,
   `Westminster` for `City of Westminster`). A value in capitals that
   a node spells differently but with the same letters (`HAUTE-NENDAZ`
   for `Haute Nendaz`) gives no city. This also applies to
   `addr:city`, which before kept `GENEVA` and `HAUTE-NENDAZ`.

In Switzerland, the canton of the piece that named the city goes to
`addr:state`, as for `addr:city`: `9500 Wil SG` gives `Wil` and `SG`.

Measured on the same regional runs, for lines with a comma and no
`addr:city` in ATP, whose matched OSM feature has `addr:city`, and
ignoring case, accents and Swiss cantons. libpostal is its parser's
`city`, on the same lines:

| region | lines | with a city | right | libpostal: with a city | right |
|---|---:|---:|---:|---:|---:|
| Switzerland | 1,429 | 1,133 | 74 of 78 (95%) | 1,353 | 65 of 83 (78%) |
| Berlin | 991 | 983 | 166 of 166 (100%) | 990 | 167 of 168 (99%) |
| Greater London | 16,729 | 15,793 | 1,831 of 1,925 (95%) | 16,115 | 1,750 of 1,972 (89%) |
| Massachusetts | 342 | 309 | 57 of 60 (95%) | 335 | 55 of 63 (87%) |
| Brazil Sudeste | 2,353 | 1,073 | 140 of 140 (100%) | 1,725 | 147 of 170 (86%) |
| Turkey | 273 | 179 | 23 of 23 (100%) | 139 | 11 of 22 (50%) |

So the rules find a city for fewer lines than libpostal, but are
right more often. Our wrong ones are mostly Boston neighbourhoods
(`Allston` where OSM says `Boston`, and the other way round), and in
London post towns that are only place nodes, such as `Orpington,
Greater London`, which gives `London` because Greater London is a
unit. libpostal's wrong ones are districts (`Walthamstow` for
`London`), shop words (`LOJA`, `street`), counties (`Essex`), and
several parts run together (`çerkezköy/tekirdağ`). The log has
`admin units: city from one-line address normalized` and `... in XX`,
like the lines for `addr:city`.

## Not in this step

- The `address` column doesn't change yet. Normalising `addr:city`
  has since been done: see "Normalizing `addr:city`" above. So has
  finding Turkish neighbourhoods by containment, as a fallback to the
  neighbourhood-name index; it adds 108 on the Turkey extract, and
  can't replace the index (see "Neighbourhoods" in
  [`2026-12-11-address-formats.md`](2026-12-11-address-formats.md)).
  Filling `addr:province` is left to #1185. Recognising places in
  one-line addresses has since been done (#1198): see "Postcodes and
  places" in
  [`2026-12-11-address-formats.md`](2026-12-11-address-formats.md).
- Streets that OSM maps as relations, such as squares
  (`type=multipolygon` with `highway=pedestrian` or `place=square`),
  were missing from the street-name index. This was fixed in
  [#1215](https://github.com/brawer/osmdiffs/pull/1215), through
  `prune`'s relation pass rather than the unit relation pass. The
  v0.9.9 planet run indexed 15,404 such relations with 34,865 member
  ways, not the 58,000 estimated here: only named ones count.
  Comparing v0.9.9's `conflated.parquet` with v0.9.8's (same ATP
  run), 345 ATP addresses with a structured `addr:street` found their
  street for the first time, nearly all of them squares
  (`Elämänaukio`, `Place de la Mairie`, `Sechseläutenplatz`,
  `Lindenplatz`, `Marktplatz`), most in France, Germany, Switzerland
  and Finland. More squares were found from one-line addresses, but
  those can't be told apart from the effect of the new splitting
  rules.
- The feature index's own relation assembly ignored member roles. It
  doesn't keep boundaries, but a kept relation with a `subarea` member
  would get a hole. [#1216](https://github.com/brawer/osmdiffs/pull/1216)
  fixed this. On the planet it matters little: of the 20,648
  relations in both the v0.9.8 and v0.9.9 `conflated.parquet` with
  the same version, 53 changed geometry, and only 9 of these have a
  member that isn't `outer`, `inner` or role-less (mostly `label` and
  `entrance / exit`). The others most likely changed because their
  member ways were edited.
