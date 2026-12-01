# Fuel stations

Fuel stations already matched AllThePlaces (ATP) as `same`, and got the ordinary edits of a business: contacts,
Wikidata IDs, opening hours and the station's own `atm=yes`. This change, for
[#995](https://github.com/brawer/osmdiffs/issues/995), adds what a fuel station offers: the fuels it sells
(`fuel:diesel`, `fuel:lpg`, …) and `car_wash`, `compressed_air` and `toilets`, under a topic `fuel` of their own. The
rebranding edits that #995 started from are left for later; see [What we left out](#what-we-left-out).

## What ATP has

The ATP run of 2026-11-21 has 291,537 `amenity=fuel` features from 209 spiders. The keys we may edit:

| key | features | spiders | `yes` | `no` |
|---|---:|---:|---:|---:|
| `fuel:diesel` | 163,693 | 97 | 161,114 | 2,579 |
| `fuel:octane_95` | 89,107 | 52 | 87,323 | 1,784 |
| `fuel:octane_98` | 54,819 | 39 | 51,777 | 3,042 |
| `toilets` | 51,251 | 30 | 48,897 | 2,354 |
| `car_wash` | 44,315 | 65 | 42,054 | 2,261 |
| `compressed_air` | 31,806 | 18 | 31,664 | 142 |
| `fuel:lpg` | 26,624 | 44 | 19,170 | 7,454 |
| `fuel:adblue` | 26,118 | 54 | 20,919 | 5,199 |
| `fuel:e10` | 25,676 | 23 | 22,024 | 3,652 |

Some spiders read each station's fuels from the chain's station finder, others give one list for the whole brand, and
some give values that are wrong outright:

- `caltex` gives `no` for every fuel at all 528 of its stations in Thailand, diesel and petrol included. At its 213
  stations that matched OSM in Thailand, it agrees with OSM on 2 of 69 compared fuels. The Thai station finder names
  the fuels in Thai, which the spider doesn't read
  ([alltheplaces#20968](https://github.com/alltheplaces/alltheplaces/issues/20968)).
- `shell` gives `fuel:octane_92`, `fuel:octane_95` and `fuel:octane_98` for all 123 matched stations in Massachusetts,
  where pumps sell octane 87 to 93 by another measure (AKI, not RON). In Europe and Thailand, its `fuel:octane_95`
  agrees with OSM ([alltheplaces#20970](https://github.com/alltheplaces/alltheplaces/issues/20970)).
- `sunoco_us` gives `car_wash=yes` for all 5,481 of its stations, since it reads the API's `NO` as true; the API says
  `YES` for 389 ([alltheplaces#20969](https://github.com/alltheplaces/alltheplaces/issues/20969)).
- The two government registers with fuels for each station, `gov_osservaprezzi_carburanti_it` (21,648 stations in
  Italy) and `gov_fuel_finder_gb` (8,159 in Great Britain), give no license, so they aren't imported at all
  (`not_for_osm`; [alltheplaces#20971](https://github.com/alltheplaces/alltheplaces/issues/20971)).

So the values of a spider can't be trusted as a whole, nor even for one key everywhere.

## The rules

- **Where.** Only on an OSM `amenity=fuel` that an ATP `amenity=fuel` matched as `same`. A store or ATM at the station
  sets nothing, nor does an ATP station that matched OSM's shop at the station.
- **Which keys.** `fuel:*` for 26 common fuels (diesel, HGV diesel, GTL diesel, biodiesel, octane 80 to 102, E5 to
  E85, LPG, CNG, LNG, propane, AdBlue, kerosene), and `car_wash`, `compressed_air` and `toilets`. Not
  `fuel:electricity`, which is about charging stations, nor keys such as `fuel:discount:chevron`. Values only `yes` or
  `no`.
- **Fill in only.** A key is set only if OSM has no value for it. Where OSM has another value, a mapper may have been
  there. Two ATP stations on one OSM station that disagree on a key leave it out.
- **A gate per spider, country and key.** The spider's values for a key in a country (ATP's `addr:country`) must agree
  with OSM's on at least 90% of at least 20 compared stations, and the spider must not give one value (or none) to more
  than 98% of its matched stations there. Like `opening_hours`, but counted from the matched stations of the run
  itself, since `spider-stats.parquet` compares only names, contacts, hours and addresses.
- **A listed fuel counts as `no`.** OSM rarely says `fuel:*=no`, so a spider that claims a fuel for most of its stations
  would hardly ever disagree. An OSM station that lists three or more of our fuels and lacks one counts as `no` for
  that one in the gate. Among such stations, OSM lacks 5% of the `fuel:diesel=yes` that `ptt_th` gives in Thailand,
  but half of its `fuel:e20=yes` and a third of its `fuel:octane_91=yes`; `shell` lacks 40% of its
  `fuel:octane_100=yes` and 93% of its `fuel:adblue=yes`.
- **Creates.** A new fuel station takes the keys that a modify would write, by the same gate. Before, creates left out
  all `fuel:*`.

## Results

ATP of 2026-11-21, split by `addr:country`, against the OSM extracts of Massachusetts (Geofabrik, 2026-11-05),
Lombardy and West Midlands (openstreetmap.fr, 2026-12-01), Berlin and Thailand (Geofabrik, 2026-11-04), Brazil
Sudeste (openstreetmap.fr, 2026-11-05) and Switzerland (2026-10-23). The spiders that `spider_churn` would leave out
as unhealthy were kept, since a regional ATP file looks to it like a broken spider. Main was at baf9c35. Apart from
the `fuel` changes, the edits are the same with and without this change (checked on Massachusetts), so the table shows
the change alone. "Gate passes" counts the spider-country-key triples that may edit.

| region | matched fuel stations | gate passes | modifies with `fuel` | of which new | creates with `fuel` | modifies by spider and key |
|---|---:|---:|---:|---:|---:|---|
| Massachusetts | 554 | 1 | 91 | 1 | 9,607 | `shell` `compressed_air` 91 |
| Lombardy | 1,996 | 1 | 9 | 7 | 288 | `q8_italia` `fuel:lpg` 9 |
| West Midlands | 483 | 0 | 0 | 0 | 0 | |
| Berlin | 569 | 3 | 3 | 2 | 1,079 | `fuel:octane_95` 3, `fuel:diesel` 2, at stations of `total_energies` and `maes_dkv` |
| Switzerland | 1,277 | 0 | 0 | 0 | 0 | |
| Thailand | 1,986 | 1 | 1,110 | 7 | 730 | `ptt_th` `fuel:diesel` 1,110 |
| Brazil Sudeste | 2,346 | 2 | 1,451 | 395 | 4,947 | `petrobras_br` `fuel:diesel` 1,022, `shell` 429 |

ATP covers whole countries while the extracts are regions, so the creates are mostly outside the extracts. In this
run, `maes_dkv` still let tags leak from one station to the next; ATP fixed that on 2026-11-26
([alltheplaces#20803](https://github.com/alltheplaces/alltheplaces/pull/20803)), so its values in this evaluation
are less reliable than they will be from now on. Nearly all
modifies with `fuel` add a key to a station that already had an edit.

The gate is strict on a region: few OSM stations have fuel tags, so few spider-country-key triples reach 20
compared stations. On the planet, more will pass, and the count above is a floor. Spot checks of the edits found only
stations of the spider's brand: Q8 stations in Lombardy getting `fuel:lpg=yes`, PTT stations `fuel:diesel=yes`, Shell stations in
Massachusetts `compressed_air=yes` (19 of 20 compared agree).

What the gate stopped:

- `caltex` in Thailand: agrees on 0 of 28 compared diesel stations.
- `shell` in Thailand, `compressed_air`: 9 of 10 agree. With 10 compared stations as for opening hours, it passed and
  put `compressed_air=yes` on 290 stations; with 20, it doesn't.
- `shell` in Switzerland, `compressed_air`: 40 of 51 agree (78%).
- `ptt_th` `fuel:e20` and `fuel:octane_91`: 131 of 132 and 80 of 80 agree where OSM has the key, but the stations
  that list three or more fuels and lack these count as `no`, which brings both to 68%.
- `q8_italia` `fuel:diesel` and `fuel:octane_95`: 114 of 114 agree, but Q8 gives `yes` to every matched station, so it
  says nothing about the one station.

### Stores at fuel stations

OSM maps the shop at a station in two ways: as its own `shop=convenience` node or building inside the forecourt, or
with `shop=convenience` on the `amenity=fuel` feature itself. ATP has the shop either as a store of its own, from a
convenience chain such as Coop Pronto or 7-Eleven, or as `shop=yes` on the station.

| region | ATP station = OSM station | ATP station = OSM shop | ATP store = OSM station |
|---|---:|---:|---:|
| Massachusetts | 554 | 3 | 4 |
| Lombardy | 1,996 | 0 | 0 |
| West Midlands | 483 | 0 | 0 |
| Berlin | 569 | 1 | 0 |
| Switzerland | 1,277 | 8 | 26 |
| Thailand | 1,986 | 0 | 0 |
| Brazil Sudeste | 2,346 | 0 | 0 |

- **ATP store = OSM station.** 27 of the 30 are OSM features tagged both `amenity=fuel` and a shop, such as 15 Coop
  Pronto and a Migrolino in Switzerland, Cumberland Farms and 7-Eleven in Massachusetts, and five garages with
  `shop=car_repair` and a pump that Renault and Mitsubishi dealers matched. The store's contacts and hours go onto the
  combined feature, as before; it gets no `fuel` edits. The other three are ATP Shell charging stations in
  Switzerland matched to an OSM fuel station; charging stations make no edits.
- **ATP station = OSM shop.** 12 ATP stations matched the OSM shop at the station, such as `Shell Shop`, `Avia Shop`
  or `Eni Shop`, 3 to 142 m away. They still get the station's contacts and hours, as before, but no `fuel` edits.
  This is rare enough to leave.

So the shops at stations don't get in the way of the `fuel` edits, which need `amenity=fuel` on both sides.

## What we left out

- **Rebranding** (#995). For a `former_brand` match, such as an OSM 出光 station that ATP lists as apollostation,
  suggest ATP's `brand`, `brand:wikidata` and `name`. The [former brands note](2026-11-18-former-brands.md) warns that
  many stations may still carry the old signs, so this needs a check on imagery before edits go out. Since done; see
  [Rebranded fuel stations](2026-12-01-rebranded-fuel-stations.md).
- **Other values.** `hgv`, `self_service`, `full_service`, `shop`, `payment:*` and `wheelchair`: their values aren't
  `yes` and `no` alone (`hgv=only`, `toilets=customers`), or spiders set them for the whole brand.
- **Overwrites.** Where OSM says `fuel:lpg=no` and the spider `yes`, nothing changes. Stations do add and drop fuels,
  but a gated spider still gives some wrong values, and a mapper's `no` is more likely right.
- **The government registers.** Once ATP gives them a license, they would be the best source of per-station fuels in
  Italy and Great Britain.
- **The planet.** The gate passes and the number of edits on the planet are yet to be seen, after the next weekly
  run.
