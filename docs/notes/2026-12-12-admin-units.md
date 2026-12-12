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
   line, and store it by way ID. A named, closed `place` way becomes a
   unit right away.
5. **`import_osm.admin`, relation pass (new).** For each unit relation,
   stitch its member lines into a polygon with the same
   `GeometryBuilder` that the feature index uses, simplify it, cover it
   with S2 cells (see below), and write it to the table.

The temporary files of steps 2–4 hold the boundary nodes: we expect 3–
5.5 GB for their positions and about as much again for their IDs and
member lines. The workdir's peak, 192 GB in December 2026, should grow
by less than 10 GB.

### Simplification

A polygon is simplified with the Douglas–Peucker algorithm, which
drops the vertices that lie closer than a tolerance to the line
through their neighbours. The tolerance is 1% of the square root of
the polygon's area, but at least 5 m and at most 200 m. A mahalle of 0.5 km² keeps detail to about 7 m; a
municipality of 20 km² to about 45 m; a canton to 200 m. Neighbouring
units are simplified independently, so a point within the tolerance of
a border may be found in both units, or in neither. For finding names,
that doesn't matter.

### The S2 covering

To find the units around a point fast, without reading every polygon,
each unit is covered by up to 32 [S2 cells](https://s2geometry.io/devguide/s2cell_hierarchy).
S2 divides the Earth into a hierarchy of cells: 6 at level 0, each
split into 4 at the next level, down to level 30. Cells of all levels
can be numbered so that a cell and everything inside it form one
contiguous range of numbers.

The `s2` crate can't cover polygons, but it can cover rectangles. So
we start from the S2 covering of the unit's bounding box (at most 16
cells), and then refine it with `geo`:

- A cell whose bounding rectangle doesn't touch the polygon is dropped.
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

Decoding a polygon from the table costs more than testing it, so each
thread keeps the last 256 decoded polygons. `conflate` works through
the features in spatial order, so neighbouring features mostly need
the same few polygons.

## Trying it on two extracts

Built from the Swiss and Japanese extracts of November 2026 with the
ignored test `admin_extract` in `src/pipeline/osm/admin.rs`. Lookups
were timed on a grid of 160,000 points over the extract, one thread.

| | Switzerland | Japan |
|---|---:|---:|
| units | 3,339 | 25,391 |
| table size | 5.0 MB | 21.7 MB |
| boundary node positions kept by `prune` | 0.83 million | 3.5 million |
| `prune` + `import_osm.admin`, 4 cores | 18 s + 22 s | 69 s + 48 s |
| lookup, mean / p99 | 5.6 / 19.6 µs | 7.0 / 27.7 µs |
| polygon tests per lookup | 5.3 | 1.5 |

At 0.9–1.5 KB per unit, the planet's 1 million or so units would take
1–1.5 GB. The cell budget trades table size for speed: on the Swiss
extract, 16 cells per unit made a 4.5 MB table and 8.0 µs lookups; 64
cells, 6.1 MB and 4.4 µs. Without the polygon cache, a lookup took
26 µs. For the planet's ATP features, at about 6 µs each, all lookups
together should take a few CPU minutes.

Most hits still need a polygon test, because the covering's interior
cells are small. That is fine at these speeds. If the planet run shows
otherwise, a polygon test without decoding, or a larger budget for
large units, would help.

## File format

`osm-admin-units.table`, memory-mapped by `conflate`. All numbers are
little-endian; arrays start at multiples of 8 bytes.

```text
header (128 bytes): magic "admunit0", then 15 u64s: unit count,
  row count, string count, kind count, bit set of the cell levels
  in use, and the offsets of the arrays below
units:  per unit, 32 bytes: OSM feature id (u64), geometry offset (u64),
        geometry length (u32), kind (u16), reserved (u16),
        first name (u32), name count (u32)
names:  string indices (u32): each unit's names, its `name` first
kinds:  string indices (u32) of the kinds, such as "admin_level=8"
        or "place=suburb"
cells:  row count cell ids (u64), sorted
rows:   row count unit indices (u32), aligned with `cells`; the top
        bit marks an interior cell
starts: string count + 1 byte offsets (u64) into `chars`
chars:  the UTF-8 bytes of all strings
geoms:  the simplified polygons, as WKB, one after the other
```

A unit's names are its `name`, its names in single languages
(`name:fr`, `name:sr-Latn`), `short_name`, `official_name`, and for
units at `admin_level` 6 or lower, such as states and provinces, its
`ref` (`SP`, `ZH`).

## What the next pipeline run should tell us

`import_osm.admin` and `conflate` log these numbers, so that one run on
the planet shows whether the assumptions above hold.

| Assumption | Logged as |
|---|---|
| about 773,000 boundary relations, plus place areas | `built admin-unit table`: `units`, `units_by_kind` |
| 180–340 million boundary nodes | `collected admin nodes`, `collected admin coordinates` |
| polygons can be built for nearly all relations | `relations_without_geometry` |
| the table is about 1 GB | `bytes`, `geometry_bytes` |
| the extra passes take about 10 minutes | `import_osm.admin` step timing |
| a lookup takes a few microseconds, with binary search | `admin units: lookups`: `lookup_ns_mean`, `lookup_ns_p50`, `lookup_ns_p99`, `lookup_ns_max` (every 64th lookup is timed) |
| a lookup needs a few polygon tests | `interior_hits`, `polygon_tests` |
| ATP's `addr:city` is the name of a unit, at a level that depends on the country | `admin units: addr:city`: `exact`, `folded`, `none`, `top_kinds_by_country` |
| ATP's `addr:state` and `addr:province` are the name or `ref` of a unit | `admin units: addr:state`: same fields |

`top_kinds_by_country` lists, for the 40 countries with the most ATP
features that have `addr:city`, the three kinds of unit that carry that
name most often. `CH:10500:admin_level=8:9120:place=suburb:310` would
say: 10,500 Swiss features have `addr:city` and some unit around them;
for 9,120 of them, a municipality has that name, and for 310 a
suburb. Countries are separated by `;`. This is the per-country table
that #1188 needs.

## Not in this step

- The `address` column doesn't change yet. Normalising `addr:city`,
  filling `addr:province`, Turkish neighbourhoods by containment, and
  recognising places in one-line addresses come next, guided by the
  logs.
- Streets that OSM maps as relations, such as squares
  (`type=multipolygon` with `highway=pedestrian` or `place=square`,
  about 58,000 on the planet), are still missing from the street-name
  index. The unit relation pass could pick them up later.
- The feature index's own relation assembly still ignores member
  roles. It doesn't keep boundaries, so this hasn't mattered, but a
  kept relation with a `subarea` member would get a hole.
