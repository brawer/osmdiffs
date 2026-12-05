# Deletion candidates in the context layer

For [#1110](https://github.com/brawer/osmdiffs/issues/1110), the `context` layer of `edits.pmtiles` gets a third kind,
`deletion_candidate`: every row of `conflated.parquet` without an AllThePlaces side, drawn at the OpenStreetMap feature
(see [`EDITS_TILES.md`](../outputs/EDITS_TILES.md#the-context-layer)). Until the edits step suggests deleting some
([#1044](https://github.com/brawer/osmdiffs/issues/1044)), that is all of them. This note measures what they cost on
the planet.

**Result:** 186,542 points, which make the overview 8.6 MB larger (116 MB to 125 MB) and the detail 31 MB larger (545
MB to 576 MB). No tile comes near tippecanoe's 500 KB limit, so neither pass drops anything.

## How we measured

From `conflated.parquet` of the 2026-11-23 planet run (`conflated-20261123-05bf760d.parquet`), we wrote the overview
and detail lines of every deletion candidate with `edits_context`, and id-tagging-schema 7.3.0 for `class` and
`icon`: 186,542 points, none left out for lack of a position. By rule:

| rule | points |
|---|---:|
| `wikidata` | 173,350 |
| `name` | 11,815 |
| `swiss_transit_id` | 1,204 |
| `swiss_transit_stop` | 173 |

By class: 71,990 `shopping`, 49,381 `services`, 30,615 `infrastructure`, 25,188 `food`, 4,869 `health`, 2,771
`lodging`, 1,720 `leisure`, and 8 without a class.

For the other kinds, we took every `context` point, one per `fid`, from the z14 tiles of `edits.pmtiles` of the same
run (`edits-20261123-b1ccaabf.pmtiles`): 2,987,286 points, as in
[the measurement of the start zoom](2026-12-03-context-min-zoom.md). For the overview we kept `kind`, `class` and
`importance`; for the detail, every property. We then built both passes as `tiles::render_tiles` does, with
Tippecanoe 2.49.0, once with those points and once with the deletion candidates added:

```sh
tippecanoe --read-parallel --force -Z10 -z12 -r 1 --drop-densest-as-needed \
  --named-layer=context:context.jsonl --output overview.pmtiles
tippecanoe --read-parallel --force -Z13 -z14 -r 1 --drop-densest-as-needed \
  --named-layer=context:context-detail.jsonl --output detail.pmtiles
```

## Results

| pass | without | with deletion candidates | added | largest tile without | largest tile with |
|---|---:|---:|---:|---:|---:|
| overview (z10–12) | 116.0 MB | 124.7 MB | +8.6 MB | 163 KB (10/518/352) | 175 KB (10/518/352) |
| detail (z13–14) | 544.6 MB | 575.7 MB | +31.0 MB | 157 KB (13/4149/2817) | 162 KB (13/4149/2817) |

The largest tile at z11 grows from 136 KB to 144 KB, at z12 from 59 KB to 62 KB, and at z14 from 51 KB to 52 KB.
Joined with the `edits` layer, whose largest z10 tile with `context` was 224 KB, the largest joined tile stays far
under 500 KB.

Built alone, the deletion candidates would take 19 MB for the overview and 62 MB for the detail, over twice what they
add in the shared passes: they are spread thinly over many tiles, and alone each tile pays its own overhead.

On a machine with 4 cores, the overview took 59 s instead of 54 s, and the detail 2 min 29 s instead of 2 min 15 s.
Writing the lines adds little to `extract_edits_context`, which already reads every row of `conflated.parquet`.
