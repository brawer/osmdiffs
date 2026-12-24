# `conflated.pmtiles` (no longer published)

Releases up to 2026-12-21 had `conflated.pmtiles`, resource
`conflated-tiles` in `datapackage.json`: a
[PMTiles](https://protomaps.com/docs/pmtiles) archive with every row of
[`conflated.parquet`](CONFLATED_PARQUET.md) as vector tiles, matched to
OpenStreetMap or not, and the OpenStreetMap features that may be gone.
It was a debugging aid for reviewing the matching step, and the web
app used it to look up all AllThePlaces tags of a clicked place.

The pipeline no longer builds it
([#1115](https://github.com/brawer/osmdiffs/issues/1115),
[#1323](https://github.com/brawer/osmdiffs/issues/1323)). Instead:

- [`details.zip`](DETAILS.md) has, for every row of `conflated.parquet`,
  the AllThePlaces and OpenStreetMap tags, the match, the address and
  the warnings, in blocks of neighbours that a browser fetches with one
  range request. The points of [`edits.pmtiles`](EDITS_TILES.md), in
  both its `edits` and `context` layers, say where their block is.
- The `context` layer of [`edits.pmtiles`](EDITS_TILES.md#context)
  shows the rows that led to no edit: matches, AllThePlaces features
  that OpenStreetMap lacks, and the deletion candidates.
- For anything else, read [`conflated.parquet`](CONFLATED_PARQUET.md)
  itself.

Why: the app needed the file only to look up a clicked place's tags,
and fetched a whole z14 tile, and often its neighbours, for that.
`details.zip` brings the same in one small request; see
[`docs/notes/2026-12-23-feature-details.md`](../notes/2026-12-23-feature-details.md).
