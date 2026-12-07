# Recycling containers

OSMDiffs had no matcher for recycling containers, so the AllThePlaces (ATP) features with `amenity=recycling` got no
row in `conflated.parquet` and no edits. This change matches containers in `InfrastructureMatcher` and proposes,
under a topic `recycling` of its own, the materials that a container takes and its operator. The [collection times
note](2026-12-07-collection-times.md) found that no ATP recycling container carries `collection_times`, so these
edits don't set it.

## What ATP has

The ATP run of 2026-11-28 has 12,930 features with `amenity=recycling`, from 19 spiders. Those that list containers:

| spider | features | `recycling_type` | other keys |
|---|---:|---|---|
| `ecopack_bg` | 6,034 | `container` | `operator` |
| `ecobulpack_bg` | 1,774 | `container` | `operator` |
| `rinki_fi` | 1,619 | `container` | `ref`, `name`, `operator`, `recycling:*` on 1,537, `located_in` on 987 |
| `bhf_gb` | 800 | none | `recycling:books` or `recycling:clothes`, `website`, `phone` |
| `oxfam_gb` | 446 | `container` | `ref`, `recycling:clothes`, `recycling:shoes`, `operator` |
| `mtexx_bg` | 402 | none | `ref`, `recycling:clothes`, `recycling:shoes`, `operator` |
| `oxfam_be` | 309 | `container` | `ref`, `brand` |
| `texcycle_bg`, `texcycle_ro` | 271, 173 | none | `recycling:clothes`, `recycling:shoes`, `operator` |
| `stadt_zuerich_ch` | 179 | none | `ref`, `recycling=cans;glass_bottles;textiles` and the like, `operator`, `phone`, `website` |
| `scope_gb` | 113 | `container` | no position |
| `texaid_bg` | 27 | none | `recycling:clothes`, `recycling:shoes`, `operator` |

Every `recycling:*` value is `yes`. Each operator spider gives every feature the same `operator` and
`operator:wikidata`. The others are recycling centres (`savers_ca_us`, `savers_au` with `recycling_type=centre`),
waste stations (`ptv_fi`, `helsinki_servicemap_fi`), deposit return depots (`vinnies_au`) and Kingston's public
bins (`kingston_city_council_waste_baskets_au`). None of these says what it takes.

## Matching

As for the other street infrastructure ([2026-11-06](2026-11-06-hydrants-bookcases-bicycle-parking.md)): ATP
features paired one to one with OSM containers (`amenity=recycling`, without `recycling_type=centre`), closest first,
up to 200 m, and chance pairs from ATP features moved 2 km. OSM is from Overpass on 2026-12-07. Pairs count only if
the operators' Wikidata IDs don't differ and the materials share a group (see below):

| spider | ATP | 0–2 m | 2–5 m | 5–10 m | 10–20 m | 20–30 m | 30–50 m | chance 0–10 / 10–20 / 20–30 / 30–50 m |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `ecopack_bg` | 5,438 | 1 | 3 | 24 | 82 | 113 | 177 | 1 / 10 / 9 / 37 |
| `ecobulpack_bg` | 1,774 | 2 | 14 | 42 | 126 | 101 | 138 | 4 / 10 / 15 / 36 |
| `mtexx_bg` | 402 | 5 | 9 | 10 | 11 | 1 | 6 | 0 / 0 / 0 / 2 |
| `texcycle_bg` | 271 | 3 | 24 | 38 | 28 | 14 | 3 | 0 / 0 / 0 / 2 |
| `rinki_fi` | 1,619 | 31 | 115 | 186 | 159 | 52 | 33 | 1 / 0 / 0 / 3 |
| `oxfam_gb` | 446 | 3 | 3 | 5 | 5 | 3 | 8 | 0 / 0 / 0 / 1 |
| `bhf_gb` | 800 | 0 | 0 | 0 | 3 | 4 | 15 | 0 / 1 / 1 / 0 |
| `stadt_zuerich_ch` | 179 | 42 | 68 | 26 | 16 | 6 | 4 | 0 / 1 / 0 / 0 |

ATP counts are those with a position; `ecopack_bg` lacks one for 596 containers.

- **Radius.** 20 m by default. Rinki's eco points and TexCycle's banks are often 20–30 m from OSM's, with no chance
  pairs there, so they get 30 m. Ecopack and Ecobulpack seem to place containers by street address, with few pairs
  closer than 10 m; at 20–30 m, their pairs still outnumber chance pairs seven to twelve times, so they get 30 m
  too.
- **Operator.** Different `operator:wikidata` rule out a match, as for post boxes. Bulgarian streets have the
  clothes banks of M-Texx and TexCycle next to the packaging containers of Ecopack and Ecobulpack: before this rule,
  12 of the 29 M-Texx banks with an OSM container with an operator within 20 m were nearest to another operator's.
  Where OSM names the operator without an ID, the names must share a word, or one must be the initials of the other,
  since OSM has `operator=ERZ` for Zürich's `Entsorgung + Recycling Zürich` on 145 of the 152 matched collection
  points.
- **Materials.** Containers that both list materials must share a group: textiles (`clothes`, `shoes`, `textiles`,
  `bags`), glass, paper and cardboard, metal and cans, plastic. Among the closest pairs within 30 m, 6 of 401 Rinki
  eco points share none with OSM's, but 9 of 32 M-Texx banks do: they are the glass container next to the bank.
- **Which ATP features.** A container is `amenity=recycling` with `recycling_type=container` or none, on both sides;
  not a centre, nor an underground container. An ATP feature without `recycling_type` needs `recycling` or a
  `recycling:*` key, which leaves out the waste stations and depots above.
- **No ref.** The refs are the operators' own, such as Rinki's `02-10001`. OSM has them on 7 of 507 Rinki pairs.
- **Oxfam Belgium is left out.** It gives no materials and no operator, and its positions seem to come from street
  addresses. In a first run on Belgium, 24 of its 309 containers matched within 20 m, none of them closer than 8 m,
  and 11 of the 24 were glass containers or the clothes banks of Terre, Les Petits Riens and other charities.
- **No deletion candidates.** OSM containers that no ATP container took aren't flagged: with Ecopack's rough
  positions, many are still there. Before this change, they weren't either, since no matcher knew their kind.

## How tags agree

On the closest pairs within 20 m:

| spider | pairs | material in ATP: OSM `yes` / OSM missing / OSM `no` | `operator:wikidata` equal / OSM missing / differ |
|---|---:|---|---|
| `rinki_fi` | 507 | 1,154 / 1,640 / 15 | 70 / 421 / 16 |
| `texcycle_bg` | 101 | 179 / 23 / 0 | 87 / 4 / 10 |
| `mtexx_bg` | 43 | 40 / 46 / 0 | 17 / 15 / 11 |
| `texaid_bg` | 8 | 16 / 0 / 0 | 8 / 0 / 0 |
| `oxfam_gb` | 17 | 10 / 25 / 0 | 1 / 16 / 0 |
| `ecopack_bg` | 114 | (none in ATP) | 91 / 19 / 4 |
| `ecobulpack_bg` | 188 | (none in ATP) | 145 / 38 / 5 |
| `stadt_zuerich_ch` | 152 | (none in ATP) | 23 / 129 / 0 |

Material counts are per key. Where OSM has a value for one of ATP's materials, it is nearly always `yes`. Most of
Rinki's 15 `no` are on plastic packaging (7). The differing operators were mostly another operator's container
nearby, which the matcher now leaves alone.

OSM often says `no` to a related key: of the 527 Rinki eco points matched in Finland, 46 have `recycling:glass=no`
and `recycling:glass_bottles=yes`, and 31 `recycling:plastic=no` with `recycling:plastic_packaging=yes`. Mappers use
`glass` for flat glass and `plastic` for plastic that isn't packaging, so only a `no` for the same key counts against
ATP's `yes`.

Zürich's `recycling` key lists `textiles` for 151 of its 179 collection points, but OSM maps the textile banks there
as features of their own, run by Texaid or Tell-Tex. So Zürich's values aren't turned into `recycling:*` edits.

## The rules

- **Where.** On an OSM recycling container that an ATP container matched as `same`.
- **Materials.** `recycling:<material>=yes` for each of ATP's materials that OSM has no value for. A `no` in OSM
  wins: a mapper who was there may know that the container no longer takes paper.
- **Operator.** `operator` and `operator:wikidata`, where OSM has neither, and only if OSM lists a material of the
  same group as ATP's. A bare OSM container next to a clothes bank may be the glass container beside it.
- **Which spiders.** A spider edits only if, on at least 10 matched containers where OSM has a value for one of its
  materials, at least 90% have no `no` for any of them. It is built from the matched features of the same run, like
  the fuel and collection times gates. On the runs below, Rinki passes with 354 of 367, TexCycle Bulgaria with 93
  of 93 and M-Texx with 21 of 21; TexAid Bulgaria has 8 and is too few.
- **Several sources** that give different values for a key leave it out, and the operator's ID with its name.
- **No warning.** OSM uses these keys widely, and the values come from the operator's own list.
- **No creates.** Unmatched containers still make no creates.

## Results

Each region was run with main at ff95447 and with this change, on the ATP run of 2026-11-28 filtered by
`addr:country`. OSM extracts are from openstreetmap.fr (Finland of 2026-11-23; Switzerland, Belgium and Greater
London of 2026-12-07) and BBBike (Sofia, 2026-12-05).

| region | ATP containers matched as `same` | new edits | of them `recycling` | other edits changed or lost |
|---|---:|---:|---:|---:|
| Finland | 527 (`rinki_fi`) | 514 | 514 | 0 |
| Sofia | 571 (Ecopack 159, Ecobulpack 285, TexCycle 95, M-Texx 24, TexAid 8) | 9 | 5 | 0 |
| Switzerland | 151 (`stadt_zuerich_ch`) | 0 | 0 | 0 |
| Belgium | 0 (Oxfam Belgium left out) | 0 | 0 | 0 |
| Greater London | 4 (Oxfam 3, British Heart Foundation 1) | 0 | 0 | 0 |

No match of any other ATP feature changed.

In Finland, the 514 edits make 2,248 changes:

| key | edits |
|---|---:|
| `recycling:cans` | 388 |
| `recycling:plastic_packaging` | 335 |
| `recycling:cardboard` | 324 |
| `recycling:glass_bottles` | 284 |
| `operator` and `operator:wikidata` | 252 |
| `recycling:clothes` | 222 |
| `recycling:paper` | 189 |
| `recycling:textiles` | 2 |

Of the 527 matched Rinki points, 404 had no operator in OSM. A typical edit: OSM node 10058670288, a container with
`recycling:cans`, `glass_bottles` and `paper`, gets `operator=Suomen Pakkauskierrätys Rinki`, `Q11886224`, and
`recycling:cardboard`, `clothes` and `plastic_packaging`.

In Sofia, the 5 `recycling` edits add `recycling:clothes` and `recycling:shoes` to clothes banks of M-Texx (3) and
TexCycle (2); OSM had the operator on nearly all others already. The other 4 new edits are `operator:wikidata` of
Ecopack or Ecobulpack, from the `wikidata` topic, on containers whose OSM `operator` already names them. Ecopack and
Ecobulpack give no materials, so they make no `recycling` edits. Zürich's collection points match, but the spider
gives no `recycling:*` keys, and the generic rules propose nothing for them.

Rinki gives 987 eco points a `located_in`, such as `K-Supermarket Akaa`. Of those that no OSM container took, 555
now become `located_in` rows of the store, as other ATP features with this tag do, and 537 others are
`missing_in_osm`. In Finland, that keeps 4 stores from being
deletion candidates, such as an `S-market` whose OSM `website` is that of a K-Market: Rinki still lists an eco point
there.

## What we left out

- **The operator of Ecopack's and Ecobulpack's containers.** In Sofia, 68 of their matched containers have no
  operator in OSM, but ATP gives no materials to confirm that a bare OSM container is theirs, and their positions are
  rough.
- **Zürich's `recycling` key**, which the spider might split into `recycling:*=yes`, and whose `textiles` OSM puts on
  other features.
- **Oxfam Belgium**, until the spider gives positions of the containers themselves, or says what they take.
- **`ref`**, which OSM rarely carries for these operators.
- **Deletion candidates**, which need a closer look at how complete each operator's list is.
