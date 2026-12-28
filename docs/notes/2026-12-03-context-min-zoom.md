# Starting the context layer below z10

The `context` layer of `edits.pmtiles` (the AllThePlaces features that led to no edit; see
[`EDITS_TILES.md`](../outputs/EDITS_TILES.md#the-context-points)) starts at z10, so from z0 to z9 the edits map shows
only edits. `conflated.pmtiles` shows its rows from z4 on, so one can see at country scale where AllThePlaces is
matched and where it is missing. For [#1111](https://github.com/brawer/osmdiffs/issues/1111), we measured what it
would cost to start `context` at z4 or z6 instead, in its own Tippecanoe pass as today, with
`--drop-densest-as-needed`.

**Decision: keep z10.** Below z7, the layer is thinned to a fraction of its points, and from z4 to z8 the joined tiles
grow to up to 868 KB, far over the 500 KB that every pass keeps its own tiles under. A country-scale picture of where
AllThePlaces is matched belongs on the spider pages, which can draw one spider's features in full, as #1111 suggests,
rather than in a global tileset that has to thin them.

## How we measured

From `edits.pmtiles` of the 2026-11-23 planet run (`edits-20261123-b1ccaabf.pmtiles`), we took every `context`
point with its `kind`, `class` and `importance` from the z14 tiles, one per `fid`: 2,987,286 points. (`EDITS_TILES.md`
gives 3.06 million, measured on a local run without unhealthy spiders.) We then built the overview of the layer with
Tippecanoe 2.79.0, as the pipeline does, but from z4, z6 or z10 to z12:

```sh
tippecanoe --read-parallel --force -Z$start -z12 -r 1 --drop-densest-as-needed \
  --named-layer=context:context.jsonl --output ctx-z$start.pmtiles
```

and joined each with the `edits` layer of the published archive from z0 to z12, with `tile-join --no-tile-size-limit`
as in `tiles::join_tiles`. The importance filter of the edits keeps every feature from z4 on, so it makes no
difference here; the run leaves it out. The z10 build is 116 MB, close to the 119 MB in `EDITS_TILES.md`, so the
points taken from the tiles stand in well for the pipeline's own. A point counts as surviving at a zoom when it lies
inside a tile at that zoom, not only in a neighbor's buffer.

## Results

| start zoom | overview of `context` | joined z0–12 | added | largest joined tile | joined tiles over 500 KB |
|---|---:|---:|---:|---:|---:|
| z10 (today) | 116 MB | 287 MB | — | 224 KB (z10) | 0 |
| z6 | 181 MB | 349 MB | +62 MB | 868 KB (z7) | 11 (z6–8) |
| z4 | 188 MB | 355 MB | +69 MB | 864 KB (z5) | 17 (z4–8) |

Tippecanoe takes 107 s for the overview from z4 and 98 s from z6, against 83 s from z10, and `tile-join` 13 s and
9 s more, on a machine with 4 cores.

The tiles at a given zoom are the same whichever zoom the pass starts at, so the z4 build gives each zoom's numbers:

| zoom | `context` points | share | added size | largest joined tile | largest tile today |
|---|---:|---:|---:|---:|---:|
| z4 | 252,681 | 8.5% | 1.5 MB | 838 KB (4/8/5) | 424 KB |
| z5 | 760,377 | 25% | 4.6 MB | 864 KB (5/16/10) | 435 KB |
| z6 | 1,524,635 | 51% | 9.2 MB | 857 KB (6/56/25) | 437 KB |
| z7 | 2,987,243 | 100% | 15.8 MB | 868 KB (7/113/50) | 457 KB |
| z8 | 2,987,186 | 100% | 17.5 MB | 658 KB (8/227/100) | 360 KB |
| z9 | 2,987,152 | 100% | 19.9 MB | 463 KB (9/454/201) | 263 KB |

- **No edits are dropped.** Every one of the 311,706 tiles from z0 to z12 has the same number of `edits` features in
  each joined archive as in the edits' own pass. That follows from the separate passes: Tippecanoe thins each layer in
  its own pass, and `tile-join --no-tile-size-limit` keeps all of both.
- **But the joined tiles are too large.** The context pass fills its densest tiles up to Tippecanoe's 500 KB limit, as
  the edits' pass does, so where both are dense, over western Europe, the joined tile is the sum: 838 KB at z4 to 868
  KB at z7. A map downloads these at every pan over Europe. To keep them under 500 KB, the context pass would have to
  keep its tiles to a fraction of the limit, and so thin the layer further.
- **The coarse zooms show only a fraction.** `--drop-densest-as-needed` keeps 8.5% of the points at z4, 25% at z5 and
  51% at z6, and drops them where they are densest. For a picture of where AllThePlaces is matched or missing, that is
  the wrong kind of thinning: it evens out the density that the picture is meant to show. The edits are thinned the
  same way, but there the coarse zooms only need to show that edits exist, and by importance.
- From z7 on, every point survives, and the cost is in size alone. **z9** would be the earliest start whose joined
  tiles stay under 500 KB, at 463 KB with little room to grow, for 20 MB more; it would gain one zoom level, a tile
  of about 80 km instead of 40 km, which shows a region rather than a country.

So the start stays at z10, and the country-scale coverage picture is left to the spider pages, where one spider's
features fit without thinning.
