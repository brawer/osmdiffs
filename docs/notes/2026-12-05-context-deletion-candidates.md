# Deletion candidates in the context layer

For [#1110](https://github.com/brawer/osmdiffs/issues/1110), the `context` layer of `edits.pmtiles` gets a third kind,
`deletion_candidate`: every row of `conflated.parquet` without an AllThePlaces side, drawn at the OpenStreetMap feature
(see [`EDITS_TILES.md`](../outputs/EDITS_TILES.md#the-context-points)). Until the edits step suggests deleting some
([#1044](https://github.com/brawer/osmdiffs/issues/1044)), that is all of them. This note measures what they cost on
the planet.

Each candidate is also attributed to the spiders whose features made its rule apply (see
[`EDITS_TILES.md`](../outputs/EDITS_TILES.md#the-context-points)), so that it shows on their spider pages.

**Result:** 186,542 points, which make the overview 8.6 MB larger (116 MB to 125 MB) and the detail 39 MB larger (545
MB to 584 MB). No tile comes near tippecanoe's 500 KB limit, so neither pass drops anything. Every candidate is
attributed to a spider, 90.6% to just one.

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
| detail (z13–14) | 544.6 MB | 583.8 MB | +39.2 MB | 157 KB (13/4149/2817) | 163 KB (13/4149/2817) |

The largest tile at z11 grows from 136 KB to 144 KB, at z12 from 59 KB to 62 KB, and at z14 from 51 KB to 53 KB.
Without `spider` and `wikidata` on the deletion candidates, the detail grew by 31.0 MB only.
Joined with the `edits` layer, whose largest z10 tile with `context` was 224 KB, the largest joined tile stays far
under 500 KB.

Built alone, the deletion candidates would take 19 MB for the overview and 62 MB for the detail, over twice what they
add in the shared passes: they are spread thinly over many tiles, and alone each tile pays its own overhead.

On a machine with 4 cores, the overview took 62 s instead of 54 s, and the detail 2 min 33 s instead of 2 min 15 s.
Writing the lines adds little to `extract_edits_context`, which already reads every row of `conflated.parquet`:
scanning the planet's rows for the spider index and the deletion candidates took 18 s, and attributing and writing
the candidates 1 s. The index has 4,789 spiders, 248 kinds of place, 21,722 pairs of country and Wikidata ID and
57,194 pairs of country and name.

## Attribution to spiders

| rule | one spider | two | three or more |
|---|---:|---:|---:|
| `wikidata` | 157,117 | 13,030 | 3,203 |
| `name` | 10,547 | 1,033 | 235 |
| `swiss_transit_id` | 1,204 | | |
| `swiss_transit_stop` | 173 | | |

Comparing kinds matters. Attributed by country and Wikidata ID or name alone, as `spider-stats.parquet` counts
them, 30,259 candidates (16%) went to several spiders, mostly spiders of different kinds under one brand:
`usps;usps_collection_boxes` (3,916), `correos_es;correos_mailboxes_es` (1,043),
`poste_italiane_it;poste_italiane_postboxes_it` (766). With kinds compared as `conflate::deletion` does, 17,501 (9.4%)
go to several, mostly where several spiders list the same brand or the same places:

| spiders | candidates |
|---|---:|
| `subway_south_america;subway_us` | 2,209 |
| `duck_thru_us;shell` | 1,138 |
| `petrobras_br;sim_br` | 713 |
| `pizza_hut_hk;pizza_hut_us` | 685 |
| `burger_king;burger_king_cz;burger_king_ro` | 683 |
| `shell;sim_br` | 633 |
| `midcounties_cooperative_gb;royal_mail_gb` | 585 |
| `tcc_us;verizon_us;victra_us` | 453 |
| `maes_dkv;total_energies` | 446 |
| `kbp_foods_us;kfc_us` | 386 |

Some of these point at spiders that list places outside their region, such as `subway_south_america` and
`pizza_hut_hk` in the United States. The fuel card spider `maes_dkv` lists stations of many brands, and franchisees
such as `kbp_foods_us` list the restaurants of the brands they run; each shares the candidates of those brands.

3,661 spiders get candidates, most of all `deutsche_post_de` (7,634), `maes_dkv` (5,994), `shell` (3,537),
`royal_mail_gb` (3,293) and `usps_collection_boxes` (3,206).

## `edits-by-key.zip`

A deletion candidate is in the key of each spider it is attributed to and of each of its Wikidata IDs. Against the
counts of the published archive and the context points above, that adds 208,527 points to 3,661 spider keys and
180,237 to 3,777 Wikidata keys, 227 of which have no edits. No key crosses the 100,000 features past which it gets
tiles; the six spiders that already have tiles gain 1,222 (`japan_post_jp`) to 7,634 (`deutsche_post_de`) points. We
did not build the archive: at the 15 bytes per point that context points take as deflated GeoJSON, the candidates
should add about 6 MB.
