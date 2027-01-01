# Address suggestions: which countries to turn on

*December 2026. Stage 4 of
[#1158](https://github.com/brawer/osmdiffs/issues/1158); follows
[`2026-12-08-address-splitting.md`](2026-12-08-address-splitting.md).*

Until now, `make_edits` suggested `addr:street` and `addr:housenumber`
in no country. It only counted what it would suggest, because the
plan was to turn suggestions on country by country, once a labelled
sample showed they are right often enough. This note is that sample.
It turns them on in Switzerland, Germany, France and the United
Kingdom. Italy, Brazil and the US wait for the fixes listed at the
end.

## How we measured

We ran the pipeline up to `make_edits` on seven regions, with
suggestions turned on everywhere. We used AllThePlaces (ATP) run
`2026-12-26-13-32-33`, cut to each region's bounding box, and OSM
extracts from `download.openstreetmap.fr` of 2026-12-17 to 2026-12-31.
For each suggestion we looked at three things:

- **Nearby OSM addresses**: every OSM node or way with `addr:street`
  and `addr:housenumber` within 60 m of the feature.
  - *confirmed*: one of them has our street and house number.
  - *near number*: one has our street, with a house number within 20
    of ours.
  - *conflict*: one within 15 m has our house number, but on another
    street. This is the clearest sign of a wrong street.
  - *none nearby*: OSM has no address within 60 m.
- **Distance to the street**: how far the feature is from the nearest
  OSM highway whose `name` is the suggested `addr:street`.
- **A labelled sample**: 50 random pre-approved suggestions per
  country (40 in London), not counting those with only a street. We
  read each one against the ATP line, the
  nearby OSM addresses and the distance to the street.

The counts below are for the suggestions that would be pre-approved,
on OSM features without any address, and that have a house number.

| region | suggestions | confirmed | near number | conflict | none nearby | street ≥ 400 m | sample right |
|---|---:|---:|---:|---:|---:|---:|---:|
| DE: Nordrhein-Westfalen | 4,173 | 80% | 15% | 0.0% | 2% | 0.1% | 49 of 50 |
| CH: Switzerland | 3,827 | 80% | 12% | 0.5% | 2% | 1.5% | 47 of 50 |
| GB: Greater London | 1,842 | 18% | 60% | 0.6% | 12% | 1.7% | 40 of 40 |
| FR: Île-de-France | 16,307 | 19% | 30% | 0.3% | 37% | 0.9% | 37 of 37 |
| IT: Lombardia | 972 | 35% | 20% | 1.0% | 33% | 3.6% | 45 of 48 |
| BR: Sudeste | 1,488 | 4% | 5% | 0.1% | 80% | 3.6% | see below |
| US: Northeast | 17,004 | 39% | 15% | 1.2% | 36% | 7.0% | 41 of 50 |

In Germany and Switzerland, OSM already has the same address nearby
for 80% of the suggestions. London and Paris have fewer OSM addresses,
but most of those nearby are on our street with a house number close
to ours.

## What went wrong

- **A street of the same name farther away.** The street lookup
  searches about 2 km around the feature. Where the street name in
  ATP is postal rather than OSM's, the lookup can find another street
  with that name: `47 High Street, Tooting` became `High Street`,
  while OSM's addresses there are on `Tooting High Street`, and
  `627 Rainham Road` became `Rainham Road` next to `Rainham Road
  South`. The share of confirmed addresses falls with the distance to
  the street: in London it is 17–24% below 400 m and 0% beyond. Six
  percent of the London suggestions at 400 m or more are conflicts,
  against under 1% closer by. This is the main problem in Italy
  (`VIA GIUSEPPE GARIBALDI, 1C` at 899 m) and the US.
- **US routes.** Lines that name a state or US route are written as
  the route's ref or the local road name: `401 STATE ROUTE 10` became
  `NJ 10`, `346 State Route 940` became `PA 940`, `2337 Route 157`
  became `Fryburg Road`, and `143 Country Ridge Rd` became `Route
  303`, which is wrong. All 9 wrong or doubtful ones of the 50 in the US
  sample are like this.
- **`Via` against `Viale`.** In Lombardia, `Via Giuseppe Eugenio
  Luraghi, 11` found a street of that name, while the OSM addresses
  around it say `Viale Giuseppe Eugenio Luraghi`.
- **A postcode read as the end of a range**, in Switzerland:
  `Rue du Sablon, 16 - 1110 – Morges` gave `16-1110`, and `Rue de la
  Gare, 17 - 1260 Nyon` gave `17-1260` on a street named `Nyon`.
- **Placeholders**: `0`, and `99999` from `gov_geodae_fr` (47 in
  Île-de-France), were suggested as house numbers.
- **Streets without a number**: 1,722 of the 18,029 pre-approved
  suggestions in Île-de-France had only `addr:street`, mostly schools
  from `enseignement_premier_second_degre_fr` (`Rue Auguste Delaune`)
  and post offices. Whether to suggest these at all is
  [#1203](https://github.com/brawer/osmdiffs/issues/1203).

House numbers also come in several forms that OSM writes otherwise in
places: `3 B` and `6 b` against `3b` in Switzerland, `266/270` and
`161/167` against `266-270`, and `1/C` and `34 A` in Italy. We left
these as they are for now.

Brazil's suggestions look right when we read them, but OSM has almost
no addresses there to check them against (80% have none within
60 m), and 3.6% are 400 m or more from the street. So we can't yet
say that they are right often enough.

## What changes

- `COUNTRIES` in `src/pipeline/edits/address.rs` is `CH`, `DE`, `FR`
  and `GB`.
- An address with no house number, or with a placeholder (`0`, or
  four or more nines), is never pre-approved. A placeholder house
  number isn't suggested at all.
- `spider-stats.parquet` counts, by country, how our address compares
  with OSM's where the matched OSM feature already has one
  (`osm_same`, `osm_other_street`, `osm_other_housenumber` in
  `addresses`). This gives the same check as the *confirmed* column,
  with every weekly run and for every country, so that we can see
  whether a country that is on gets worse, and whether one that is
  off is ready.

## Before turning on more countries

1. **Limit the distance to the street.** Accept a street only if it
   passes within about 200 m of the feature. The street table keys
   streets by 1 km cells, so this needs either finer cells or a
   distance check against the street's kept nodes. This would fix
   most of the wrong streets in all countries, and is what Italy and
   the US need most.
2. **US routes**: suggest nothing, or only unapproved, when the line
   names a route (`Route 10`, `State Route 940`, `US Hwy 22`) and the
   street we found doesn't share its words.
3. **The Swiss postcode after a range**: don't read `N - NNNN Town` as
   a range when `NNNN` is the feature's postcode.
4. **Brazil**: check the distance, then label a sample against
   another source of addresses.

Scripts and results are in the project files under
`address-suggestions-1158/`.
