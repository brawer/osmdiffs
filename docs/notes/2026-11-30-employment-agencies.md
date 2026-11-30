# Employment agencies

Since [#1018](https://github.com/brawer/osmdiffs/issues/1018), OSMDiffs matches four kinds of offices like shops,
with a lower importance ([notes](2026-11-24-offices.md)). This change,
[#1051](https://github.com/brawer/osmdiffs/issues/1051), adds employment agencies.

## What ATP has

The AllThePlaces (ATP) run of 2026-11-14 has 5,261 features with `office=employment_agency`, from 31 spiders. All but
two set `brand:wikidata`, and all but five have a street address.

| spider | features | spider | features |
|---|---:|---|---:|
| `france_travail_fr` | 874 | `samsic_emploi_fr` | 320 |
| `adecco_fr` | 827 | `adecco_it` | 271 |
| `cintas` | 514 | `start_people_fr` | 259 |
| `proman_fr` | 430 | `manpower_it` | 194 |
| `randstad_fr` | 410 | `adecco_de` | 134 |
| `manpower_us` | 376 | 20 smaller spiders | 746 |

By `addr:country`, 3,046 are in France, 857 in the US, 465 in Italy and 182 in Germany. `manpower_fr` broke in this
run: its file ends after 164 features.

## The change

- `office=employment_agency` gets the mask `SHOP | UNIMPORTANT` in `MatchMask::add_tag`, like the other offices: a
  400 m radius, the shop rules, and an importance of at most 0.5.
- `government=employment_agency` gets the same mask. OSM maps public employment agencies as `office=government` with
  `government=employment_agency`, while ATP tags them `office=employment_agency`. In Île-de-France, 125 of the 136 OSM
  features named France Travail or Pôle Emploi are tagged that way, and only one is `office=employment_agency`.
  Without this, 124 of the 125 `france_travail_fr` features there stay `missing_in_osm`. Taginfo counts 886 uses of
  `government=employment_agency` and 17,175 of `office=employment_agency` on 2026-11-29. `office=government` alone
  still has no mask.

Modifies leave `office` and `government` as they are, so an OSM `office=government` is never retagged.

## Results in the eval regions

As in the [offices eval](2026-11-24-offices.md): ATP of 2026-11-14 split by `addr:country`, the full pipeline with
osmdiffs at 880f0d3 against this change, fallbacks off, and only ATP features inside the region's polygon. The
extracts were Berlin, Massachusetts, Switzerland, and Île-de-France from openstreetmap.fr of 2026-11-30.

| region | ATP agencies | `same` | `located_in` | `missing_in_osm` | deletion candidates | creates | modifies |
|---|---:|---:|---:|---:|---:|---:|---:|
| Île-de-France | 322 | 193 (60%) | 1 | 128 | 13 | 1 | 23 |
| Switzerland | 67 | 10 (15%) | 0 | 57 | 0 | 0 | 9 |
| US: Massachusetts | 7 | 0 | 0 | 7 | 0 | 0 | 0 |
| Germany: Berlin | 7 | 0 | 0 | 7 | 0 | 0 | 0 |

On main, every column is 0. No other row changed in any region, in either `conflated.parquet` or `edits.parquet`.

In Île-de-France, by spider:

| spider | features | `same` | `missing_in_osm` |
|---|---:|---:|---:|
| `france_travail_fr` | 125 | 118 | 7 |
| `adecco_fr` | 78 | 5 | 73 |
| `proman_fr` | 43 | 40 | 3 |
| `samsic_emploi_fr` | 29 | 4 | 25 |
| `manpower_fr` | 27 | 6 | 20 (1 `located_in` a mall) |
| `start_people_fr` | 20 | 20 | 0 |

By rule, 188 of the 193 Île-de-France matches are `brand_wikidata`, 3 `brand_in_name` and 2 `contact`. In
Switzerland, 8 are `brand_wikidata` and 2 `brand_in_name`. Berlin's OSM has 70 employment agencies, mostly the
Agentur für Arbeit and Jobcenters, but no Adecco or Manpower, and ATP has no spider for the public ones. The
Massachusetts rows are 5 `cintas` and 2 `manpower_us`.

### Precision

With the phone check from [CONFLATED_PARQUET.md](../outputs/CONFLATED_PARQUET.md#estimating-the-precision-of-a-rule),
the phones agree in 59 of 68 Île-de-France `brand_wikidata` matches (87%), and in 2 of 2 in Switzerland. France
Travail gives no phone, since every office has the national hotline, so its matches are not in these counts. For
them, the median distance is 14 m and the 90th percentile 87 m. Seven of them are 114–226 m apart; in 6 of the 7, the
OSM feature has no address. I read all 5 matches by other rules, and all are right.

8 OSM features have more than one ATP match, which the matcher allows within 25 m (`COLOCATED_METERS`): 5 Proman
offices that ATP lists once per specialty, each with its own phone, such as `47 boulevard de Magenta`; Samsic Emploi
on two floors of `70 Boulevard de Sébastopol`; and two France Travail entries each at `202 Rue de la Croix Nivert`
and `10 Rue Brancion`. One Proman node 22 m away stands for both `33 rue des Chardonnerets` and `7 rue du Canal`.

One France Travail match is `Emploi Vallée Sud - Grand Paris`, which OSM tags with France Travail's
`brand:wikidata`. It gets an `opening_hours` modify (`over_60_min`) that would drop its afternoons.

### Creates

Only one create in Île-de-France, from `proman_fr`. The create gate needs 20 matched features with 80% within 50 m.
France Travail has 118 matches but only 78% within 50 m, so it proposes no creates. Its positions come from the
French administration's directory, which puts some offices on the street rather than the building. `adecco_fr` and
`samsic_emploi_fr` have too few matches. With the whole planet, these figures will differ.

### Modifies

Of the 23 Île-de-France modifies, 13 change `opening_hours`, 11 of them Start People's, and 9 add an `email` to a Proman
office. In Switzerland, the 9 modifies add `phone` and branch `website` to Adecco and Manpower offices, and replace
Manpower Bern's `https://www.manpower.ch` (`generic_value`).

### Deletion candidates

The 13 in Île-de-France are 9 Proman, 2 Adecco, 1 Start People and 1 Pôle Emploi. Seven of the Proman nodes are
159–471 m from an ATP Proman that matched another OSM node, so OSM may have the same office twice, or ATP's position
may be off. None has an address in OSM.

## Cintas

`cintas` (514 features in the US and Canada) gets `office=employment_agency` from its name-suggestion-index (NSI)
entry, `cintas-61ea6e`, which also gives `brand=cintas` in lower case. Cintas rents work uniforms and runs industrial
laundries; it is not an employment agency. NSI dropped such companies in 2023 for lack of a tag
([name-suggestion-index#8917](https://github.com/osmlab/name-suggestion-index/issues/8917)). The spider's `name` is the
city, such as `Reno, NV`. OSM has 13 features with Cintas' `brand:wikidata`, so the spider can't pass the create gate,
and its features stay `missing_in_osm`.

## Spider bugs filed

- [alltheplaces#20908](https://github.com/alltheplaces/alltheplaces/issues/20908): `cintas` is tagged
  `office=employment_agency`, and every `name` is the city.
