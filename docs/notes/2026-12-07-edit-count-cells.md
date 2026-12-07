# Counting the edits in view

The edits map shows how many edits of each class are in view. It
counted the dots that it drew, but the overview of `edits.pmtiles`
(z0–12) leaves out edits. At z0–3 it shows only the most important
ones, and up to z7 `--drop-densest-as-needed` thins out the densest
tiles. So the counts were far too low whenever the map was zoomed
out. From z13 on, the detail has every edit, and the counts were
right.

**Result:** a new layer, `edit_count_cells`, from z0 to z12, has one point
for each grid cell with edits, with how many edits of each class are
in it (see
[`EDITS_TILES.md`](../outputs/EDITS_TILES.md#the-edit-count-cells)). On the
2026-12-02 planet run, it adds 48 MB to `edits.pmtiles`, about 3%.
Its largest tile is 5.7 KB, and building it takes about 70 s.

## Options

We considered four ways to count every edit:

1. **A layer of per-cell counts**, built in a tippecanoe pass that
   never drops anything, as `spider_cells` in `conflated.pmtiles`
   ([#949](https://github.com/brawer/osmdiffs/issues/949)). The sums
   are exact. The only error is at the edge of the view, where a cell
   counts fully or not at all.
2. **Tippecanoe's `--accumulate-attribute`**, which adds a count of
   each dropped edit onto an edit that tippecanoe keeps. But the
   importance filter (`-j`) removes edits before tippecanoe could add
   them anywhere, so z0–3 would stay wrong unless we gave up showing
   the most important edits there. It also needs a count for each
   class on every point of the overview.
3. **A separate index of cells** outside the tiles, such as JSON by
   quadkey. This has the same data as the first option, but it needs
   files and fetching of its own.
4. **Counting on a server**, or in the browser with DuckDB-WASM over
   `edits.parquet` (269 MB). This needs a server, or reads most of the
   file for a view of the world.

We chose the first option.

## Cell size

At zoom z, a cell is a tile of zoom z + 4, so a tile has at most 16 ×
16 = 256 cells, and a cell is 32 pixels wide on a 512-pixel tile. With
z + 3 (8 × 8 cells, 64 pixels wide), the counts at the edge of the
view would be off twice as much. We estimated that this would save
about a third of the size.

## How we measured

We used `edits-20261202-8686e582.parquet` of the 2026-12-02 planet
run, with its 1,823,884 edits, and the latest id-tagging-schema. We
wrote the layers with `edits_tiles::extract_edits_layers`, and then
built `edit-count-cells.jsonl` as `tiles::render_tiles` does, with
Tippecanoe 2.49.0, on a machine with 4 cores:

```sh
tippecanoe --read-parallel --force -Z0 -z12 -r 1 -j "$ZOOM_FILTER" \
  --no-feature-limit --no-tile-size-limit \
  --named-layer=edit_count_cells:edit-count-cells.jsonl --output edit-count-cells.pmtiles
```

| zoom | tiles | points | size | largest tile |
|---:|---:|---:|---:|---:|
| 0 | 1 | 120 | 3 KB | 3.0 KB |
| 4 | 123 | 6,142 | 0.1 MB | 5.7 KB |
| 8 | 6,279 | 154,779 | 2.0 MB | 4.0 KB |
| 10 | 38,796 | 405,950 | 7.0 MB | 3.3 KB |
| 11 | 85,137 | 624,784 | 12.5 MB | 3.0 KB |
| 12 | 161,370 | 908,095 | 20.6 MB | 2.5 KB |
| all | 311,370 | 2,496,146 | 48 MB | 5.7 KB |

The GeoJSON layer is 320 MB, and the tippecanoe pass took 69 s.

Every zoom counts all 1,823,884 edits.
