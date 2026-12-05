# Camera correction and match links in the context layer

For [#1114](https://github.com/brawer/osmdiffs/issues/1114), the detail (z13–14) of `edits.pmtiles` gets two things
that the detail of `conflated.pmtiles` already has (see [`EDITS_TILES.md`](../outputs/EDITS_TILES.md)):

- `position` and `position_shift_deg` on `context` points and on the `sources` of edits, where the AllThePlaces
  position was corrected for Google Maps camera coordinates before matching;
- a `part: "link"` line from the AllThePlaces position to each matched `context` point that is 5 m or more away.

This note measures what they cost on the planet.

**Result:** the links make the `context` detail 23.3 MB larger (544.6 MB to 568.0 MB), and the largest tile grows
from 157 KB to 165 KB, so nothing is dropped. The camera correction adds almost nothing: 0.26 MB to the `edits`
detail, and too little to the `context` detail to tell apart from the links.

## How we measured

We used the outputs of the 2026-11-23 planet run: `conflated-20261123-05bf760d.parquet` and
`edits-20261123-b1ccaabf.pmtiles`. We built the detail pass as `tiles::render_tiles` does, with Tippecanoe 2.49.0,
on a machine with 4 cores, once as published and once with the additions:

```sh
tippecanoe --read-parallel --force -Z13 -z14 -r 1 --drop-densest-as-needed \
  --named-layer=context:context-detail.jsonl --output detail.pmtiles
```

The `context` points came from the z14 tiles of `edits.pmtiles`, once per `fid`, with every property: 2,987,286
points, as in [the measurement of the start zoom](2026-12-03-context-min-zoom.md). This run predates the deletion
candidates, so they aren't included. From `conflated.parquet` we took, for each `fid`, the centroid of
`atp_geometry` and `match.evidence.position` and `position_shift_deg`. Then we added the links and positions as
`edits_context` writes them. We measured each link's length from the point as the tile holds it, rounded to the
tile's grid of about 2 m at z14, so a few links close to 5 m may fall on the other side.

The `edits` detail came from the z14 tiles too, once per `id` and `part`: 2,669,228 features. Links that cross a tile
boundary appear in it only as their first piece, but the two builds share them, so the difference holds. We then
added `position` and `position_shift_deg` to each source that was matched at a corrected position. We found those
sources by OpenStreetMap element and spider.

The scripts are in the project files, under `context-links-1114/`.

## Results

823,566 of the context points are matched, and 606,020 of them (74%) are 5 m or more from their AllThePlaces
position, so they get a link. 1,148 matched points have a corrected position, 992 of them with a link.

| pass | before | after | added | largest tile before | largest tile after |
|---|---:|---:|---:|---:|---:|
| `context` detail (z13–14) | 544.6 MB | 568.0 MB | +23.3 MB | 157 KB (13/4149/2817) | 165 KB (13/4149/2817) |
| `edits` detail (z13–14) | 873.6 MB | 873.8 MB | +0.26 MB | 120 KB (13/7276/3225) | 120 KB (13/7276/3225) |

At z14, the largest `context` tile grows from 51 KB to 54 KB. Both are far under tippecanoe's 500 KB limit, so neither
pass drops anything. The `context` detail pass took 3 min 17 s, against 3 min 2 s before.

All of the planet's 4,213 corrected rows are `same` matches. 1,148 became matched `context` points, and the other
3,065 are sources of 2,949 edits. Most come from `c_and_a` (840), `lounges_gb` (224) and `jaguar_land_rover` (184).
In the `edits` detail, they make up 0.26 MB.

`edits-by-key.zip` leaves the links out, and the overviews have neither the links nor the positions, so neither
changes.
