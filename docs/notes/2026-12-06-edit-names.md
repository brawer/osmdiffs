# Place names on the edits' detail points

For [#1148](https://github.com/brawer/osmdiffs/issues/1148), the detail (z13–14) of `edits.pmtiles` gets `name`:
what to call the place after the edit, the first of `name`, `brand` and `operator` in the tags after the edit (see
[`EDITS_TILES.md`](../outputs/EDITS_TILES.md#z1314-the-detail)). A viewer can then title a clicked edit right away,
instead of showing its class until the OpenStreetMap API answers. This note measures what it costs on the planet.

**Result:** 97.5% of the edits get a name, and the detail grows by 39 MB (4.4%), from 887 MB to 926 MB. Its largest
tile grows from 131 KB to 137 KB, far under tippecanoe's 500 KB limit, so nothing is dropped.

## How we measured

We used `edits-20261202-b1b77bfa.parquet` of the 2026-12-02 planet run, with its 1,821,974 edits, and the latest
id-tagging-schema. We wrote the detail layer with `edits_tiles::extract_edits_layers` as changed for #1148, and a copy
of it with `name` removed from every feature. Then we built each as `tiles::render_tiles` builds the detail, with
Tippecanoe 2.49.0, on a machine with 4 cores:

```sh
tippecanoe --read-parallel --force -Z13 -z14 -r 1 --drop-densest-as-needed \
  --named-layer=edits:edits-detail.jsonl --output detail.pmtiles
```

The scripts are in the project files, under `edits-name-1148/`.

## Results

| | edits | with `name` | without |
|---|---:|---:|---:|
| modify | 1,209,362 | 1,164,228 | 45,134 |
| create | 612,612 | 612,612 | 0 |

Every create has a name, since a create is named after the place or its brand. The names add 22.4 MB of UTF-8 to the
GeoJSON, 12.6 bytes per named edit on average.

| detail pass (z13–14) | without `name` | with `name` |
|---|---:|---:|
| archive | 887.0 MB | 926.0 MB |
| largest tile at z13 | 131 KB (13/7276/3225) | 137 KB (13/7276/3225) |
| largest tile at z14 | 51 KB (14/14358/6506) | 54 KB (14/8185/5447) |
| time | 2 min 47 s | 2 min 56 s |

The overview and `edits-by-key.zip` don't change.
