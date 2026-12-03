# A spider's context points in `edits-by-key.zip`

On a spider page, the conflation map shows all of the spider's features from z9 on, matched or not. The filtered
edits map loads only the spider's edits from `edits-by-key.zip`, so a spider page lost the spider's matched places
that need no edit and the places that the create rules left out
([#1113](https://github.com/brawer/osmdiffs/issues/1113)). The issue proposed two ways out: add the spider's `context`
points to its file in `edits-by-key.zip`, or add `spider` to the `context` overview of `edits.pmtiles` (z10–12),
which wouldn't help below z10.

**Decision: the first, with tiles for the largest keys.** A spider's file now has its context points after its
edits. A key with more than 100,000 features gets a PMTiles archive instead of GeoJSON, built by Tippecanoe like the
overviews of `edits.pmtiles` and stored in the ZIP without compression, so that the map fetches single tiles with
range requests rather than drawing 200,000 points at once. See
[`EDITS_TILES.md`](../outputs/EDITS_TILES.md#edits-by-keyzip) for the format.

## How we measured

On the published `edits.parquet` of the 2026-11-23 planet run (`edits-20261123-7e6596c0.parquet`), with
id-tagging-schema 7.3.0 and Tippecanoe 2.79.0, on a machine with 4 cores. The context points came from the z14 tiles of
the published `edits.pmtiles` (`edits-20261123-b1ccaabf.pmtiles`), one per `fid`, sorted by `fid`: 2,987,286 points,
as in [the measurements for #1111](2026-12-03-context-min-zoom.md). Their positions are rounded to the z14 tile grid,
about 1 m, which changes the deflated size a little. The step ran as in the pipeline, once with tiles for keys of more
than 100,000 features and once with GeoJSON for every key, and without `brand-names.tsv`, so that Wikidata IDs have no
`name`; that changes the index by a few KB.

## Results

| | archive | spiders | Wikidata IDs | keys sharing data | build |
|---|---:|---:|---:|---:|---:|
| edits only (published) | 95.1 MB | 51.8 MB | 43.4 MB | 27 | — |
| with context, all GeoJSON | 139.6 MB | 94.8 MB | 43.4 MB | 19 | 1 min 36 s |
| with context, tiles past 100,000 | 198.6 MB | 153.7 MB | 43.4 MB | 19 | 2 min 28 s |

- **The context points add 45 MB** as GeoJSON, less than the ratio of context points to edits (3.0 M to 1.7 M) would
  suggest, since a context point has fewer properties than an edit. 4,789 spiders have a key now, up from 4,455; the
  334 new ones have context points only. No spider shares its data with a Wikidata ID any more, since the Wikidata IDs
  have no context points.
- **Six keys pass 100,000 features**, all of them spiders, and mostly for their context points:

  | spider | edits | context points | GeoJSON, deflated | GeoJSON, inflated | PMTiles | largest tile |
  |---|---:|---:|---:|---:|---:|---:|
  | `gbfs` | 19,188 | 189,381 | 2.5 MB | 40.6 MB | 10.4 MB | 242 KB (z4) |
  | `usps_collection_boxes` | 88 | 181,319 | 2.1 MB | 34.9 MB | 17.0 MB | 351 KB (z1) |
  | `japan_post_jp` | 29,797 | 130,107 | 2.4 MB | 31.5 MB | 12.0 MB | 395 KB (z2) |
  | `deutsche_post_de` | 17,959 | 113,953 | 2.0 MB | 26.0 MB | 12.8 MB | 458 KB (z2) |
  | `royal_mail_gb` | 98,093 | 32,236 | 2.8 MB | 28.6 MB | 12.5 MB | 498 KB (z4) |
  | `opentransportdata_swiss` | 101 | 111,934 | 1.4 MB | 21.1 MB | 7.5 MB | 361 KB (z6) |

  As tiles they take 72 MB, 58 MB more than as GeoJSON, since every point is in a tile at each of 13 zooms; z12 alone
  is 1.5 to 4.9 MB. But a map fetches only the tiles in view: at most 498 KB per tile, and from z8 on at most 104 KB.
  Tippecanoe drops features at three zooms only: `gbfs` keeps 75% at z0, `deutsche_post_de` 76% at z3 and 68% at z4,
  and `royal_mail_gb` 77% at z5. Everywhere else, every feature is in a tile.
- No Wikidata ID passes 100,000 edits; the largest is `Q638098` (Royal Mail), with 59,742. The largest GeoJSON left is
  `little_free_library`, with 93,724 features, 1.3 MB deflated and 18 MB inflated.
- The tiles add 52 s to the step, about 9 s per key.

Rendering both layers in one pass lets Tippecanoe drop from both when a tile is too large, unlike the separate passes
of `edits.pmtiles`. For one key that is fine: the coarse zooms are there to show where the key's features are, and
only three tiles of six keys lose any.
