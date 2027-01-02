# `edits.parquet`

> **Experimental.** The format isn't settled and may change at any
> time, without notice. Don't build anything you can't easily rewrite.

*Looking to download this file rather than read about its format? See
[downloading the current output](README.md#downloading-the-current-output).
The resource is called `edits`.*

`edits.parquet` lists edits to [OpenStreetMap](https://www.openstreetmap.org/)
that [AllThePlaces](https://alltheplaces.xyz/) suggests, one row per
OpenStreetMap element. Each row carries everything needed to turn it
into an [OSMChange](https://wiki.openstreetmap.org/wiki/OsmChange)
element or a [MapRoulette](https://maproulette.org/) task, without
going back to the OpenStreetMap planet.

The edits are suggestions for people to review. They are meant for
human review, or for imports that follow the
[OSM Import Guidelines](https://wiki.openstreetmap.org/wiki/Import/Guidelines),
never for unreviewed bulk uploads.

Today the file holds tag changes on existing elements, and new
elements for places that OpenStreetMap lacks. The tag changes are of
these topics:

- `contact`: `phone`, `fax`, `email` and `website`, and
  `heritage:website` for the page of an official register, such as
  the US National Register of Historic Places, which is a record about
  the place rather than its own website. Also `contact:pobox`, the
  bare number of the post office box in AllThePlaces' one-line
  address (`26` for `P.O. Box 26`), but with its prefix for a French
  *course spéciale* (`CS 60169`) and with its zone in Côte d'Ivoire,
  Benin, Burkina Faso and Togo (`01 BP 232`), and never for a private
  mailbox (`PMB`) in the US or Canada; only where OpenStreetMap has no
  box in `contact:pobox`, `addr:postbox` or `addr:pobox`. With the
  box, the box's own `contact:postcode` where it differs from the
  place's, such as a French CEDEX postcode, and for CEDEX the
  `contact:city`, as `Aurillac Cedex`
  ([#1414](https://github.com/brawer/osmdiffs/issues/1414)). A box that
  the spider gives to more than two of its places, such as the head
  office's, comes with the warning `shared_po_box`
  ([#1365](https://github.com/brawer/osmdiffs/issues/1365)).
  Likewise, a phone number, fax number or website that AllThePlaces
  gives for many places far apart, such as a brand hotline or home
  page, is suggested only where OpenStreetMap has none of that kind
  and no source gives one of the place's own. It comes with the
  warning `shared_contact`, on modifies and on new places alike, and
  never replaces a value. On a modify it is unapproved; on a new
  place, like every tag of a create, it is approved
  ([#1411](https://github.com/brawer/osmdiffs/issues/1411)).
- `wikidata`: the Wikidata IDs of `brand`, `operator` and `network`.
  An ID that the name-suggestion-index no longer has becomes
  AllThePlaces' ID for the same name, if the name-suggestion-index
  has that one, such as `Q1191685` (FamilyMart Co., Ltd., the
  company) to `Q11247682` (FamilyMart, the brand) in Japan
  ([#1391](https://github.com/brawer/osmdiffs/issues/1391)).
- `opening_hours`: the weekly schedule, keeping OpenStreetMap's rules
  for public and school holidays and fixed dates; see
  [Opening hours](#opening-hours).
- `fuel`: on an OpenStreetMap fuel station (`amenity=fuel`) that an
  AllThePlaces fuel station matched, the fuels it sells, such as
  `fuel:diesel` or `fuel:lpg`, and `car_wash`, `compressed_air` and
  `toilets`, as `yes` or `no`, each only if OpenStreetMap has no value.
  Only from a spider whose values for that key agree with
  OpenStreetMap's on at least 90% of at least 20 matched stations in
  the same country, where an OpenStreetMap station that lists three
  or more fuels counts as `no` for a fuel it doesn't list, and that
  doesn't give one value to 98% of its matched stations there. See
  [the evaluation](../notes/2026-12-01-fuel-stations.md).
- `fountain`: on an OpenStreetMap fountain or drinking water point
  (`amenity=fountain`, `amenity=drinking_water` or
  `man_made=drinking_fountain`) that an AllThePlaces fountain matched,
  what its parts are made of, `trough:material`, `column:material` and
  `sculpture:material`, with their `:wikidata` IDs, and for spiders
  whose numbers OpenStreetMap carries, the fountain's `ref`, such as
  `ref=322` for Zürich's fountain `wvz-322`. Each only if
  OpenStreetMap has no value; a material's Wikidata ID only if
  OpenStreetMap has no material for that part, or the same one.
  Nothing for a fountain whose `ref` in OpenStreetMap is another
  number. Always with the warning `needs_street_level_verification`.
  See [the evaluation](../notes/2026-12-06-fountains.md).
- `collection_times`: on an OpenStreetMap post box or parcel locker
  (`amenity=post_box` or `amenity=parcel_locker`) that an AllThePlaces
  feature of the same kind matched, when post is collected, compared
  as a weekly schedule and keeping OpenStreetMap's rule for public
  holidays, as for opening hours. Only from a spider whose values
  agree with OpenStreetMap's, or differ by an hour a day at most, on
  at least half of at least 10 matched features: postal services move
  their collection times, and OpenStreetMap lags behind. Not on post
  offices. See [the evaluation](../notes/2026-12-07-collection-times.md).
- `recycling`: on an OpenStreetMap recycling container
  (`amenity=recycling` with `recycling_type=container`, or none) that
  an AllThePlaces container matched, the materials it takes, as
  `recycling:<material>=yes`, where OpenStreetMap has no value for
  that material. Also its `operator` and `operator:wikidata`, where
  OpenStreetMap names no operator and lists a material of the same
  kind, so that a bare container next to a clothes bank doesn't get
  the clothes bank's operator. Only from a spider whose materials
  have no `no` in OpenStreetMap on at least 90% of at least 10
  matched containers. See
  [the evaluation](../notes/2026-12-07-recycling-containers.md).
- `address`: on an OpenStreetMap feature that an AllThePlaces
  feature matched as `same`, `addr:street` and `addr:housenumber`
  from the `address` column of `conflated.parquet`, which spells the
  street as OpenStreetMap does, and only if every AllThePlaces
  feature with an address gives the same one. Turned on country by
  country, once a labelled sample shows that the suggestions are
  right often enough: so far in Switzerland, Germany, France and the
  United Kingdom (see
  [the evaluation](../notes/2026-12-31-address-suggestion-precision.md)).
  An address with only a street, or with a placeholder house number
  such as `0` or `99999`, is never pre-approved. Street furniture, such as
  post boxes, vending machines, benches or bus stops, gets
  `object:street` and `object:housenumber` instead, since
  AllThePlaces gives it the address of a nearby building. These are
  suggested in every country, but pre-approved only in Germany, where
  mappers use `object:*`. A tag that OpenStreetMap already has with
  the same value is left out; a house number matches without case,
  and any one of several (`28;30`). A tag whose value differs
  (`differs`), and any tag on a feature that already has some
  `addr:*` or `object:*` tag, is never pre-approved. See
  [the design note](../notes/2026-12-08-address-splitting.md).
- `brand`: on an OpenStreetMap feature whose brand AllThePlaces'
  brand replaced, such as a 出光 (Idemitsu) or Shell fuel station in
  Japan that is now apollostation, AllThePlaces' `brand`,
  `brand:wikidata` and `brand:<language>`, removing the other
  `brand:<language>`. `name`, `name:<language>`, `short_name` and
  `short_name:<language>` change only where they are just a name of
  the old brand; a name such as `出光 湯田SS` stays. Always with the
  warning `former_brand`. See
  [the evaluation](../notes/2026-12-01-rebranded-fuel-stations.md).
- `post_partner`: the service tags of a shop that has a postal
  counter, such as `post_office=post_partner` and `post_office:brand`.
- `atm`: `atm=yes` on a bank or shop that has an ATM, and on a shop
  or other host that has another bank's ATM, whose it is:
  `atm:operator` (ATP's `brand`, else its `operator`) and
  `atm:network` (ATP's `network`, such as `Allpoint`), each only if
  OpenStreetMap has none, and only if all ATMs that AllThePlaces
  puts in the host agree. Not from `citi` and `bmo_us`, whose ATMs in
  stores are mostly partner ATMs that they don't operate.
  Also `atm=yes` from a shop, fuel station or bank's own `atm=yes` in
  AllThePlaces, if OpenStreetMap has no `atm` tag; never `atm=no`.
  On an OpenStreetMap ATM that an AllThePlaces bitcoin ATM matched,
  `currency:XBT=yes` if OpenStreetMap has none, and `cash_in` and
  `cash_out`, with the warning `cash_differs` where OpenStreetMap says
  otherwise. A bitcoin ATM never puts `atm=yes` on the store it is in.
- `money_transfer`: `money_transfer=*` on a shop that has a money
  transfer agent, such as `western_union` or `moneygram`, added with
  `;` to the networks OpenStreetMap already has.

A new element has the topic `new_poi`; see
[New places](#new-places). It covers places that people visit, such
as shops, restaurants, banks, fuel stations or hotels. Infrastructure
such as post boxes, charging stations or transit stops gets no creates
today; once it does, it will have a topic of its own, since mappers
check it differently and its imports follow other rules. Deletes of
closed places may follow.

Like [`conflated.parquet`](CONFLATED_PARQUET.md), this is a
[GeoParquet 2.0-rc.1](https://github.com/opengeospatial/geoparquet/blob/v2.0.0-rc.1/format-specs/geoparquet.md)
file, so GeoParquet-aware tools such as QGIS or GeoPandas can open it
directly. Rows are sorted along a Hilbert curve, so nearby edits are
in the same row group. The key-value metadata says
`format_status: experimental`, and `format_notice` repeats the notice
above, for tools that never read this page.

## Schema

```text
id            UTF8                 non-null, stable across weeks (see below)
action        UTF8                 non-null: "modify" | "create"
topics        LIST<UTF8>           non-null: "contact", "wikidata", "opening_hours", "fuel", "fountain", "collection_times", "recycling", "address", "brand", "post_partner", "atm", "money_transfer", "new_poi"

osm           STRUCT               nullable; null only for creates, which don't exist yet
  type        UTF8                 non-null: "node" | "way" | "relation"
  id          UINT64               non-null
  tags        MAP<UTF8, UTF8>      non-null, the element's tags today
  modified    STRUCT               non-null
    timestamp TIMESTAMP(ms, UTC)   non-null
    version   UINT32               non-null
  way_members LIST<UINT64>         nullable, node IDs in order, for ways
  relation_members LIST<STRUCT>    nullable, for relations
    type      UTF8                 non-null
    id        UINT64               non-null
    role      UTF8                 nullable

changes       LIST<STRUCT>         non-null, sorted by key
  key         UTF8                 non-null
  old         UTF8                 nullable: null means OSM has no such tag
  new         UTF8                 nullable: null means remove the tag
  reason      UTF8                 non-null, see below
  atp         UTF8                 nullable: AllThePlaces' value, set only for "needs_review"
  approved    BOOLEAN              non-null, see below

sources       LIST<STRUCT>         non-null, at least one
  spider      UTF8                 non-null, the AllThePlaces spider
  fetched     TIMESTAMP(ms, UTC)   non-null, when the spider fetched the feature
  atp_ref     UTF8                 nullable, the spider's ref for the feature
  source_url  UTF8                 nullable, a page a person can check
  relation    UTF8                 non-null, match.relation in conflated.parquet
  rule        UTF8                 nullable, match.evidence.rule in conflated.parquet
  score       FLOAT                nullable
  distance_m  FLOAT                nullable
  position    UTF8                 nullable, match.evidence.position in conflated.parquet
  position_shift_deg FLOAT         nullable, match.evidence.position_shift_deg in conflated.parquet
  fid         UINT64               non-null, the source's row in conflated.parquet, counted from 0

geometry      BINARY (WKB)         non-null, the OSM shape; for a create, the new node's point
atp_geometry  BINARY (WKB)         nullable, the AllThePlaces point(s), for display
host          STRUCT               nullable, only for creates of a place inside another
  type        UTF8                 non-null: "node" | "way" | "relation"
  id          UINT64               non-null
  name        UTF8                 nullable, the host's name in OSM
warnings      LIST<STRUCT>         non-null, may be empty, see below
  code        UTF8                 non-null, such as "sources_disagree"
  params      LIST<UTF8>           non-null, may be empty, such as "email"
importance    FLOAT                non-null, 0.0 to 1.0, the highest of the sources
```

The tags after the edit are `osm.tags` with `changes` applied. The
`osm` struct reads exactly like the one in `conflated.parquet`. A
node's `geometry` is a float64 point taken straight from the planet
file, so printed with 7 decimals it gives back OSM's coordinates.

`source_url` is the feature's `website` or `contact:website` in
AllThePlaces, or null if it has neither. It is never the page the
spider read (ATP's `@source_uri`, which `conflated.parquet` keeps as
`atp.fetched.source_uri`), because that is almost always an API
endpoint or a list of all stores rather than a page for people.

A source's `position` is `google_camera_coords` where the
AllThePlaces position was corrected before matching, as
`match.evidence.position` in
[`conflated.parquet`](CONFLATED_PARQUET.md) explains; then
`atp_geometry` and `distance_m` are of the corrected position, and
`position_shift_deg` says how many degrees of longitude it was moved
east. Both are null otherwise, which is nearly always. Such an edit
also has the warning `position_corrected`, which tools should read
instead: `edits.pmtiles` no longer has the sources at all
([#1323](https://github.com/brawer/osmdiffs/issues/1323)), and these two
fields may go here too.

A source's `fid` is the ordinal of its row in
[`conflated.parquet`](CONFLATED_PARQUET.md), counted from 0. It is
the same `fid` as in [`details.zip`](DETAILS.md), so a viewer can look up
all of the place's AllThePlaces tags, not only the ones the edit
reads
([#1138](https://github.com/brawer/osmdiffs/issues/1138)). As a
row ordinal, it changes from one release to the next.

### Stable IDs

`id` stays the same from week to week as long as the edit touches the
same keys of the same element, so a MapRoulette challenge rebuilt every
week keeps the status of its tasks. For a modify, it is made from the
element's type and ID and the sorted keys in `changes`. For a create,
it is made from the sorted spiders and refs of its `sources` (or the
spider and position, rounded to five decimals, for a feature without
a ref), so it stays the same while the place stays missing. A ref that
the spider gives to more than one of its features, such as the URL of
its store list, counts as no ref here; `atp_ref` in `sources` still
shows it. No two edits of one file share an `id`.

## Reasons

| `reason` | Meaning |
| --- | --- |
| `missing_in_osm` | OSM has no value; AllThePlaces has one. |
| `differs` | OSM's value differs from AllThePlaces', even after normalizing notation. |
| `generic_value` | OSM's value says nothing about this one place, such as a brand's home page or a hotline shared by many branches; AllThePlaces has a value for this place. |
| `added_value` | OSM lists several values; we add AllThePlaces' value to the list rather than replacing it. |
| `misaligned` | OSM's `brand:wikidata` (or `operator:`, `network:`) doesn't line up value by value with `brand`; we rebuild the list in the order of the names, never dropping one of OSM's IDs. |
| `wikidata_only` | Every change of the edit is a `:wikidata` key. A reviewer may want to handle these separately, since they don't change what a map shows. |
| `small` | `opening_hours`: open on the same days, and on each day the times differ by an hour or less in all. `collection_times`: collected on the same days, as often, and each collection moves by an hour or less. |
| `over_60_min` | `opening_hours`: open on the same days, but on some day the times differ by more than an hour. `collection_times`: collected on the same days, but on some day a collection moves by more than an hour, or there is one more or fewer. |
| `other_days` | `opening_hours`: open on some day in one value and closed in the other. `collection_times`: collected on some day in one value and not in the other. |
| `public_holidays` | `opening_hours` and `collection_times`: the same week, but AllThePlaces has other times on public holidays. |
| `needs_review` | `opening_hours` and `collection_times`: OSM's value has rules that we don't rewrite by machine, such as seasons (`Apr-Oct`), comments, `sunrise` or syntax we can't parse. `new` is the same as `old`, so applying the change does nothing; `atp` holds AllThePlaces' value, for a person to decide. Never apply these automatically. |

A challenge can start with the large `opening_hours` differences,
`other_days` and `over_60_min`, and leave `small` ones for later.

### Approved

`approved` says whether the change is pre-approved: `true` if an
editor should start the line as *edited*, with `new` filled in, and
`false` if it should show the line as *different*, with the change's
`reason`, for a mapper to decide
([#1175](https://github.com/brawer/osmdiffs/issues/1175)). For now,
every change is approved except `needs_review`, `contact:pobox` with the box's `contact:postcode` and `contact:city`, a shared phone, fax or website on a modify (`shared_contact`), and
some changes of the `address` topic: `object:*` tags outside Germany,
and any tag on a feature that already has an address:

```json
[{"key": "phone", "old": null, "new": "+49 30 45081234", "reason": "missing_in_osm", "approved": true},
 {"key": "opening_hours", "old": "Mo-Fr 08:00-18:00; Apr-Oct Sa 09:00-12:00", "new": "Mo-Fr 08:00-18:00; Apr-Oct Sa 09:00-12:00",
  "reason": "needs_review", "atp": "Mo-Fr 08:00-18:30", "approved": false}]
```

The pipeline may approve fewer changes later, without a change to
the editor. It is a field of each change, rather than a list of keys
next to them, so that the two can't disagree. Files from before the
field have no `approved`; read a missing one as `true`.

## When we suggest nothing

- The values mean the same: `044 123 45 67` against `+41 44 123 45 67`,
  `http://www.example.ch/` against `https://example.ch/?utm_source=x`,
  or `Info@Example.ch` against `info@example.ch`.
- The AllThePlaces value is one that the spider lists for places far
  apart, such as a central hotline, or looks like a placeholder, such
  as a phone number ending in six equal digits.
- The AllThePlaces value is a brand's home page, and OSM has a
  website already; or OSM's website is the home page of another site
  than AllThePlaces' page, most likely the place's own.
- OSM's website is another page of the same site, or its email
  another address at the same domain, such as an English page where
  AllThePlaces has the Arabic one. OSM's value is most likely just as
  good. But when OSM's value says nothing about the one place (the
  site's home page, or a value that several OSM features carry), we
  replace it.
- The AllThePlaces phone or fax number isn't a valid number. A number
  with a trunk prefix after the country code, such as OSM's
  `+971 02 6120860`, is the same as `+971 2 612 0860`.
- The spider's run looks broken this week: it lost most of its
  features, or its match rate fell sharply, against last week.
- The AllThePlaces feature is a postal counter, ATM or similar service
  in a shop. It only ever edits its service tags, never the shop's
  phone or website, which may be the counter's.
- We can't tell every Wikidata ID of a list, for example
  `brand=Audi;Volkswagen` where only Audi's ID is known.
- Charging stations, for now.
- The opening hours mean the same; see [Opening hours](#opening-hours).
- The spider's opening hours often disagree with OpenStreetMap's on
  the places both have: less than 70% of its matched pairs agree, in
  schedule or within an hour a day, or there are fewer than 10 such
  pairs to judge from. This screens out spiders that give a
  drive-through's hours for the restaurant, or lose days to holidays.
- The spider gives the same opening hours for more than 98% of its
  places, such as `24/7` for every fuel station of a fuel-card
  network. Such a value says nothing about the one place, even where
  it agrees with OpenStreetMap.

  On the planet file of 2026-11-02, these two rules would have let
  through 1,249 of 2,580 spiders, with 68% of the matched pairs.

New phone and fax numbers are written in international format, grouped
as is usual in the country, such as `+41 44 123 45 67`. Where OSM keeps
contacts as `contact:phone` and so on, new values go there too.

## Opening hours

We compare weekly schedules, not text, and an edit never removes
detail that OpenStreetMap has and AllThePlaces lacks. Rules for public
holidays (`PH`), school holidays (`SH`) and fixed dates (`Dec 24
08:00-12:00`, `Dec 25,26 off`, `easter off`) are exceptions on top of
the week: we keep them verbatim, after AllThePlaces' week. Many
sources summarize public holidays as Sundays, so an AllThePlaces `PH`
rule only counts when its times differ from its Sunday's. The other
way round, a rule where OSM names holidays together with weekdays, as
in `Su,PH 10:00-16:00`, says "as on those days": when AllThePlaces has
other times for those days, the holidays follow them if the days all
have the same times, or else Sunday's if the rule names Sunday.

| Case | OSM | AllThePlaces | Result |
| --- | --- | --- | --- |
| Notation only | `Mo-Fr 08:00-18:00; Sa 08:00-18:00` | `Mo-Sa 08:00-18:00` | no edit |
| Always open | `24/7` | `Mo-Su 00:00-24:00` | no edit |
| OSM has PH, ATP doesn't | `Mo-Sa 08:00-20:00; Su,PH 10:00-16:00` | `Mo-Sa 08:00-20:00; Su 10:00-16:00` | no edit |
| ATP folds PH into Sunday | `Mo-Sa 08:00-20:00; Su 10:00-16:00; PH off` | `Mo-Sa 08:00-20:00; Su,PH 10:00-16:00` | no edit: ATP's PH equals its Sunday, so we read it as a summary and keep OSM's |
| Week differs, OSM has PH | `Mo-Fr 08:00-18:00; PH off` | `Mo-Fr 07:30-18:30` | `Mo-Fr 07:30-18:30; PH off` |
| PH as on Sunday, Sunday differs | `Mo-Sa 08:00-20:00; Su,PH 10:00-16:00` | `Mo-Sa 08:00-20:00; Su 10:00-18:00` | `Mo-Sa 08:00-20:00; Su,PH 10:00-18:00` |
| PH shares a rule with a day ATP has closed | `Mo-Fr 08:00-18:00; Tu,PH 09:00-11:00` | `Mo,We-Fr 08:00-18:00` | `Mo,We-Fr 08:00-18:00; PH 09:00-11:00` |
| ATP has its own PH rule | `Mo-Fr 08:00-18:00` | `Mo-Fr 08:00-18:00; PH 10:00-14:00` | add the PH rule |
| Fixed dates, same week | `Mo-Fr 08:00-18:00; Dec 24 off` | `Mo-Fr 08:00-18:00` | no edit |
| Fixed dates, week differs | `Mo-Fr 08:00-18:00; Dec 25,26 off` | `Mo-Fr 08:00-19:00` | `Mo-Fr 08:00-19:00; Dec 25,26 off` |
| School holidays | `Mo-Fr 08:00-18:00; SH Mo-Fr 09:00-12:00` | `Mo-Fr 07:00-18:00` | `Mo-Fr 07:00-18:00; SH Mo-Fr 09:00-12:00` |
| Rules that change the week | `Apr-Oct Mo-Su 10:00-18:00; Nov-Mar Mo-Fr 10:00-16:00` | anything else | `needs_review` |

Additional rules after a comma, as in `Mo-Fr 09:00-20:00, Sa
09:00-18:00`, are read as OSM's specification says: they add to the
times of their days. New values are written in the usual notation,
`24/7` or one rule per set of days with the same times, so
AllThePlaces' `Mo 08:00-18:00; Tu 08:00-18:00; ...` becomes
`Mo-Fr 08:00-18:00`, and a holiday rule with the times of the week's
last rule joins it, as in `Su,PH 10:00-16:00`. Where OSM has no
`opening_hours`, the new value
is AllThePlaces' week, plus its own `PH` rule if it has one. We don't
touch `check_date:opening_hours`; whoever applies an edit after
checking it may set it.

## Sources

When several AllThePlaces features match one OSM element, they make
one edit together, listed in `sources` in a fixed order (spider, then
ref, then fetch time). A key whose sources disagree is left out, with
a warning. Postal partners add up: a kiosk that is a counter of two
networks gets `post_office:brand=DHL;DPD`.

## Warnings

`warnings` says what a reviewer should check before applying the
edit. Each has a `code` and `params`, plain strings whose meaning
depends on the code, as in `conflated.parquet`: `sources_disagree`
with the params `["email"]`, or `side_nearby` with
`["way/82546462"]`. The codes, their params and examples are listed in
[`conflated.parquet`'s Warnings](CONFLATED_PARQUET.md#warnings). Tools
should ignore codes they don't know, since we will add more.

Warnings appear on an edit whose other changes still go out. An edit
from a source whose position we moved, by `position_corrected` or
`datum_converted`, carries that warning, whatever it changes; an
address warning such as `side_nearby` comes only with a change of
`addr:street` or `addr:housenumber`.

## New places

A create is a new node for an AllThePlaces feature that
OpenStreetMap lacks: a `missing_in_osm` row in `conflated.parquet`, or
a `located_in` row, a shop inside a mall or a café in a hotel. A
missing place is weaker evidence than a matched one, since the matcher
may have missed OpenStreetMap's feature or the spider's position may
be off. So we propose one only when nothing speaks against it:

- OpenStreetMap has no feature of an agreeing kind within 50 m, or
  100 m for large sites such as fuel stations, supermarkets, hotels,
  schools or parks, and none of any kind within 100 m whose name
  shares a distinctive word, such as a hotel that OpenStreetMap maps
  as its restaurant (`match.evidence.similar_osm`).
- The spider's positions are good: it has at least 20 features that
  matched, at least 80% of them lie within 50 m of their match, and
  its positions aren't Google Maps camera centers.
- No other feature of the spider sits at exactly the same point, as
  when a spider puts every store at the center of its town, or within
  10 m with an agreeing kind, as when it lists one place twice.
- Within 30 m, the spider has no feature of another kind that
  matched, such as the fuel station that a shop belongs to, since
  OpenStreetMap often maps the shop as part of the station.
- OpenStreetMap has no deletion candidate of the same brand within
  200 m, since that is likely the same place, moved or renamed.
- The position isn't rounded to three decimals, about 100 m, unless a
  host gives a better one.
- The kind is one that OpenStreetMap maps as a feature of its own.
  We leave out ATMs, money transfer and post partner counters in
  shops, street furniture (post boxes, parcel lockers, vending
  machines, bike rental docks, recycling, benches, toilets, parking),
  transit stops and stations, charging stations, the virtual scooter
  zones of the `gbfs` spider, the `standard_chartered_bank` spider,
  which gives every branch the brand of Standard Chartered Taiwan, the
  book boxes of `little_free_library`, a registry that keeps boxes
  long after they are gone, many in private front yards, the
  `worldcat` registry, which lists library institutions such as
  library systems and consortia at their head office rather than
  library buildings, banks whose name says they have
  machines only, such as a Sparkasse “SB-Center”, and offices without a street address,
  which are often advisors who visit their customers, such as the
  “AXA Épargne et Protection” advisors of `axa_fr`.

A create carries what the place is (`shop`, `amenity`, `tourism`,
`leisure`, `healthcare`, `craft`, `office`, and `cuisine`,
`religion`, `denomination`, `vending`), its names (`name`, `brand`,
`operator`, `network`, `branch`, their `:wikidata` IDs, and names in
other languages such as `name:th`), and the contact tags and
`opening_hours` that a modify would write where OpenStreetMap has
none, by the same rules, the `fuel` tags of a fuel station that a
modify would write, and `atm=yes` where AllThePlaces gives it
(but not `atm=no`). It must have a name, brand or operator. It
leaves out everything else, in particular addresses, `ref` and
brand-wide attributes such as `payment:*`, or `fuel:*` from a spider
that the `fuel` rule doesn't trust, which spiders often give wrongly. In `changes`, `old` is always null and `reason` is
`missing_in_osm`. A spider whose names rarely agree with
OpenStreetMap's (less than 10% of at least 20 matched features with a
name on both sides) gives its own labels, such as `kkiosk Faido EKZ
MI`, so its creates are named after the brand instead, or not made if
it has none. `shop=yes` beside another category, as on a fuel station
with a shop, is left out, and so is a `branch` with ASCII digits or
the brand in it, which is an address or a label of the spider, such
as `Target Watertown 1442`.

Features of several spiders for one place make one create, listed in
`sources`: within 30 m, of agreeing kinds, and sharing a phone number,
an email address or a brand, such as the Audi, Škoda and Volkswagen
spiders listing one dealer, which becomes
`brand=Audi;Volkswagen;Škoda`. Two features of one spider never merge,
not even through a feature of another spider that is like both.
Where the sources disagree on a tag, the tag is left out.

For a place inside another, `host` names the OpenStreetMap element it
sits in, and the new node goes inside the host's shape: at the
AllThePlaces point if that is inside, else 2 m inside the edge,
toward the host's middle. A point more than 100 m from its host
yields no create. If the tenant's opening hours reach beyond the
host's, the edit has the warning `hours_outside_host`.

## Turning a row into OSMChange or MapRoulette

| Action | OSMChange | MapRoulette |
| --- | --- | --- |
| modify | `<modify>` of the whole element: `osm.modified.version`, `osm.tags` with `changes` applied, plus `lat`/`lon` from `geometry` (node), `<nd ref>` from `way_members` (way) or `<member>` from `relation_members` (relation) | tag-fix task: `setTags` for each `new`, `unsetTags` for each null `new` |
| create | `<create>` of a `<node>` with a negative `id`, `lat`/`lon` from `geometry`, and a `<tag>` for each `new` | task at `geometry` with the tags to add; a reviewer looks at imagery or the `source_url` before adding the node |

A create should be checked against the live map first, since the
place may have been added since the planet file was made.

A tool applying a modify should first check that the live element's
version still equals `osm.modified.version`, or at least that each
live tag still equals `old`. Changeset tags such as `source` are up to
whoever runs the import.

An edit with a `source_url` can be checked from home against that
page. One without needs other evidence, since its value comes from a
brand-wide feed with no page for the one place.

## License

The file carries OpenStreetMap tags and IDs, so it is under the
[ODbL](https://opendatacommons.org/licenses/odbl/), like
`conflated.parquet`. The license of each AllThePlaces source is in the
`dataset_attributes` of [`spider-stats.parquet`](SPIDER_STATS.md), by
`sources.spider`.

## Data provenance

The file's key-value metadata `org.cyclonedx.bom` holds a
[CycloneDX](https://cyclonedx.org/) bill of materials, as in
[`conflated.parquet`](CONFLATED_PARQUET.md#data-provenance), naming
the inputs and the code that made the file. It also names the
release of [id-tagging-schema](https://github.com/openstreetmap/id-tagging-schema)
that [`edits.pmtiles`](EDITS_TILES.md), drawn from this file, takes
its icons from.
