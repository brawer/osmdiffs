# `conflated.parquet`

*Looking to download this file rather than read about its format? See
[downloading the current output](README.md#downloading-the-current-output).*

For every feature [AllThePlaces](https://alltheplaces.xyz/) scrapes
that plausibly maps to something in
[OpenStreetMap](https://www.openstreetmap.org/), this file has one row
pairing the AllThePlaces feature with whichever OpenStreetMap feature
it was matched to — or with no OpenStreetMap match at all, if none was
found.

It also has rows with an OpenStreetMap feature but no AllThePlaces
feature, for OpenStreetMap features that may no longer exist; see
below.

This is a [GeoParquet 2.0-rc.1](https://github.com/opengeospatial/geoparquet/blob/v2.0.0-rc.1/format-specs/geoparquet.md)
file (2.0 hasn’t had its final release yet, but this is the newest spec
available, and the on-disk format isn’t expected to change again before
it does). In practice that means any GeoParquet-aware tool — QGIS,
kepler.gl, GeoPandas — can open it directly and will find both
geometry columns on its own, without being told where to look.

## Schema

```text
atp                                          STRUCT, nullable
  tags        MAP<UTF8, UTF8>                non-null map, non-null keys and values
  fetched                                    STRUCT, non-null
    timestamp TIMESTAMP(ms, UTC)             non-null
    spider    UTF8                           non-null
    source_uri UTF8                          nullable
  address_line                               STRUCT, nullable — null if AllThePlaces gave no one-line address, see below
    text      UTF8                           non-null — the one-line address
    unparsed  LIST<UINT32>                   non-null — run lengths, empty if all of text was understood
atp_geometry  BINARY (WKB)                   nullable — null exactly when atp is null

osm                                          STRUCT, nullable
  type        UTF8                           non-null ("node" | "way" | "relation")
  id          UINT64                         non-null
  tags        MAP<UTF8, UTF8>                non-null map, non-null keys and values
  modified                                   STRUCT, non-null
    timestamp TIMESTAMP(ms, UTC)             non-null
    version   UINT32                         non-null
  way_members LIST<UINT64>                   nullable — present only when type = "way"
  relation_members LIST<STRUCT>              nullable — present only when type = "relation"
    type      UTF8                           non-null ("node" | "way" | "relation")
    id        UINT64                         non-null
    role      UTF8                           nullable — null if OSM gives the member no role
osm_geometry  BINARY (WKB)                   nullable — null exactly when osm is null

match                                        STRUCT, non-null
  relation    UTF8                           non-null ("same" | "located_in" | "missing_in_osm" | "deletion_candidate")
  score       FLOAT                          nullable — 0.0 to 1.0, null unless relation = "same"
  evidence                                   STRUCT, non-null
    rule        UTF8                         nullable — which rule decided, see below
    rules       LIST<UTF8>                   non-null — rule and every other rule that agrees, empty if rule is null
    distance_m  FLOAT                        nullable — null unless both atp and osm are present
    agreeing_tags LIST<UTF8>                 non-null, may be empty — tags on both sides whose values agree
    disagreeing_tags LIST<UTF8>              non-null, may be empty — tags on both sides whose values differ
    local_share FLOAT                        nullable — only for deletion candidates by brand
    position    UTF8                         nullable — "google_camera_coords" if atp_geometry was corrected, see below
    position_shift_deg FLOAT                 nullable — how far atp_geometry was moved east, in degrees
    similar_osm LIST<STRUCT>                 nullable — for missing_in_osm and located_in, see below
      type      UTF8                         non-null ("node" | "way" | "relation")
      id        UINT64                       non-null
      distance_m FLOAT                       non-null
      by        UTF8                         non-null ("category" | "name")

importance    FLOAT                          non-null, 0.0 to 1.0

address                                      STRUCT, nullable — null without tags and context, see below
  tags        MAP<UTF8, UTF8>                non-null map, non-null keys and values; empty unless OSM confirmed the street
  context     STRUCT                         nullable — looked up at the feature's location, see below
    country   STRUCT                         nullable
      code    UTF8                           non-null, ISO 3166-1 alpha-2, such as "CH"
      wikidata_id UTF8                       nullable, such as "Q39"
      near_border BOOLEAN                    non-null — within about 200 m of the border, see below
    state     STRUCT                         nullable
      code    UTF8                           nullable, ISO 3166-2, such as "CH-ZH"
      wikidata_id UTF8                       nullable, such as "Q11943"
      near_border BOOLEAN                    non-null — within about 200 m of the border, see below
      names   MAP<UTF8, UTF8>                non-null map — by BCP 47 language tag, in its official languages, see below
      osm_tag STRUCT                         nullable — how OSM tags it, where we know, see below
        key   UTF8                           non-null ("addr:state" | "addr:province")
        value UTF8                           non-null, such as "CA" or "東京都"
        expected BOOLEAN                     non-null — whether addresses in OSM usually have the tag
    city      STRUCT                         nullable — the unit that OSM's addr:city names, see below
      wikidata_id UTF8                       nullable, such as "Q72"
      names   MAP<UTF8, UTF8>                non-null map — by BCP 47 language tag, such as {"de": "Zürich"}
      osm_tag STRUCT                         nullable — how OSM spells it, where we learned it, see below
        key   UTF8                           non-null ("addr:city")
        value UTF8                           non-null, such as "Biel/Bienne"
    neighbourhood STRUCT                     nullable — only where addresses name one, such as Turkey, see below
      wikidata_id UTF8                       nullable
      names   MAP<UTF8, UTF8>                non-null map — by BCP 47 language tag, as for city
      osm_tag STRUCT                         nullable — how OSM tags it, where we learned it
        key   UTF8                           non-null, such as "addr:neighbourhood" or "addr:suburb"
        value UTF8                           non-null, such as "Halkapınar Mahallesi"
    postcode  STRUCT                         nullable — null where too few OSM addresses tell, see below
      osm_tag STRUCT                         non-null — as for state
        key   UTF8                           non-null ("addr:postcode")
        value UTF8                           nullable — as OSM writes it, such as "8001", where found
        expected BOOLEAN                     non-null — whether addresses in OSM usually have the tag
    official_languages LIST<UTF8>            non-null, non-null items — BCP 47 tags, such as ["de-CH", "fr-CH"], see below
    claims    LIST<STRUCT>                   non-null, non-null items; empty unless OSM records several countries' claims, see below
      country STRUCT                         non-null — as for context.country
      state   STRUCT                         nullable — as for context.state
      official_languages LIST<UTF8>          non-null — as for context.official_languages
      boundaries LIST<UTF8>                  non-null — the OSM boundaries this country claims, such as "relation/3788485"

warnings      LIST<STRUCT>                   non-null, mostly empty — what a reviewer should check, see below
  code        UTF8                           non-null, such as "side_nearby"
  params      LIST<UTF8>                     non-null, may be empty — details, such as "way/123"
```

A few things worth calling out that aren’t obvious from the above:

- **`osm` is `null` whenever nothing in OpenStreetMap matched.** That
  can happen for perfectly ordinary reasons — it doesn’t mean anything
  is wrong with the conflation pipeline; rather, it’s a signal that
  the feature may be missing from OpenStreetMap.
- **`atp` is `null` for OpenStreetMap features that may be gone.**
  AllThePlaces covers far less than OpenStreetMap, so an OpenStreetMap
  feature without a match usually means nothing, and gets no row. It
  only gets one, with `atp` null, when there is a strong signal that
  AllThePlaces would list it if it still existed: its
  `brand:wikidata`, `network:wikidata` or `operator:wikidata` names a
  brand, network or operator whose features of the same kind
  AllThePlaces lists in that country (the kind includes the main
  category, so the pharmacy in a Walmart store is no candidate just
  because AllThePlaces lists Walmart supermarkets); or, without such Wikidata IDs,
  its `brand`, `network` or `operator` has a name for which
  AllThePlaces lists such features; or it is a public transport stop
  in Switzerland or Liechtenstein, or in the enclaves of Büsingen and
  Campione that Swiss public transport serves, with an ID that the
  Swiss register doesn’t know; or it is such a stop without IDs, far
  from any stop in the register. For brands, networks and operators,
  enough of their OpenStreetMap features nearby must also have been
  matched, since AllThePlaces often lists only part of a brand. See
  [the evaluation](../notes/2026-11-05-deletion-candidates.md) and
  [local coverage](../notes/2026-11-09-local-deletion-coverage.md).
- **`atp_geometry`/`osm_geometry` sit outside the `atp`/`osm` structs**,
  at the top level of the file, rather than next to the rest of each
  side’s data — GeoParquet requires geometry columns to live at the
  schema root, which is what lets a generic GIS tool discover them on
  its own instead of needing to be told where to look.
  `osm_geometry` is the file’s designated primary geometry column,
  since OpenStreetMap is the dataset a reviewer is actually meant to
  correct.
- **`atp.fetched` and `osm.modified` mirror each other on purpose**:
  both answer “who produced this side of the row, and when” —
  `atp.fetched` for AllThePlaces’ own scrape, `osm.modified` for
  OpenStreetMap’s own edit metadata (the timestamp and version number
  of that feature’s most recent edit). We don’t preserve OpenStreetMap’s
  full edit history here, only its current state as of the database
  snapshot this file was built from.
- **`atp.fetched.source_uri`** is the URL that AllThePlaces fetched the
  feature from (its `@source_uri`), or null if the spider doesn't say.
  It's often not a page for people: many spiders read a JSON or XML
  API, or a Shapefile, so look at the feature's `website` first when
  you want a page that shows the store. Like the other `@` properties
  of AllThePlaces, it isn't in `atp.tags`, which only holds OSM-style
  tags.
- **One-line addresses.** AllThePlaces is moving its unsplit address
  lines from `addr:street_address` and `addr:full` to
  `@addr:street_address` and `@addr:full`, and gives both forms
  while it does. We read either, and take the `@` form where both are
  given. The line goes into [`atp.address_line`](#one-line-address), whether
  or not a street matched, and never into `atp.tags`. A one-line
  `addr:street` without `addr:housenumber` is also the line, but stays
  in `atp.tags` too, since OpenStreetMap has that tag as well.
- **We deliberately don’t carry OpenStreetMap’s changeset ID.** A
  changeset number resolves, via OSM’s own public API, to the account
  that made the edit — unlike a node/way/relation ID, which only
  identifies a place. See
  [#730](https://github.com/brawer/osmdiffs/issues/730) for the
  full reasoning and trade-offs.
- **`osm.way_members`/`osm.relation_members` are `null`, not an empty
  list, when they don’t apply** — a `null` `way_members` means “this
  isn’t a way”, not “this way has no members”. Only one of the two is
  ever non-`null` for a given row, matching `osm.type`. `way_members`
  is a way’s node references, in OpenStreetMap’s declared order.
  `relation_members` is a relation’s members, also in declared order,
  each with its own type (node/way/relation), ID, and role (e.g.
  “outer”, “inner”, or `null` if OpenStreetMap doesn’t record one).

## Match

`match` says what the pipeline decided about a row, and why, so you
can pick the rows you trust enough for your purpose without redoing
the matching.

`match.relation` is one of:

- `same`: the AllThePlaces and OpenStreetMap features are the same
  thing.
- `located_in`: the AllThePlaces feature is inside another business,
  such as a pharmacy inside a supermarket, and OpenStreetMap has no
  feature of its own for it. `osm` is the host, so this row says where
  to add it. Never use its tags for editing the host. The exception
  is a postal partner (`post_office=post_partner`, or an
  `amenity=post_office` that is `located_in` another business, such
  as a FedEx ShipSite in an Office Depot), a postal counter that
  OpenStreetMap maps with `post_office` tags on its host; see rule
  `post_partner`. Likewise an ATM (`amenity=atm`) or a money transfer
  agent (`amenity=money_transfer`), which OpenStreetMap maps as
  `atm=yes` or `money_transfer=*` on its host; see rules `service`
  and `atm_bank`.
- `missing_in_osm`: nothing in OpenStreetMap matched the AllThePlaces
  feature (`osm` is null).
- `deletion_candidate`: nothing in AllThePlaces matched the
  OpenStreetMap feature, and something suggests that it is gone (`atp`
  is null).

More relations may come. Treat values you don't know as "none of
these".

`match.score` is the matcher's score, from 0.0 to 1.0. Scores of
different rules don't mean the same: a transit stop matched by name
scores lower than one matched by its ID, even when both are right.

`match.evidence.rule` says which rule decided:

| relation | rule | meaning |
|---|---|---|
| `same` | `official_id` | same official ID, such as a French school's UAI or the National Register number of a US historic place |
| `same` | `brand_wikidata` | same `brand:wikidata` |
| `same` | `former_brand` | OSM `brand:wikidata` is a brand that the ATP brand replaced in that country, such as Idemitsu for apollostation in Japan |
| `same` | `contact` | same phone number or email address |
| `same` | `brand_name` | same `brand`, `operator` or `network` name, also by a name from the name-suggestion-index; when both sides have `brand:wikidata` but share no ID, only if the name-suggestion-index has none of OSM's IDs, such as an OSM FamilyMart in Japan still tagged with `Q1191685`, the company, which the name-suggestion-index replaced with `Q11247682`, the brand |
| `same` | `brand_in_name` | OSM feature without a brand whose `name` begins with the ATP brand, operator or network, such as `ローソン能美寺井店` for Lawson |
| `same` | `brand_domain` | website on a domain of the brand |
| `same` | `address` | same street address, with a name that fits |
| `same` | `same_id` | transit stop with the same IFOPT ID or `uic_ref` |
| `same` | `same_stop` | another platform of the same transit stop |
| `same` | `name` | transit stop with a similar name |
| `same` | `ref` | street furniture, such as a post box, with the same reference |
| `same` | `kind` | street furniture of the same kind close by |
| `same` | `brand` | car park (`amenity=parking`) of the same brand or operator, by Wikidata ID, `brand`, `operator` or `name`, containing the ATP point or within 10 m |
| `same` | `position` | car park without brand or operator (or an ATP car park without one) containing the ATP point or within 5 m, unless OSM tags it `access=private`, `customers`, `permit`, `delivery` or `no`, or its area holds more than 150 m² per ATP `capacity` space |
| `same` | `post_partner` | postal partner: an OSM `post_office=post_partner` (or `amenity=post_office`) of the same postal brand within 30 m |
| `same` | `post_partner_name` | postal partner: an OSM partner of the same postal brand that is also the host by name, within 100 m |
| `same` | `atm` | ATM: an OSM `amenity=atm` whose `brand`, `operator` or `network` (or else `name`) agrees, within 30 m |
| `same` | `money_transfer` | money transfer agent: an OSM `amenity=money_transfer` of the same network, or a feature whose `money_transfer` names the network, within 100 m |
| `located_in` | `department` | a department of a store of the same brand, such as a Publix pharmacy in a Publix supermarket |
| `located_in` | `located_in` | the host named by the `located_in` or `located_in:wikidata` tags, such as a Starbucks in a Target |
| `located_in` | `address_host` | in the US and Canada, without `located_in` tags, the store or mall that the one-line address names before the street, such as Staples in `Staples, 89 Union St` or the mall in `Oakdale Mall, 601 Harry L Drive`, by its whole `name` or `brand` (a trailing store number in the line, and a trailing `Market`, `Supermarket`, `Store` or `Mall` on either side, don't count) |
| `located_in` | `post_partner` | a postal partner, such as a DHL counter in a kiosk, in the OSM store whose name ATP gives, within 100 m; the edits add the `post_office` tags to the store |
| `located_in` | `service` | an ATM or money transfer agent in the OSM store or bank that ATP names, by `located_in:wikidata`, `located_in`, an agent's `name`, or for some spiders the `branch`, within 100 m; the edits add `atm=yes` or `money_transfer=*` to the host, and for an ATM `atm:operator` and `atm:network` unless the host is of the ATM's own brand. The host is no deletion candidate, but doesn't count for local coverage |
| `located_in` | `atm_bank` | an ATM without another host, in an OSM `amenity=bank` of its own bank within 50 m; the edits add `atm=yes`. The bank may still be a deletion candidate, since banks close and keep the ATM; then it gets no edits. An ATM gets neither host if OSM has an `amenity=atm` of its brand, or without one, within 50 m |
| `located_in` | `charging_station` | a charge point that OSM doesn't map on its own, in the OSM charging station that contains it or is within 50 m |
| `located_in` | `mall` | a shop, restaurant, hotel or school that nothing matched and that has no other host in OSM, inside an OSM shopping mall (`shop=mall`), or within 30 m of a mall mapped as a node, unless the mall has the feature's `brand:wikidata`, its `name` or `brand` begins with the feature's, or it has another category that agrees with the feature's, as when OSM tags a store or post office as a mall. A mall with tenants is never a deletion candidate |
| `located_in` | `department_store` | like `mall`, but inside the area of an OSM department store (`shop=department_store`), never near a node, and never for a department store itself; many Japanese chains have shops in department stores such as Tsuruya in Kumamoto. Tried after `mall`, so a shop in a department store inside a mall is `located_in` the mall. A department store with tenants is never a deletion candidate |
| `located_in` | `counter` | a fast-food restaurant or café that nothing matched and that has no other host in OSM, inside an OSM convenience store (`shop=convenience`) or fuel station (`amenity=fuel`), or within 5 m of its outline or node, unless the store has the feature's `brand:wikidata` or its `name` or `brand` begins with the feature's; brands such as Krispy Krunchy Chicken sell from counters in such stores. Tried before `mall` and `department_store`. A store with a counter is never a deletion candidate |
| `deletion_candidate` | `wikidata` | brand, network or operator by Wikidata ID |
| `deletion_candidate` | `name` | brand, network or operator by name |
| `deletion_candidate` | `swiss_transit_id` | Swiss stop whose ID the register doesn't know |
| `deletion_candidate` | `swiss_transit_stop` | Swiss stop without IDs, far from any in the register |

`match.evidence.distance_m` is the shortest distance in meters between
the two geometries: 0 when the AllThePlaces point lies inside the
OpenStreetMap building. `match.evidence.agreeing_tags` lists the tags whose
values agree on both sides, such as `phone` or `opening_hours`,
compared without regard to case and spacing. Phone numbers, email
addresses and websites are compared as the matchers compare them:
phone numbers in their international form, so `+41 44 123 45 67` and
`044 123 45 67` agree in Switzerland, and websites without scheme,
`www.` or tracking parameters. Opening hours are compared as weekly
schedules, so `24/7` and `Mo-Su 00:00-24:00` agree; rules for public
or school holidays are left out of the comparison.
`match.evidence.disagreeing_tags` lists the tags of the same kinds that
both sides have but whose values don't agree, so a tag that is in
neither list is missing on at least one side. A value that can't be
compared, such as a phone number that doesn't parse, counts as
different.

`match.evidence.rules` lists `match.evidence.rule` together with every
other rule whose evidence agrees for the matched OpenStreetMap
feature, in the order of the table above. The matcher tries its rules
in that order and the first that agrees decides, so a `brand_name`
match whose phone numbers also agree has the rule `contact`; its
`rules` are `[contact, brand_name]`. The rules that come after the one
that decided are checked as they would be if it hadn't, except for the
distance limits that only apply to the deciding rule: `address`
matches only within 150 m (30 m for a shop without a name). For the
transit, street furniture, postal partner, `located_in` and deletion candidate rules,
`rules` holds `rule` alone.
`match.evidence.local_share` is, for deletion candidates by
brand, the share of OpenStreetMap features of that brand nearby that
AllThePlaces matched; it is at least 0.5, or the row wouldn't be here.

`match.evidence.position` is null when `atp_geometry` is where
AllThePlaces put the feature, which is nearly always. It is
`google_camera_coords` for a `same` row of a spider whose positions
are often the camera center of a Google Maps URL, about 0.0022° of
longitude west of the place, when the feature matched better at the
corrected position. Then `atp_geometry` is the corrected position, and
`match.evidence.distance_m` is measured from it.
`match.evidence.position_shift_deg` says how far it was moved east, in
degrees of longitude; subtract it to get the position AllThePlaces
gave. See
[`2026-11-16-google-camera-coords.md`](../notes/2026-11-16-google-camera-coords.md).
Such a row also has the warning `position_corrected` (see
[Warnings](#warnings)), which carries the same; tools should read that
instead, since `position` and `position_shift_deg` will go
([#1323](https://github.com/brawer/osmdiffs/issues/1323)).
A `missing_in_osm` row of such a spider keeps the position
AllThePlaces gave, since the feature matched nothing at either
position, and has the warning `position_suspect` instead.

`match.evidence.similar_osm` lists, for `missing_in_osm` and
`located_in` rows, the OpenStreetMap features within 100 m that are
most like the AllThePlaces feature, nearest first:

- `by: "category"`, the nearest one with a category (`shop`,
  `amenity`, `tourism`, `leisure`, `healthcare`, `craft` or `office`)
  that is one of the AllThePlaces feature's, or forms one of the pairs
  that a business often has on the two sides, such as
  `amenity=pharmacy` and `shop=chemist`. All category keys count on
  both sides, so a fuel station tagged `shop=kiosk` as well agrees
  with one that isn't;
- `by: "name"`, the nearest one of any category whose `name`,
  `brand`, `official_name`, `alt_name`, `short_name` or `name:*`
  shares a distinctive word with the AllThePlaces feature's: a word of
  at least four letters that doesn't merely say what kind of place it
  is, such as “Hotel” or “Restaurant”, and that isn't in either
  feature's `addr:city`, `addr:street`, `addr:suburb`, `addr:place`,
  `addr:street_address` or `addr:full`, so that an estate agent with
  the town in its `official_name` isn't like the bank next door. This
  catches a hotel that OpenStreetMap maps as its restaurant.

One feature that is both is listed once, as `category`. For
`located_in`, the host itself doesn't count. Such a feature is often
the place itself, under another name, without a brand, of another
kind, or mapped some distance away, so `edits.parquet` proposes no new
feature then. It is null when there is none, and for the other
relations.

```sh
duckdb -c "
SELECT match.relation, match.evidence.rule, count(*)
FROM read_parquet('conflated.parquet')
GROUP BY ALL ORDER BY 3 DESC;
"
```

Some SQL engines reserve `MATCH` as a keyword; there, write `"match"`.

### Estimating the precision of a rule

Whether the phone numbers agree is a check on a match that the rule
did not use, so the share of agreeing phones among the rows where a
rule fires and both sides have a phone number says how often the rule
is right. Since `contact` comes before the brand name and address
rules, it takes most of their rows whose phones agree, and
`match.evidence.rule` alone leaves these rules with mostly the rows
whose phones differ. `match.evidence.rules` gives back the rows that a
rule would have decided without `contact`:

```sh
duckdb -c "
SELECT rule,
       count(*) AS both_have_phone,
       round(avg(list_contains(agreeing, 'phone')::INT), 3) AS phone_agrees
FROM (
  SELECT list_filter(match.evidence.rules, lambda r: r <> 'contact')[1] AS rule,
         match.evidence.agreeing_tags AS agreeing,
         match.evidence.disagreeing_tags AS disagreeing
  FROM read_parquet('conflated.parquet')
  WHERE match.relation = 'same'
)
WHERE rule IS NOT NULL
  AND (list_contains(agreeing, 'phone') OR list_contains(disagreeing, 'phone'))
GROUP BY rule
ORDER BY both_have_phone DESC;
"
```

`rule` here is the first rule other than `contact` that agrees, the
one that decides when the phone numbers are left out. Rows matched by
`contact` alone have none and are left out. (The `lambda` syntax needs
DuckDB 1.3 or later; older versions write `r -> r <> 'contact'`.)

Right matches have different phone numbers too, as about one in six
right `brand_wikidata` matches do: one side has an old number, or a
central one. So read the share next to that of `brand_wikidata` as a
reference: if 80% of `brand_wikidata` rows with phones on both sides
agree, and 60% of `brand_name` rows, then about 0.6 / 0.8 = 75% of
`brand_name` matches are right. That holds as long as the rows with
phones on both sides are like the other rows of their rule, and as
long as wrong matches seldom share a phone number. Unlike the
matchers, `agreeing_tags` doesn't leave out numbers that many places share,
such as a brand's hotline, which agree for any two places of the brand;
for a brand with such a number, look at its rows apart. Without
`contact`, the matcher might also have chosen another OpenStreetMap
feature for some of these rows. The same check works for `email` and
`website`.

## Importance

`importance` says how much a row’s place matters to map users, from
0.0 (least) to 1.0 (most), so you can work through the file in
priority order instead of in whatever order it happens to be in. It
is a *relative* position among the rows of this file: `importance >=
0.9` always selects the top tenth of rows, and the same place can get
a different value from one week to the next as other places come and
go.

It combines three signals:

- **Location**: how much the place’s location is looked at on
  OpenStreetMap-based maps, according to
  [OSMViews](https://osmviews.brawer.ch/). A shop on a busy downtown
  street ranks above the same shop in a remote valley.
- **Brand**: how often the Wikipedia articles about the place’s brand,
  operator or network (from its `brand:wikidata`, `operator:wikidata`
  and `network:wikidata` tags) were viewed, according to
  [QRank](https://qrank.toolforge.org/). A place without such a tag, or
  whose brand has no Wikipedia article, is ranked on the other two
  signals alone rather than pushed down.
- **Kind of place**: a coarse, hand-made score by category, so that a
  defibrillator, pharmacy or hospital ranks above a bench or a tree, and
  a shop above an insurance, estate or tax agency.

The exact weights and categories are an implementation detail that
may change; see
[`src/pipeline/importance.rs`](../../src/pipeline/importance.rs) and
[#713](https://github.com/brawer/osmdiffs/issues/713).

## Address

`address` is the street and house number of the AllThePlaces
feature, written as OpenStreetMap would tag them:

```text
{"tags": {"addr:housenumber": "88", "addr:street": "Rue de Boujean / Bözingenstrasse"}}
```

AllThePlaces gives addresses in many shapes: as `addr:street` and
`addr:housenumber`, as one line in `addr:street`,
`addr:street_address` or `addr:full`, and spelled in many ways
(`Bahnhofstr. 12`, `123 Main St`, `Via Roma, 6`). We split the line
into street and house number, and look for an OpenStreetMap street
with that name within about 1 km. Abbreviations such as `Str.` for
`Strasse` and `St` for `Street` are allowed, and so are a street's
names in single languages, such as `name:fr`. When exactly one
nearby street matches, `addr:street` is that street's `name` in
OpenStreetMap, and `addr:housenumber` is the house number as
AllThePlaces gives it.

For a Turkish address, which names its neighbourhood (*mahalle*)
before the street, as in `Kiremitli Mah. Atatürk Cad. No:12`,
`address` also has `addr:neighbourhood` if OpenStreetMap knows a
neighbourhood of that name within about 1 km. It is spelled as
OpenStreetMap spells it there, with `Mahallesi` written out:

```text
{"tags": {"addr:housenumber": "12", "addr:neighbourhood": "Kiremitli Mahallesi", "addr:street": "Atatürk Caddesi"}}
```

A Japanese address names no street, but a district, a block and a
house number, as in `静岡県袋井市上山梨４丁目１番１号`. If the address
writes the numbers as `N番N号`, and the district before them is the
name of a district that OpenStreetMap knows within about 1.5 km,
`address` has `addr:neighbourhood`, spelled as OpenStreetMap spells
the district, and `addr:block_number` and `addr:housenumber` in ASCII
digits. A short form, such as `4-1-1` or `4丁目1-1`, may be land-lot
numbers instead, so it is split only if OpenStreetMap has an address
nearby with the same district and block number, which shows that the
district numbers its blocks. See [the note on Japanese
addresses](../notes/2026-12-26-japanese-addresses.md).

```text
{"tags": {"addr:block_number": "1", "addr:housenumber": "1", "addr:neighbourhood": "上山梨四丁目"}}
```

In Finland, an address may name a staircase and an apartment after
the house number, as in `Pengerkatu 11 A 2` or `Asematie 6 as 4`:
`address` has these in `addr:unit`, as written. In Estonia, the street
is found without `tn` or `tänav`, which OSM leaves out (`Pikk` for
`Pikk tn`). See "Finland and Estonia" in [the note on address
formats](../notes/2026-12-11-address-formats.md).

```text
{"tags": {"addr:housenumber": "11", "addr:street": "Pengerkatu", "addr:unit": "A 2"}}
```

In Brazil and Portugal, the street is also found if the line leaves
out prepositions or titles, or has an old spelling (`R IGREJA` for `Rua
da Igreja`, `Regis Bitencourt` for `Régis Bittencourt`), and if it has
no house number; `address` then has `addr:street` alone. In Brazil, the
line may also have the street's type twice (`Rua R BELO HORIZONTE`) or
not at all (`MARIZA DE SOUZA MENDES 31`). `BLOCO B` and `Torre 2` go to
`addr:building`, and a dot for the thousands is dropped from the house
number (`3.370` is `3370`). Two house numbers give a range for `a`
(*to*) or a space (`10 a 16` is `10-16`), and both for `e` (*and*):
`828 e 840` is `828;840`, as is a list after a comma: `211, 215` is
`211;215`. Several shops give several units (`LOJA 20 21 36 E 37` is
`Loja 20;Loja 21;Loja 36;Loja 37`), and a block (*quadra*) and plot
(*lote*) go to `addr:block` and `addr:plot`, without the word: `QD 15
LT 9` gives `addr:block=15` and `addr:plot=9`. A street may also be
found with another type (`Rua Agenor Caldas` for `Avenida Agenor
Caldas`) or a shortened name (`AV ALCEBIADES SABINO` for `Avenida
Alcebíades Sabino dos Santos`), if no other street nearby fits, and
among the streets of single OSM addresses. In Brazil, `1 AND` and `2
PAV` are floors. In Portugal, a road may be named by its number as
OSM's `ref` has it in other ways (`N 249` or `E. N. 249` for `EN
249`), a shop or mall may come before the street (`Galp Av. da Índia,
12`), and a street whose name ends in a number keeps it (`Rua de
Infantaria 16, 106`). See
"Brazil and Portugal" in [the note on address
formats](../notes/2026-12-11-address-formats.md).

In Czechia and Slovakia, a house number such as `122/10` names the
building's *číslo popisné* and its *číslo orientační*, and `address`
has them as `addr:conscriptionnumber` and `addr:streetnumber` too, as
OpenStreetMap tags them there. A village without streets numbers its
houses by the first alone: if no street nearby has the name of
`Stankovany 133`, but OpenStreetMap's addresses nearby give it as
`addr:place`, `address` has `addr:place`, and the number as
`addr:conscriptionnumber` and `addr:housenumber`. A single number on a
street (`Kláštorná ulica 5`) gets the other number from OpenStreetMap's
addresses on that street nearby, if just one of them has it as one of
its two numbers (`18/5`); two numbers that they only have the other
way round are swapped. See "Czechia and Slovakia" in [the note on
address formats](../notes/2026-12-11-address-formats.md).

```text
{"tags": {"addr:conscriptionnumber": "122", "addr:housenumber": "122/10", "addr:street": "Nepomucká", "addr:streetnumber": "10"}}
{"tags": {"addr:conscriptionnumber": "133", "addr:housenumber": "133", "addr:place": "Stankovany"}}
```

For an address on a road at a kilometre, such as `SS 16 KM 309+314
SNC` or `N-630, Km 177`, `address` has `addr:street` and `addr:milestone`
instead of a house number. The road may be named by its number, as
here: `addr:street` is then the `name` of a nearby road with that
`ref`, or the `ref` itself if the road has no name. A road found by
its `ref` that also has a name gets that `ref` in `addr:street:ref`. `addr:milestone`
is the distance in kilometres, with a dot before any fraction, as the
[proposal](https://wiki.openstreetmap.org/wiki/Proposal:Addr:milestone)
for the tag describes:

```text
{"tags": {"addr:milestone": "309.314", "addr:street": "Strada Statale 16 Adriatica", "addr:street:ref": "SS16", "nohousenumber": "yes"}}
```

The `nohousenumber=yes` is there because the line says it has no
house number, with `SNC` (*senza numero civico*), `S/N` or `SN`.

For an address at a street corner, such as `Cnr Lawes & High
Streets` or `2340 TAFT AVENUE COR DAGONOY ST`, `address` has the
second street in `addr:street:corner`, if OpenStreetMap has both
streets within about 1 km, and `addr:housenumber` only if the line
has one:

```text
{"tags": {"addr:housenumber": "2340", "addr:street": "Taft Avenue", "addr:street:corner": "Dagonoy Street"}}
```

For an address that says it has no house number, such as `Calle
Mayor S/N` or `VIA PALMIRO TOGLIATTI SNC`, `address` has
`nohousenumber=yes` instead of `addr:housenumber`:

```text
{"tags": {"addr:street": "Calle Mayor", "nohousenumber": "yes"}}
```

For a one-line address that names a unit, such as `Shop 22` in `Cnr
Easton Rd & Golden Hwy, Shop 22, Evaton Mall`, `Ste 100` in `123
Main St Ste 100` or `LOJA 01`, `address` also has `addr:unit`, as
the line writes it without the word: `22`, `L48`. Several units, as
in `Shop No. 7 & 8` or `LOJA 2013 E 2014`, go in one value, separated
by `;`: `7;8`, `2013;2014`. If AllThePlaces gives
`addr:unit` itself, `address` has that one instead, also when there
is no line, and also without its word: `Suite 100` gives `100`, `#5 &
6` gives `5;6`. A value with more than units, such as `Level 2` or
`Building 2 Suite 300`, stays as AllThePlaces wrote it. The
line's unit then counts as understood only if AllThePlaces'
`addr:unit` names it too (`4` or `Shop 4` for `Shop 4`, in any letter
case), and is otherwise left in `unparsed`, to flag the mismatch:

```text
{"tags": {"addr:housenumber": "123", "addr:street": "Main Street", "addr:unit": "100"}}
```

In the US and Canada, a bare number or letter as a comma part of its
own, right after the street or before the house number, as `105` in
`1501 50 Ave, 105`, is also taken for `addr:unit` if the line names no
other unit, with the warning `unit_guessed` (see
[Warnings](#warnings)).

In Austria, a door (*Top*) in the line, such as `Top 16A` in `Wiener
Straße 3 Top 16A`, or an `addr:unit` of AllThePlaces that is nothing
but one, such as `Top 3`, goes into `addr:door` instead, with only its
number (`16A`, `3`), as OSM tags Austrian addresses. If AllThePlaces
gives `addr:door` itself, `address` has that one.

For a one-line address that names a building of a site, such as
`Bldg B`, `Building #3` or `Tower U`, `address` also has
`addr:building`, without the word: `B`, `3`, `U`. A suite in the same
line stays in `addr:unit`, so that `6702 Golden West Ave Bldg B, Unit
204` gives:

```text
{"tags": {"addr:building": "B", "addr:housenumber": "6702", "addr:street": "Golden West Avenue", "addr:unit": "204"}}
```

For a one-line address that names a floor, such as `2. OG` in
`Hauptstrasse 5, 2. OG`, `Ground Floor`, `G/F`, `1er étage` or `Kat:
2`, `address` also has `addr:floor`, as the number that the line
writes: `2` for `2. OG` and for `2nd Floor`, whichever floor the
country counts as the first. Ground floors (`Ground Floor`, `EG`,
`RDC`, `Térreo`, `Planta Baja`) are `0`, and basements (`Basement`,
`UG`, `B1F`, `Sótano`) are `-1`, or `-2` for `2. UG` and `B2F`.
Several floors, as in `Ground & 1st Floor`, are separated by `;`:
`0;1`. As with units, if AllThePlaces gives `addr:floor` itself, that
one is kept, and the line's floor counts as understood only if it
names the same numbers (`2` or `2nd Floor` for `2. OG`). A floor with
a name but no number, such as `Lower Level`, `Mezzanine Level` or
`Main Floor`, goes into `addr:floor` as written, if the line and
AllThePlaces name no other floor:

```text
{"tags": {"addr:floor": "2", "addr:housenumber": "5", "addr:street": "Hauptstrasse"}}
```

See [the note on address formats](../notes/2026-12-11-address-formats.md).

Many more countries have rules of their own for the one-line address,
each described and measured in a section of that note: Korea
(road-name addresses), mainland China, Colombia (`Calle 5 # 10-20`),
Hungary (streets, roads at a kilometre, parcel numbers), Poland,
Romania, Denmark, Sweden and Norway, Iceland (streets in the dative),
Latvia (streets, municipalities and parishes), Ireland, Israel, Iran,
Georgia (villages and microdistricts as `addr:place`), India
(streets, localities as `addr:suburb`, villages as `addr:place`),
Nigeria and Ghana, Australia, Malaysia, Singapore and Indonesia,
Greece and Cyprus, and the Netherlands, Belgium and Luxembourg. How
much of the lines each of them understands on the planet is in
"Measured on the planet (v0.10.3)" there.

If AllThePlaces gives `addr:city`, `address` also has `addr:city`,
spelled as OpenStreetMap's own addresses spell that city around the
feature ([#1188](https://github.com/brawer/osmdiffs/issues/1188)):
`ZURICH` and `Zurich` give `Zürich`, `Geneva` gives `Genève`. A
district where OpenStreetMap's addresses give the city gives the city:
`Berlin-Neukölln` and `Charlottenburg` give `Berlin`, `Ealing` gives
`London`. A city that OpenStreetMap maps only as a place node keeps
its spelling, apart from letter case and accents (`BASEL` gives
`Basel`), unless the value is another name of the node, such as its
English one (`GENEVA` outside the city of Geneva gives `Genève`). In Switzerland, the canton is left out: `Stalden VS` and
`Pfäffikon (SZ)` give `Stalden` and `Pfäffikon`, and the canton goes
to `addr:state` (`VS`) unless AllThePlaces gives `addr:state` itself;
a city without a canton gives no `addr:state`. If the city can't be
recognised, `address` has no
`addr:city`, and AllThePlaces' own value is in `atp.tags`. See
"Normalizing `addr:city`" in [the note on admin
units](../notes/2026-12-12-admin-units.md).

```text
{"tags": {"addr:city": "Berlin", "addr:housenumber": "5", "addr:street": "Karl-Marx-Straße"}}
```

If AllThePlaces gives no `addr:city`, but a one-line address with
more than a street, `address` has the city that the line names, if
it is a unit that OpenStreetMap's addresses use as their city, or
else a city or town node: `Spitalgasse 2, 8001 Zuerich, Schweiz`
gives `Zürich`, `Kaiserdamm 1, Charlottenburg` gives `Berlin`.

`address.tags` is empty when there is no address, when no street or
several different streets nearby match, when the address names a
street corner whose streets aren't both found nearby, or when no house
number could be found. So to find the rows with an address, test
`cardinality(address.tags) > 0`, not `address IS NOT NULL`: most
rows have an `address` for its `context` alone (see below). The row's `relation` doesn't matter: `address` is
also filled for `missing_in_osm` and `located_in` rows, and for
street furniture such as post boxes, whose address in AllThePlaces
is usually that of a nearby building. See
[the design note](../notes/2026-12-08-address-splitting.md).

### One-line address

`atp.address_line` is what AllThePlaces gave, and `address` what we
found. `atp.address_line.text` is the AllThePlaces tag that
`address.tags` are split from: `addr:street`, `addr:street_address`
or `addr:full`, the first of these that the feature has, trimmed.
If `addr:street` gives only the street, without its number, and
`addr:street_address` or `addr:full` holds that street with a number,
as `Rue de Lyon` and `12 Rue de Lyon, 75012 Paris` do, the longer line
is taken. A digit that is only the postcode, as in `Rue de Lyon, Paris
75012`, doesn't count. `atp.address_line` is null if AllThePlaces gave `addr:street` and
`addr:housenumber` apart, or no address at all. Before version 0.10,
the line was `address.line`, and the runs `address.unparsed`.

`unparsed` holds the parts of `text` that went into none of
`address.tags`, split at commas, semicolons and brackets. They are
given as run lengths in Unicode code points of `text`, alternating
between understood and unparsed text, starting with understood text.
The last run is left out: `[4, 2, 5]` says that code points 4 to 5
and 11 to the end are unparsed, and `[4, 2]` that only 4 to 5 are.
Where no street matched, so that `address.tags` are empty, nothing of
the line was understood, and `unparsed` is `[0]`: all of it.

```text
"atp":     {"address_line": {"text": "Cnr Easton Rd & Golden Hwy, Shop 22, Evaton Mall",
                             "unparsed": [37]}, …}
"address": {"tags": {"addr:street": "Easton Road", "addr:street:corner": "Golden Highway", "addr:unit": "22"}, …}
```

Here, `Evaton Mall` is unparsed; a web page can cut
`Array.from(text)` at these lengths to highlight it. `Shop 22` went
into `addr:unit`. Not counted as
unparsed are words that only mark the other parts, such as `No.`,
`S/N`, `Km`, `Cnr`, `&` or `Mah.`; a country name such as `South
Africa` or `Suisse`; and any value of the feature's `addr:postcode`,
`addr:city`, `addr:state` and similar tags, in any letter case. So
`Calle Mayor 5, 28013 Madrid, Spain` with `addr:postcode=28013` and
`addr:city=Madrid` has an empty `unparsed`, but without those tags,
`28013 Madrid` is unparsed. A postcode or city in the line is thus
flagged until we split those too; see "What we didn't parse" in the
note on address formats. The names of places around the feature don't
count as unparsed either. Japanese addresses write them one after the
other, as in `静岡県袋井市上山梨４丁目１番１号`, where `静岡県袋井市` is the
prefecture and the city.

### Context

`address.context` is what a formatter needs to write the address
besides its tags. It is looked up at the centroid of the OpenStreetMap
feature, or for rows without one at the centroid of the AllThePlaces
feature, which is usually less accurate. `deletion_candidate` rows,
which have no AllThePlaces feature, have none yet. It has the
country, the state, the city, where addresses name one the
neighbourhood, the postcode, and the official languages.

```text
{"country": {"code": "CH", "wikidata_id": "Q39", "near_border": false},
 "state": {"code": "CH-ZH", "wikidata_id": "Q11943", "near_border": false,
           "names": {"de": "Zürich"}},
 "official_languages": ["de-CH"]}
{"country": {"code": "JP", "wikidata_id": "Q17", "near_border": false},
 "state": {"code": "JP-22", "wikidata_id": "Q131320", "near_border": false,
           "names": {"ja": "静岡県", "ja-Hira": "しずおかけん", "ja-Latn": "Shizuoka-ken"},
           "osm_tag": {"key": "addr:province", "value": "静岡県", "expected": true}},
 "official_languages": ["ja-JP"]}
{"country": {"code": "CH", "wikidata_id": "Q39", "near_border": false},
 "state": {"code": "CH-BE", "wikidata_id": "Q11911", "near_border": false,
           "names": {"de": "Bern", "fr": "Berne"}},
 "city": {"wikidata_id": "Q1034", "names": {"de": "Biel", "fr": "Bienne"},
          "osm_tag": {"key": "addr:city", "value": "Biel/Bienne"}},
 "postcode": {"osm_tag": {"key": "addr:postcode", "value": "2502", "expected": true}},
 "official_languages": ["de-CH", "fr-CH"]}
{"country": {"code": "GB", "wikidata_id": "Q145", "near_border": false},
 "postcode": {"osm_tag": {"key": "addr:postcode", "expected": true}},
 "official_languages": ["en-GB"]}
{"official_languages": [],
 "claims": [{"country": {"code": "RU", "wikidata_id": "Q159", "near_border": false},
             "state": {"wikidata_id": "Q17436425", "near_border": false,
                       "names": {"ru": "Севастополь"}},
             "official_languages": ["ru-RU"], "boundaries": ["relation/3788485"]},
            {"country": {"code": "UA", "wikidata_id": "Q212", "near_border": false},
             "state": {"code": "UA-40", "wikidata_id": "Q2659239", "near_border": false,
                       "names": {"uk": "Севастополь"}},
             "official_languages": ["uk-UA"], "boundaries": ["relation/1574364"]}]}
```

`country.code` comes from the country borders that the pipeline has
built in. `country.wikidata_id` is the `wikidata` tag of the country's
boundary in OpenStreetMap, the `admin_level=2` unit with that
`ISO3166-1` code. `state` is the boundary around the location with an
`ISO3166-2` code of that country, at the lowest `admin_level` that has
one: the canton in Switzerland (`CH-ZH`), the state in the United
States (`US-CA`), the region in France (`FR-ARA`) rather than the
département (`FR-01`). It is null where no boundary has such a code.

`state.names` are the boundary's `name:<lang>` tags, by their language
tag, as for the [city](#context) below, but only those in the state's
official languages, from
[local-official-languages](https://github.com/brawer/local-official-languages):
`de` and `fr` for the canton of Bern, `es`, `ca` and `oc` for
Catalonia. Where the dataset doesn't know the state, those of its
country count. Tags are compared by their language, the first subtag,
so in Japan the readings `ja-Hira` (`しずおかけん`) and `ja-Latn`
(`Shizuoka-ken`) stay too. A boundary without a name in these
languages gives its `name` under `und`. Names in other languages are
in Wikidata, by `state.wikidata_id`. They
may differ from the name in addresses: the names of `東京都` in OpenStreetMap are
`東京` and `とうきょう`, without `都`. So use `osm_tag` to tag the state,
not its names.

`state.osm_tag` is the tag that names the state in OpenStreetMap's
addresses. Its key and form differ by country, and in Canada by
province: `addr:state=CA` in the United States, `addr:province=東京都`
in Japan. It comes from a table that we maintain by hand, for the
United States, Puerto Rico, Canada, Australia, India, Uruguay, Japan,
Korea, the Philippines and South Africa, and is null elsewhere.
`expected` is whether addresses in OpenStreetMap usually have the tag.
It is false in India and Uruguay, where the few that have it agree on how
to write it. Only suggest adding the tag where `expected` is true.
Unlike `address.tags`, `osm_tag` doesn't need a street that
OpenStreetMap confirmed, nor a state from AllThePlaces: it follows from
the location alone.

In the countries of that table, `state` is the unit that addresses
name: in the Philippines the province (`PH-CAV`), not the region
(`PH-40`), except where there is no province, as in Metro Manila
(`PH-00`, without `osm_tag`). Such a unit may have no `ISO3166-2` code
in OpenStreetMap, and then `state.code` is null; Puerto Rico's is
`US-PR`.

Boundaries are grown by up to 200 m, so within about 200 m of a border
two countries or states can both be found. Then the feature's own
`addr:country`, and `addr:state` or `addr:province`, pick one: the
OpenStreetMap feature's, or else the AllThePlaces feature's, as a
code (`ZH`, `CH-ZH`) or a name (`Zürich`). If they don't, `state`, or
`country.wikidata_id`, is null rather than a guess.

`near_border` is true exactly there: where another country, or
another state with an `ISO3166-2` code at the same `admin_level`, was
found too. So it means within about 200 m of the border, and false
further away. A state is also near its border where the country is,
since a country's border is a state border too. A formatter might
then prefer the feature's own `addr:*` tags over the context.

`city` is the boundary that OpenStreetMap's own addresses name in
`addr:city` around the location, which differs by country and even
within one: the municipality in Germany, but Berlin as a whole, not
its districts; the city of Zürich, not its canton. We learn it from
OpenStreetMap's features: a boundary counts if at least 10 features
with `addr:city` lie in it and at least half of them name it. Of
those around the location, `city` is the most local one, or a
`place=*` area if no boundary counts. A boundary with fewer than 10
such features, as in many villages, counts if it is of the kind that
the country's `addr:city` usually names: the kind that at least half
of OpenStreetMap's `addr:city` values there name, such as
`admin_level=8` in Switzerland. Where several
are found, as within about 200 m of the border between two cities,
the feature's own `addr:city` picks one, the OpenStreetMap feature's
or else the AllThePlaces feature's; without it, `city` is the most
local one if it is the only one at its level, and null otherwise.
Unlike the country and state, `city` has no `near_border`.

`city.names` are the boundary's `name:<lang>` tags, by their language
tag, such as `fr` for `name:fr`. A boundary that has only a `name`
gives it under `und`, the BCP 47 tag for an undetermined language.
`city.osm_tag` is how OpenStreetMap's features there spell it in
`addr:city`, the spelling that most of them use, if at least three
do, so a village may have none; it may differ from all `names`, as `Biel/Bienne` does.

`neighbourhood` is the unit below the city that addresses name: the
*mahalle* in Turkey, the *bairro* in Brazil, the *colonia* in Mexico,
the *barangay* in the Philippines. It is only there in the countries
whose address format has a line for it, both in Google's
libaddressinput and in OpenCage's address-formatting templates:
Brazil, China, Colombia, Ireland, Iran, Korea, Mexico, Malaysia, New
Zealand, the Philippines, Pakistan, Thailand and South Africa; and in
Turkey, where neither has one, but addresses name the *mahalle* before
the street. Elsewhere it is null.

OpenStreetMap tags it with different keys by country. Of
`addr:neighbourhood`, `addr:suburb`, `addr:quarter`, `addr:district`,
`addr:subdistrict` and `addr:townland`, the key of a country is the
one that most of its OpenStreetMap features have, if at least 10 do;
it is `neighbourhood.osm_tag.key`. Turkey always uses
`addr:neighbourhood` and Thailand `addr:subdistrict`, because there
`addr:district` names a larger unit, which may be tagged more often. The unit is then found as for
`city`, from the values of that key instead of `addr:city`, among the
units within the city: a boundary at a higher `admin_level` than the
city's, or a `place=*` area. Its `names` and `osm_tag.value` are as
for `city`. Neighbourhoods that OpenStreetMap maps only as place nodes,
not as areas, give none.

`postcode.osm_tag` has the same fields as `state.osm_tag`.
`expected` is whether OpenStreetMap's addresses in the country usually
have `addr:postcode`: whether at least half of its features with
`addr:housenumber` have one. It is there even where no postcode was
found, so the app can offer the tag; `postcode` is null only where the
country has fewer than 100 features with `addr:housenumber`.

`osm_tag.value` is the `addr:postcode` that OpenStreetMap's features around
the location have, in the canonical form of the country's format, as
OpenStreetMap writes it: `8001`, `1234 AB`, `20765-000`. Few countries
map postcode areas as boundaries, so we learn them from the features:
we look at the S2 cells around the location, of about 150 m, 300 m,
600 m and 1.2 km, and take the first with at least three features
that have a postcode. If at least three quarters of them have the same
one, that is `osm_tag.value`. Otherwise the feature's own `addr:postcode`,
the OpenStreetMap feature's or else the AllThePlaces feature's, picks
one of theirs; without it, `value` is null. In the United States
and Puerto Rico, a ZIP+4 code counts as its five-digit ZIP code.

In some countries a postcode is a street, a block or a building, not
an area: a British postcode has about 15 addresses, a Dutch one a side
of a street, an Irish Eircode one address. A neighbour's postcode would
then often be wrong. So a country gets a `value` only where its
neighbouring features agree: among the cells of about 600 m with at
least two features with a postcode, at least 80% of the features must
have the most common postcode of their cell, over at least 100 such
features. Elsewhere, and in countries whose postcode formats we don't
know (see `src/matchers/address/postcode.rs`), `value` is null, but
`expected` may still be true. The log line
`admin units: OSM addr:postcode in XX` shows each country's agreement.

`official_languages` are the official languages at the location, as
BCP 47 tags with the country, the most widely used first, from
[local-official-languages](https://github.com/brawer/local-official-languages):
`["de-CH", "fr-CH"]` in bilingual Biel/Bienne, but `["de-CH"]` in
Pieterlen next to it, as most of the canton of Bern uses German only.
A formatter can write the address in one of them, the one that best
matches the reader's language, and take the names of the state, city
and neighbourhood in that language. The lookup takes the boundaries
and `place=*` areas around the location, from the most local
outwards, by their `wikidata` and `ISO3166-1` and `ISO3166-2` tags,
then the country. Where the dataset lists the municipality, its own
languages count, else the default of the state or country for the
places within it. Near a border, the `city` and `state` found pick
among the units at their level, and units of other countries don't
count; if the units left at a level would still give different
languages, that level is skipped. The list is empty only where the
dataset knows nothing about the location.

**Disputed areas.** OSMDiffs takes no position on disputed borders.
It follows OpenStreetMap's tagging, which records a country's claim
with `claimed_by` on a boundary. Where the boundaries around the
location are claimed by two or more countries, as in Crimea, the
context has no single `country`, `state` or `official_languages`.
Instead, `claims` lists the context under each claim, ordered by
country code: that country, the state among the boundaries it claims
or that nobody claims, the official languages under its law, and the
boundaries it claims. Where a claim has no state with an `ISO3166-2`
code, its state is the boundary that the country claims at the lowest
`admin_level` above 2, with `code` null, such as the Republic of Crimea
(`Q15966495`) that Russia claims. The row then has the warning
`disputed_area`.
Where OpenStreetMap records one country only, `claims` is empty. How a
disputed area is tagged is decided in OpenStreetMap, not here; see
[Disputed territories](https://wiki.openstreetmap.org/wiki/Disputed_territories)
on the OpenStreetMap wiki. When the tagging changes, the next release
follows. See
[`2026-12-29-disputed-areas.md`](../notes/2026-12-29-disputed-areas.md)
for why, and for examples.

A postcode is the same in every language, so unlike `city` it has no
`names`. What differs by language and country is how an address
writes it, which is up to the formatter: before or after the city, on
which line, with a prefix such as `CH-` or `〒`, and what to call it
(postcode, ZIP code, PIN, Eircode). In China and Japan, the
local and the Latin address formats put it in different places.

## Warnings

`warnings` says what a human reviewer should check before taking a
row's data into OpenStreetMap. Most rows have none. Each warning has a
`code`, which says what to check, and `params`, plain strings whose
meaning depends on the code. A tool that shows rows to reviewers can
word each code in the reader's language, put the params into the
sentence, and link the OpenStreetMap elements among them. Tools should
ignore codes they don't know, since we will add more.

Each code's Meaning ends in an example wording, which shows what the
warning tells a mapper about the place. It is a proposal for tool
authors, not a string to copy: word it as fits the tool. Names in
braces stand for params, such as `{key}`, or for what a tool works
out from them, such as `{meters}` for a shift in degrees of
longitude at the place's latitude.

The same warnings, with the same codes and params, are in the
`warnings` of [`edits.parquet`](EDITS_PARQUET.md#warnings) and of
[`details.zip`](DETAILS.md), which add some of their own. This section
lists them all.

### In `conflated.parquet`

These are about the AllThePlaces position. The first two say how we
moved it, so `atp_geometry` is not where the spider put the feature.
Every edit of `edits.parquet` that comes from such a row carries them,
since the edit rests on our reading of where the place is.
`position_suspect` says that we did not move it, although the place is
likely elsewhere. It comes only on `missing_in_osm` rows of spiders
that never propose creates, so no edit carries it.

| `code` | Meaning | `params` | Example `params` |
| --- | --- | --- | --- |
| `position_corrected` | We moved the AllThePlaces position before matching, and `atp_geometry` is the moved one. Today only for a spider whose positions are often the camera center of a Google Maps URL, about 0.0022° of longitude west of the place ([`2026-11-16-google-camera-coords.md`](../notes/2026-11-16-google-camera-coords.md)). Example wording: *Moved {meters} east: the source likely took this position from a Google Maps link, which lies west of the place. Check that the place is where the map shows it.* | The cause, `google_camera`; and how far we moved the position east, in degrees of longitude, rounded to seven decimals (about 1 cm). Subtract it to get the position AllThePlaces gave. | `["google_camera", "0.0022116"]` |
| `datum_converted` | The spider gave positions in mainland China in a Chinese coordinate system, which is shifted by a few hundred meters, and we converted this one to WGS-84 ([`2026-11-09-china-datum.md`](../notes/2026-11-09-china-datum.md)). We found the system by comparing the spider's features with OpenStreetMap, so check the place is where the map shows it. Example wording: *Converted from a Chinese map coordinate system ({system}). Check that the place is where the map shows it.* | The system the spider used: `gcj02` or `bd09`. | `["gcj02"]`, `["bd09"]` |
| `position_suspect` | The place is likely east of `atp_geometry`, but we left it where AllThePlaces put it, since it matched nothing in OpenStreetMap at either position. Today only for a spider whose positions are often the camera center of a Google Maps URL, about 0.0022° of longitude west of the place; a part of such a spider's positions are right, and nothing tells which ([#1343](https://github.com/brawer/osmdiffs/issues/1343)). Example wording: *Position may be off. Some of this brand's other locations are listed about {meters} too far west, so this one might be too. Check before using it.* | As for `position_corrected`: the cause, `google_camera`; and by how many degrees of longitude east the place likely is, rounded to seven decimals. Add it to get the likely position. | `["google_camera", "0.0022116"]` |

These come with the row's `address`. An edit of `edits.parquet` that
changes `addr:street` or `addr:housenumber` carries those of
`direction_differs`, `side_conflict` and `side_nearby`.

| `code` | Meaning | `params` | Example `params` |
| --- | --- | --- | --- |
| `side_conflict` | The street in `address` ends in a side of town, such as `Memorial Drive NE`, that the AllThePlaces address doesn't give, and the address names another direction that went into no tag, as `2836 Memorial Drive, SE`. The street is probably on the wrong side. Example wording: *The address says {directions}, but the street we found is on another side of town. Check which street the place is on.* | The directions that the address names. | `["SE"]` |
| `unit_guessed` | `addr:unit` in `address` was a comma part of nothing but a number or letter, as `105` in `1501 50 Ave, 105`. That is most likely a unit, but nothing in the address says so; it might also be a store number. Example wording: *We read “{part}” as the unit, but it might be a store number.* | The part as written. | `["105"]` |
| `direction_differs` | The street in `address` was found by its name alone, since no street nearby has the name as the address writes it, and its directions differ from the address's: `Troy Road` for `594 N. Troy Road`, or `North Franklin Street` for `600 Franklin St.`. The place may be on another street of that name that OpenStreetMap doesn't have, or that is farther away. Example wording: *The address says {directions} (or gives no direction), but the street we found by its name doesn't. The place may be on another street of that name.* | The directions that the address gives; none if it gives none. | `["N"]`, `[]` |
| `side_nearby` | The street in `address` ends in a side of town that the AllThePlaces address doesn't give, and a street of the same name with another side, or with none, is within about 2 km, as `Main Street SE` near the `Main Street S` that we found for `2700 Main Street`. Check which one the place is on. Example wording: *Another street of this name is nearby: {streets}. Check which one the place is on.* | The OpenStreetMap elements of those other streets, one for each name, nearest first; none if OpenStreetMap knows a street only from the `addr:street` of its addresses. | `["way/82546462", "relation/456"]`, `[]` |

All of these are only checked in the United States and Canada, where streets
of the same name on several sides of town are common, as in Tulsa,
Calgary and Edmonton
([#1271](https://github.com/brawer/osmdiffs/issues/1271)).

This one comes with the row's `address.context`. No edit carries it.

| `code` | Meaning | `params` | Example `params` |
| --- | --- | --- | --- |
| `disputed_area` | OpenStreetMap records claims by several countries on the boundaries around the place, so `address.context` has them side by side in `claims`, rather than one country and state; see [Context](#context). Example wording: *Disputed area. OpenStreetMap records claims by {countries}.* Link the OpenStreetMap wiki's [Disputed territories](https://wiki.openstreetmap.org/wiki/Disputed_territories) page. | The ISO 3166-1 codes of the claiming countries, ordered by code. | `["RU", "UA"]` |

### In the edits

These come from the edits step, on an edit whose other changes still
go out.

| `code` | Meaning | `params` | Example `params` |
| --- | --- | --- | --- |
| `sources_disagree` | Sources gave different values for a key, so that key isn't edited. Example wording: *Sources disagree on {key}, so it isn't changed.* | The key: `phone`, `fax`, `email`, `website`, `heritage:website`, `opening_hours` or `collection_times`. | `["email"]` |
| `replaces_email` | The edit replaces an email address that isn't generic. Both may be right, such as a hotel's own address and its chain's; look before applying. Example wording: *This replaces an existing email address. Both may be right, such as a hotel's own address and its chain's.* | None. | `[]` |
| `personal_email` | A new email address looks like a person's, such as `first.last@example.com`. The store published it, but look before it goes into OSM. Some store addresses get this warning too. Example wording: *The new email address may belong to a person. Check before adding it.* | None. | `[]` |
| `invalid_phone` | A phone or fax number from AllThePlaces isn't a valid number, such as `0800 FLOWERS`, so it isn't edited ([#1177](https://github.com/brawer/osmdiffs/issues/1177)). Example wording: *“{number}” is not a valid phone number, so {key} isn't changed.* | The key, and the number as AllThePlaces gives it; for a value of several numbers, one warning for each bad one. | `["phone", "0800 FLOWERS"]` |
| `phone_without_country` | Like `invalid_phone`, but the number would be valid in the feature's `addr:country`: it lacks its country code, which most likely needs a fix in the spider. Example wording: *“{number}” lacks the country code for {country}, so {key} isn't changed.* | The key, the number, and the country. | `["phone", "030 4508 1234", "DE"]` |
| `wikidata_unmatched` | Lining up the Wikidata IDs would drop one of OSM's IDs, so they aren't edited. Example wording: *The Wikidata IDs aren't changed, since that would drop one of OpenStreetMap's.* | None. | `[]` |
| `cash_differs` | The edit changes a bitcoin ATM's `cash_in` or `cash_out`. Most spiders give one value for all ATMs of the brand, such as `cash_out=no`, while a mapper who was there may know that this one pays out cash. Example wording: *This changes whether the ATM takes or pays out cash. The brand gives one value for all its ATMs, and someone who was there may know better.* | None. | `[]` |
| `former_brand` | The edit replaces a brand that AllThePlaces' brand replaced. The place may still carry the old brand's signs for a while. Before applying, check recent street-level imagery, or the place itself, for the brand on the sign; older imagery may predate the rebranding. Example wording: *The place was rebranded, so it may still carry the old brand's signs. Check recent street-level imagery.* | None. | `[]` |
| `needs_street_level_verification` | The edit adds details that aerial imagery doesn't show and that few mappers have mapped, such as what a fountain's trough is made of. Check them on the ground or on street-level photos, such as Mapillary or Panoramax, before applying. Example wording: *Aerial imagery doesn't show these details. Check them on the ground or on street-level photos.* | None. | `[]` |
| `shared_po_box` | The new `contact:pobox` is one that the spider gives to more than two of its places, most likely the head office's box. That is fine if the branch gets its mail there, but check that the branch has no box or other contact of its own ([#1365](https://github.com/brawer/osmdiffs/issues/1365)). Example wording: *Many branches share this post office box. Check that this one has no box of its own.* | The box number. | `["26"]` |
| `shared_contact` | The new phone number, fax number or website is one that AllThePlaces gives for many places far apart, such as a brand hotline or the brand's home page. OpenStreetMap had none, and no source gave one of this place's own, so it is still how one reaches the place; but check that the place has no number or page of its own ([#1411](https://github.com/brawer/osmdiffs/issues/1411)). Example wording: *Many branches share this phone number. Check that this one has no number of its own.* | The key family: `phone`, `fax` or `website`. | `["phone"]` |
| `hours_outside_host` | A new place inside another is open at times when its host, per OSM's `opening_hours`, is closed. One of them may be wrong. Example wording: *Open at times when the place it is in is closed. One of the two opening hours may be wrong.* | None. | `[]` |

## Geometry

`atp_geometry`/`osm_geometry` are standard [OGC Simple
Features](https://postgis.net/workshops/postgis-intro/geometries.html)
geometries — the same model QGIS and PostGIS use, and that formats
like GeoJSON and GeoPackage are built on too. `atp_geometry` is
whatever AllThePlaces’ upstream source provides for that feature —
nearly always a point, though a handful of sources provide lines or
polygons instead. `osm_geometry` is the
matched OpenStreetMap feature’s shape: a polygon for an area, a line
for a way that isn’t an area, a point for a node. Both columns use
[OGC:CRS84](https://en.wikipedia.org/wiki/World_Geodetic_System)
(WGS84 longitude/latitude, the same coordinates GPS uses) — GeoParquet’s
default CRS, so it isn’t spelled out explicitly in the file.

`osm_geometry` isn’t always point-for-point what’s in OpenStreetMap,
though: we automatically repair certain geometry errors (like
self-intersecting lines), and if a shape would otherwise end up with a
very large number of coordinates, we simplify it — trading a small
amount of positional accuracy so that you, the downstream client, get
a geometry that’s directly usable for display without having to
simplify it yourself first (say, before sending it to a mobile phone
over a cellular connection). We currently do this using the
[Douglas–Peucker algorithm](https://en.wikipedia.org/wiki/Ramer%E2%80%93Douglas%E2%80%93Peucker_algorithm),
which keeps every point of the original shape close to the simplified
one, and only for shapes with more than 2,000 coordinates (this may
change in the future). Treat `osm_geometry` as good enough
to display — e.g. to mark the affected OSM feature on a map — but not
as a guaranteed-exact copy of OpenStreetMap’s own data. If you need to
generate an actual edit against OpenStreetMap, use `way_members`/
`relation_members` instead, which always refer to OpenStreetMap’s real
nodes.

Rows are sorted along a
[Hilbert curve](https://towardsdatascience.com/spatial-index-space-filling-curves-e67baec2186a/),
for better compression and faster spatial queries. At the moment, we
compute this from the S2 cell ID of the OpenStreetMap geometry’s
centroid, or of the AllThePlaces position for rows without an
OpenStreetMap side, so that all rows about the same OpenStreetMap
element are next to each other. We don’t want to commit to that
particular way of doing the sort, so the sort key itself isn’t
exposed as a column.

## A quick look

```sh
duckdb -c "
INSTALL spatial; LOAD spatial;
SELECT osm.type, osm.id, atp.fetched.spider, ST_GeometryType(osm_geometry) AS osm_shape
FROM read_parquet('conflated.parquet')
WHERE osm.id IS NOT NULL
LIMIT 3;
"
```

```text
┌─────────┬───────────┬────────────┬───────────────┐
│  type   │    id     │   spider   │   osm_shape   │
│ varchar │  uint64   │  varchar   │ geometry_type │
├─────────┼───────────┼────────────┼───────────────┤
│ way     │ 608979139 │ tchibo     │ POLYGON       │
│ way     │ 737021556 │ mediamarkt │ POLYGON       │
│ way     │ 737021557 │ denner_ch  │ POLYGON       │
└─────────┴───────────┴────────────┴───────────────┘
```

## Data provenance

Every file carries a [CycloneDX](https://cyclonedx.org/) document
embedded in its own metadata — CycloneDX being an established,
[standardized](https://ecma-international.org/wp-content/uploads/ECMA-424_2nd_edition_december_2025.pdf)
format for exactly this kind of “where did this data come from”
record. It answers questions like which AllThePlaces run and which
OpenStreetMap snapshot went into this file, which QRank and OSMViews
builds the `importance` column was computed from, and which version of
our pipeline produced it. It also records licensing information for
every input and the output.

The same document is also published as a **standalone file** next to the
Parquet — the `bom` resource in
[`datapackage.json`](README.md#downloading-the-current-output),
`conflated-<date>-<hash8>.cdx.json` — so you can read the provenance, and
verify the Parquet’s SHA-256/512, without downloading the ~750 MB file
first. It is byte-for-byte reproducible from the same inputs (timestamps
are anchored to the inputs, not the wall clock; the `serialNumber` is
derived from the inputs’ hashes). That anchor is the later of when the
AllThePlaces run finished and the OpenStreetMap planet’s replication
time; it is also the date in the file names and in `datapackage.json`’s
`version`. The `alltheplaces.zip` component’s `version` stays the run’s
*start* time, because AllThePlaces names its runs after it. Its
`properties` spell out both ends of the run, as RFC 3339 timestamps:
`osmdiffs:alltheplaces:run_started` and
`osmdiffs:alltheplaces:run_finished`.

```sh
duckdb -c "
SELECT
    json_extract_string(decode(value), '\$.metadata.tools.components[0].version') AS pipeline_version,
    json_extract_string(decode(value), '\$.components[0].version') AS alltheplaces_run,
    json_extract_string(decode(value), '\$.components[1].version') AS openstreetmap_snapshot
FROM parquet_kv_metadata('conflated.parquet')
WHERE key::VARCHAR = 'org.cyclonedx.bom';
"
```

```text
┌──────────────────┬──────────────────────┬────────────────────────┐
│ pipeline_version │   alltheplaces_run   │ openstreetmap_snapshot │
│     varchar      │       varchar        │         varchar        │
├──────────────────┼──────────────────────┼────────────────────────┤
│ 0.6.10           │ 2026-01-01T00:00:00Z │ 2026-01-27T08:11:02Z   │
└──────────────────┴──────────────────────┴────────────────────────┘
```
