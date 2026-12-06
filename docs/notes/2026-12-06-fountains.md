# Fountains

Since [2026-11-06](2026-11-06-waste-baskets-fountains-toilets.md), OSMDiffs matches the fountains of AllThePlaces
(ATP) to OSM fountains and drinking water points, but proposed no edits for them, since they have no contacts or
opening hours. Zürich's register of fountains, which the `stadt_zuerich_ch` spider reads, says what each fountain's
trough, column and sculpture are made of. This change proposes those materials, and the fountain's number, under a
topic `fountain` of their own.

## What ATP has

In the ATP run of 2026-11-28, four spiders have fountains or drinking water points:

| spider | features | other keys |
|---|---:|---|
| `stadt_zuerich_ch` | 1,286 | `ref`, `drinking_water`, `trough:material` (1,012), `column:material` (288), `sculpture:material` (172), each with `:wikidata`, `artist_name` (373) |
| `auckland_council_furniture_nz` | 526 | `ref`, `fountain`, `operator` |
| `seattle_parks_and_recreation_drinking_fountains_us` | 220 | `ref`, `fountain`, `name`, `operator` |
| `melbourne_city_council_drinking_fountains_au` | 338 | `ref`, `fountain`, `operator` |

Zürich's materials are specific (`granite`, `limestone`, `coquina`, `bronze`, …), with the Wikidata ID of each. The
other spiders' `fountain` and `operator` are of a kind that ATP gives for the whole dataset.

## What OSM has

Taginfo on 2026-12-06 has `trough:material` on 3 features, `column:material` on 5, `sculpture:material` on 1, and none
of the `:wikidata` keys. The wiki's [amenity=fountain](https://wiki.openstreetmap.org/wiki/Tag:amenity%3Dfountain)
page lists `trough:material` (or `material`), and `column:material` and `sculpture:material` follow its pattern.

On the Swiss extract of 2026-10-23, ATP of 2026-10-10 matched 1,018 of Zürich's 1,287 fountains, 874 of them OSM
`amenity=drinking_water`. Of the matched OSM fountains:

- None has one of the three material keys. 407 have `material`, nearly always a coarser word for ATP's trough
  material: `stone` where ATP says `granite` (79), `limestone` (24), `marble` (18), and so on; `metal` where ATP says
  `bronze` (87). Only a handful of the 337 compared fountains disagree outright, such as OSM `concrete` and ATP
  `marble`, and for sculptures, OSM's `material=stone` is about the trough under a bronze statue. So `material` doesn't tell
  whether ATP's part material is wrong, and the rules don't compare with it.
- 768 have a `ref`: 761 equal ATP's without `wvz-`, and 7 differ, such as OSM `644` for ATP `wvz-236`, or `781.1`
  for `wvz-781`. 250 have none.
- `artist_name` agrees on 19 of 146: ATP abbreviates names and adds trades and places (`H. Markwalder,Bildh.`,
  `O. Münch, Bildhauer`), where OSM has `Hans Markwalder` or `Otto Münch`.
- `drinking_water` agrees on 56 of 78. 17 OSM `amenity=fountain` with `drinking_water=no` are `yes` in ATP, and 25
  OSM `amenity=drinking_water` are `drinking_water=no` in ATP.

## The rules

- **Where.** On an OSM fountain (`amenity=fountain`, `amenity=drinking_water` or `man_made=drinking_fountain`) that
  an ATP fountain matched as `same`.
- **Materials.** `trough:material`, `column:material` and `sculpture:material`, each only if OSM has no value for it.
  The `:wikidata` ID of a material only if it looks like a Wikidata ID, and OSM has no material for that part or the
  same one. Where OSM has another material, neither changes: a mapper may have been there.
- **Ref.** For a spider whose numbers OSM carries without a prefix, as the matcher knows from its ref rule
  (`StripPrefix`), the number without the prefix, if OSM has no `ref`: `ref=322` for `wvz-322`. Today only Zürich's.
- **Another number, no edit.** Where OSM's `ref` is another number than ATP's, the fountain gets no edit at all: the
  matcher took it for ours by distance, and it may be the next fountain.
- **Not edited.** `artist_name`, whose values aren't OSM's, and `drinking_water`, which disagrees too often. Both
  might come later from a cleaner spider.
- **Several sources** that give different values for a key leave it out, and a material's ID with it.
- **Warning.** Every fountain edit has the warning `needs_street_level_verification`: few mappers use these keys, and
  aerial imagery doesn't show what a trough is made of. The warning isn't about fountains, so that other details of
  street furniture can use it too.
- **No creates.** Unmatched Zürich fountains have no name, so they still make no creates.

## Results

The Swiss OSM extract of 2026-10-23 and ATP of 2026-10-10 filtered to `addr:country=CH`, with main at f8b6d75 and
with this change:

| measure | main | change |
|---|---:|---:|
| modifies | 16,631 | 17,574 |
| creates | 1,436 | 1,436 |
| modifies with topic `fountain` | 0 | 943 |
| modifies with other changes too | | 0 |
| other edits changed or lost | | 0 |

The 943 fountain edits set:

| key | edits |
|---|---:|
| `trough:material` | 859 |
| `trough:material:wikidata` | 843 |
| `column:material` | 261 |
| `column:material:wikidata` | 255 |
| `sculpture:material` | 155 |
| `sculpture:material:wikidata` | 149 |
| `ref` | 250 |

All come from `stadt_zuerich_ch`, and all carry the warning. 16 trough materials, 6 column materials and 6 sculpture
materials come without an ID. The fountain at Steinwiesstrasse/Wilfriedstrasse (OSM node 5302638662, `ref=322`) gets `trough:material`
and `column:material` `granite`, with `Q27321006`.

On the other [eval regions](2026-11-06-eval-regions.md), nothing changes. No ATP fountain there has these keys: the
only spiders with fountains are those above, in Switzerland, New Zealand, the US state of Washington and Australia,
and only Zürich's has materials or a ref rule. So these regions weren't run again.

## What we left out

- **The webapp** should show the warning `needs_street_level_verification` in words, and point to street-level
  photos.
- **`artist_name` and `drinking_water`** from Zürich; see above. The spider might write full names without the trade.
- **The other material key.** OSM's `material` on 407 matched fountains could become `trough:material` where it agrees
  with ATP's, but that would be a change of tagging scheme, which needs a community decision.
