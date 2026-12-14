# Car parks

[#1183](https://github.com/brawer/osmdiffs/issues/1183) asks for brand, opening hours, capacity, fees and websites on
the car parks that OpenStreetMap (OSM) maps from aerial imagery with nothing but `amenity=parking`, and for branded
car parks in Japan that AllThePlaces (ATP) no longer lists to become deletion candidates. Until now, no matcher took
ATP features with `amenity=parking`: `MatchMask` gave them the `PARKING` bit, but `create_matcher` returned no
matcher for it, so they got no row in `conflated.parquet`. This change adds `ParkingMatcher` and leaves edits and
deletion candidates for later, once we have seen the matches in production.

## What ATP has

The ATP run of 2026-12-05 has 88,871 features with `amenity=parking`, from 32 spiders:

| country | car parks | spiders |
|---|---:|---|
| United Kingdom | 25,296 | `justpark_gb` (22,742), `apcoa`, `saba`, `q_park`, `parkbee`, `as_24` |
| Japan | 21,442 | `repark_jp` (14,830), `navipark_jp` (3,803), `space24_jp`, `ntt_le_perc_jp`, `tobu_park_jp`, `seibu_smile_park_jp` |
| Norway | 12,057 | `statens_vegvesen_parking_no` (10,915), `apcoa` |
| France | 8,137 | `yespark` (7,693), `q_park`, `as_24` |
| United States | 5,896 | `sp_plus_parking`, `indigo`, `diamond_parking_ca_us`, `ace_parking_us`, `colonial_parking_us`, `impark`, `the_parking_spot_us` |
| Australia | 2,884 | `city_of_sydney_parking_spaces_au`, `brisbane_city_council_parking_spaces_au`, `wilson_parking_au_nz` |
| Canada | 2,691 | `indigo`, `impark`, `diamond_parking_ca_us`, `sp_plus_parking` |
| Poland, Sweden, Taiwan | 1,300–1,900 each | `apcoa`, `as_24`; `dodohome_tw`, `youparking_tw` |
| Denmark, Finland, Germany, Austria, Netherlands, Italy | 300–900 each | `apcoa`, `q_park`, `helsinki_servicemap_fi`, `ptv_fi`, `best_in_parking`, `parkbee`, `saba`, `as_24` |
| 20 more countries | under 300 each | `wilson_parking_au_nz` (New Zealand), `wilson_parking_hk`, `indigo` (Brazil), `apk2_es`, `pase_mx`, … |

`interparking`, `effia` and `ncp_gb` returned nothing in that run. `d_parking_jp`, `npc_parking_jp`,
`meitetsu_kyosho_parking_jp` and `san_francisco_mta_off_street_parking_us` are newer than the run.

Most spiders give `brand` and `operator`, often with Wikidata IDs, and many give `capacity`. `statens_vegvesen_parking_no`
is Norway's register of public car parks, with the operating company as `operator`. `as_24` lists truck stops with
`hgv=yes`, and has no operator.

## How close OSM is

OSM car parks came from Overpass on 2026-12-13, for central Tokyo, Osaka, London, Oslo, Paris, Toronto, Taipei and
Sydney. For each ATP car park in these areas, I took the distance to OSM car parks: 0 if the point is inside the area,
otherwise to the outline or node. "Chance" is the same with the ATP point moved 2 km in a random direction. An OSM car
park is "free" if it has no `brand` or `operator`, and of the "same brand" if a brand or operator name contains the
other one.

Share of ATP car parks with a free OSM car park inside or within the distance, real against chance:

| spider, area | ATP | inside | ≤ 5 m | ≤ 10 m | ≤ 20 m |
|---|---:|---|---|---|---|
| `repark_jp`, Tokyo | 2,069 | 204 / 31 | 391 / 60 | 461 / 102 | 599 / 204 |
| `repark_jp`, Osaka | 602 | 75 / 13 | 134 / 28 | 174 / 50 | 245 / 88 |
| `navipark_jp`, Tokyo | 486 | 104 / 5 | 131 / 16 | 140 / 25 | 181 / 52 |
| `ntt_le_perc_jp`, Tokyo | 199 | 24 / 3 | 30 / 6 | 34 / 8 | 46 / 20 |
| `tobu_park_jp`, Tokyo | 87 | 14 / 2 | 18 / 2 | 18 / 4 | 22 / 8 |
| `statens_vegvesen_parking_no`, Oslo | 3,117 | 89 / 33 | 238 / 59 | 354 / 94 | 517 / 175 |
| `apcoa`, Oslo | 240 | 24 / 2 | 42 / 3 | 50 / 6 | 56 / 9 |
| `justpark_gb`, London | 2,257 | 48 / 14 | 71 / 36 | 108 / 55 | 187 / 102 |
| `yespark`, Paris | 2,214 | 5 / 13 | 24 / 28 | 70 / 45 | 141 / 96 |
| `city_of_sydney_parking_spaces_au`, Sydney | 1,218 | 7 / 13 | 19 / 21 | 26 / 31 | 55 / 54 |

In a dense city, car parks are everywhere: in Tokyo, a point moved 2 km still lands in or within 10 m of a car park
5% of the time. Up to 10 m, the real pairs outnumber chance three to five times for the coin parking operators of Japan;
beyond, chance catches up fast.

Share with an OSM car park of the same brand within the distance, real against chance:

| spider, area | ATP | inside | ≤ 10 m | ≤ 20 m | ≤ 50 m | ≤ 100 m |
|---|---:|---|---|---|---|---|
| `repark_jp`, Tokyo | 2,069 | 111 / 0 | 277 / 3 | 295 / 9 | 344 / 37 | 433 / 105 |
| `repark_jp`, Osaka | 602 | 85 / 0 | 149 / 0 | 157 / 0 | 171 / 7 | 202 / 29 |
| `navipark_jp`, Tokyo | 486 | 26 / 0 | 37 / 0 | 37 / 0 | 39 / 1 | 42 / 1 |
| `q_park`, Paris | 30 | 0 / 0 | 12 / 0 | 15 / 0 | 20 / 0 | 21 / 0 |
| `apcoa`, Oslo | 240 | 10 / 0 | 14 / 1 | 18 / 1 | 36 / 2 | 56 / 7 |
| `impark`, Toronto | 80 | 2 / 0 | 3 / 0 | 3 / 0 | 12 / 0 | 17 / 0 |
| `wilson_parking_au_nz`, Sydney | 60 | 0 / 0 | 1 / 0 | 5 / 0 | 8 / 0 | 11 / 0 |

A car park of the same brand is good evidence up to 50 m. Repark is so dense in Tokyo that chance reaches 10% of the
real pairs at 50 m, but one-to-one matching takes the closest.

Where the nearest OSM car park within 50 m has a brand or operator, it is another one for 54 of 351 Repark lots in
Tokyo, and for 234 of 322 car parks of the Norwegian register in Oslo. In Tokyo and Osaka, a Repark, Navi Park or NTT Le Perc point
lies inside an OSM area 787 times, and 68 of these areas have a `name` but no brand or operator; most names say the
brand (`Repark`, `リパーク`, `三井のリパーク 南田中３丁目駐車場`), a few another one (`タイムズ久我山第5`, `D-Parking 下新庄6丁目第2`).

## The rules

- A candidate must have `amenity=parking`, alone or among other values.
- Brand and operator compare by `brand:wikidata` and `operator:wikidata`, and by the names in `brand`, `operator`
  and their language variants (`brand:en`, `operator:ja`), lowercased with nothing but letters and digits. Names
  agree when one contains the other, so `APCOA` agrees with `APCOA Parking`, and `リパーク` with `三井のリパーク`.
  Generic names such as `Parking` or `駐車場` don't count.
- Same brand or operator: up to 50 m, scoring 1.0 inside down to 0.9 at 50 m (rule `brand`). An OSM car park
  without brand or operator whose `name` names the ATP brand counts as the same brand.
- No brand or operator in OSM: inside, or up to 10 m, scoring 0.8 inside down to 0 at 10 m (rule `position`). An OSM
  `name` that says another brand doesn't rule out a match, since names go stale when a lot changes hands.
- Another brand or operator: no match.
- An ATP car park without brand or operator, such as AS 24's truck stops, matches any car park by position.
- One to one within a spider, closest first, since a spider's car parks are separate places.
- `justpark_gb` and `yespark` get no matcher: they list spaces that people rent out, such as driveways or a space in
  a residential garage, and are barely closer to OSM car parks than chance. Nor do the parking meters of
  `city_of_sydney_parking_spaces_au` and `brisbane_city_council_parking_spaces_au`.

## Measured on the planet (v0.9.9, December 2026)

The v0.9.9 run of 2026-12-14 used the same ATP run as above. 44,379
of the 88,871 car parks reached `conflate`, from 27 spiders. Besides
the four spiders without a matcher, `import_atp` drops
`statens_vegvesen_parking_no` (10,915), `helsinki_servicemap_fi` and
the two Australian meter spiders because their licenses don't allow
use in OSM (`not_for_osm`), and holds back `the_parking_spot_us`.
`interparking`, `effia` and `ncp_gb` came in from older ATP runs.

**14,779 car parks matched (33%)**: 4,363 by `brand` and 10,416 by
`position`. The rest are `missing_in_osm`.

| spider | car parks | matched | by brand | by position | chance |
|---|---:|---:|---:|---:|---:|
| `repark_jp` | 14,830 | 5,494 | 2,310 | 3,184 | 7 of 95 |
| `apcoa` | 7,814 | 3,195 | 365 | 2,830 | 2 of 92 |
| `navipark_jp` | 3,803 | 1,145 | 380 | 765 | 7 of 95 |
| `indigo` | 3,396 | 812 | 90 | 722 | 2 of 114 |
| `sp_plus_parking` | 2,338 | 582 | 39 | 543 | 5 of 97 |
| `space24_jp` | 1,495 | 418 | 47 | 371 | 3 of 107 |
| `impark` | 1,356 | 389 | 154 | 235 | 4 of 82 |
| `q_park` | 1,138 | 504 | 308 | 196 | 2 of 89 |
| `diamond_parking_ca_us` | 1,042 | 330 | 99 | 231 | 6 of 90 |
| `wilson_parking_au_nz` | 854 | 308 | 119 | 189 | 2 of 103 |
| `as_24` | 681 | 8 | 0 | 8 | 1 of 104 |
| `effia` | 500 | 40 | 0 | 40 | 0 of 99 |

"Chance" is `chance_matched` of `chance_sampled` in
`spider-stats.parquet`: the ATP points moved away, as in the
Overpass test above. By country, Japan has 7,368 matches of 21,442
(2,810 by brand), the US 1,547 of 5,844, Great Britain 1,016 of 2,691
and Poland 1,280 of 1,899.

In Japan, about 7% of Repark and Navi Park points moved away still
match, against 37% and 30% of the real ones, so roughly one match in
five there may be chance, most of them by position. Only 25 OSM car
parks matched two spiders' car parks, 13 of them in Japan
(`navipark_jp` and `repark_jp` 9 times). `as_24` (truck stops) and
`effia` match less than 10%.

The "ATP features without a matcher" line went from 1,014,164
features of 105 spiders in v0.9.8 to 969,785 of 81 spiders; the car
parks left in it are `justpark_gb` (22,741) and `yespark` (7,727), as
intended.

## Left for later

- **Deletion candidates.** `ParkingMatcher` doesn't count for coverage, so no OSM car park becomes a deletion
  candidate because of it. #1183 suggests this for Japan, where coin parking lots come and go; that needs its own look
  at how many branded OSM car parks are left unmatched.
- **Edits.** Matched car parks go through the edit rules that exist, such as contact tags, opening hours and
  Wikidata IDs. Nothing yet adds `brand`, `capacity` or `fee`.
- **Creates.** Car parks never become creates (`excluded_kind` in `pipeline::edits::create`), so ATP car parks that
  OSM lacks only show up as `missing_in_osm` rows.
- **Production numbers.** The numbers in "How close OSM is" come from Overpass and the ATP GeoJSON. Those of the
  planet are in the section above.
