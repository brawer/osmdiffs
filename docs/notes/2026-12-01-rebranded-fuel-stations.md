# Rebranded fuel stations

In Japan, Idemitsu brought its 出光 (Idemitsu) and Showa Shell stations under one brand, apollostation. AllThePlaces
(ATP) lists all of them as apollostation, while OpenStreetMap (OSM) still tags most as 出光 or Shell. Since the
[former brands note](2026-11-18-former-brands.md), such stations match with the rule `former_brand`, but got no edit
to the brand. This change, for [#995](https://github.com/brawer/osmdiffs/issues/995), suggests the new brand, under
a topic `brand` of its own and with the warning `former_brand`.

## The rules

- **Where.** On an OSM feature that an ATP feature matched as `same`, where every OSM `brand:wikidata` is one that
  the ATP brand replaced in the ATP feature's country (the table in
  [`former_brands.rs`](../../src/matchers/former_brands.rs)). An OSM station tagged with both a former brand and
  another brand, such as `出光;ENEOS`, gets nothing. So far, all such matches are fuel stations in Japan.
- **Brand.** ATP's `brand`, `brand:wikidata` and `brand:<language>`, such as `brand=apollostation` and
  `brand:ja=アポロステーション`. An OSM `brand:<language>` that ATP lacks, such as `brand:ko=쇼와셸`, is removed, since it
  names the old brand.
- **Names, only where they are just the old brand.** `name` becomes ATP's `brand` if it is a name of the old brand;
  `name:<language>` becomes ATP's `brand:<language>`, or is removed if ATP has none. `short_name` and
  `short_name:<language>` are removed if they are a name of the old brand. A name such as `出光 下長尾SS` or `宇佐美`
  stays. The names of the old brand are OSM's `brand` and `brand:<language>`, and those that the name-suggestion-index
  (NSI) gives, matchNames included, for any brand that ATP's brand replaced there. NSI files Showa Shell stations
  under Shell (`Q110716465`), with `昭和シェル` and `昭和シェル石油`, while 201 OSM stations still use Showa Shell
  Sekiyu (`Q277115`), which NSI has no fuel stations for. Without the NSI names, 158 OSM names `昭和シェル` stayed.
- **The warning `former_brand`** on every such edit, since a station may still have the old signs; see below.

## Has the rebranding happened?

Not everywhere, as far as we can tell. Idemitsu announced the apollostation brand in
[September 2023](https://www.idemitsu.com/en/news/2023/230929.html). In
September 2026, [Car Watch](https://car.watch.impress.co.jp/docs/news/2144454.html) reported that from 1 October,
services are offered under names starting with "idemitsu" or "apollostation". No source we found says that all old
signs are gone. Idemitsu's station finder, which the ATP spider `apollostation_jp` reads, can't tell either: it gives
a business name for only 1,406 of its 5,634 stations (1,400 apollostation, 3 出光, 2 シェル), and the spider sets the
brand for all of them. That is why each edit carries the warning, so that someone checks imagery or the place before
the edit goes out.

## Results

ATP of 2026-11-21, `addr:country=JP`, against the openstreetmap.fr extract of Japan of 2026-11-05. Apart from the
new topic, the edits are the same as on `main`: every other change of every edit, and every create.

| | `main` | this change |
|---|---:|---:|
| edits | 192,767 | 192,771 |
| edits with topic `brand` | | 1,151 |
| … of which only `brand` | | 4 |

Nearly all stations already had an edit, mostly `phone` and `website` from ATP, which now goes along with the brand.

| OSM `brand:wikidata` | edits | `name` changes |
|---|---:|---:|
| Idemitsu `Q2216770` | 732 | 649 |
| Shell `Q110716465` | 218 | 198 |
| Showa Shell Sekiyu `Q277115` | 201 | 188 |

The changes, by key:

| key | changes | of which removals |
|---|---:|---:|
| `brand:wikidata` | 1,151 | |
| `brand:en`, `brand:ja` | 1,145 each | |
| `brand` | 1,133 | |
| `name:ja` | 1,099 | |
| `name:en` | 1,038 | |
| `name` | 1,035 | |
| `short_name`, `short_name:ja`, `short_name:en` | 131, 131, 130 | all |
| `name:ja-Latn`, `name:ja-Hira`, `brand:ja-Hira` | 17, 4, 1 | all |

The old names: `出光` 627, `昭和シェル` 330, `昭和シェル石油` 26, `Shell` 15, `IDEMITSU` 15, `シェル` 10, and a few
others in other spellings. The names that stay are 22 `apollostation`, already the new brand, and 94 names of the
place, such as `出光 湯田SS`, `昭和シェル石油 （株）かまや石油`, `金田石油 五料給油所` or `宇佐美` (an operator of
stations). 18 stations already had `brand=apollostation` but an old `brand:wikidata`.

## What we left out

- **Names of the place.** `出光 湯田SS` might become `apollostation 湯田SS`, but how the station calls itself now is
  for a person to see. ATP gives the branch (`湯田SS`) but no name.
- **`operator`.** Some OSM stations carry the old brand as operator, such as `operator=出光` (11) or `Shell` (12);
  most operators are local companies, such as 北海興業, and ATP gives none, so we leave it.
- **Other countries.** The table of former brands has only Japan.
