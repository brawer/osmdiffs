# Address context: where a place lies, as OSM's addresses say it

*December 2026. Part of
[#1319](https://github.com/brawer/osmdiffs/issues/1319); built in
[#1351](https://github.com/brawer/osmdiffs/pull/1351) (state),
[#1352](https://github.com/brawer/osmdiffs/pull/1352) (city) and
[#1353](https://github.com/brawer/osmdiffs/pull/1353) (neighbourhood)
and the postcode;
builds on the admin-unit table
([`2026-12-12-admin-units.md`](2026-12-12-admin-units.md)) and the state
conventions ([`2026-12-13-state-conventions.md`](2026-12-13-state-conventions.md)).*

`address.context` in `conflated.parquet` and `details.zip` says where a
place lies: its country, state, city, in some countries its
neighbourhood, and its postcode. It is looked up at the place's location in OpenStreetMap
(OSM)'s boundaries, not taken from the place's own tags. This note says
what the context is for, why it can't be a simple lookup, and how each
field is computed. The fields themselves are documented in
[`CONFLATED_PARQUET.md`](../outputs/CONFLATED_PARQUET.md#context).

## What it is for

1. **Showing a formatted address in the web app.** A mapper reviewing a
   place wants to read its address as people write it there:
   `Halkapınar Mahallesi Pakistan Bulvarı No:19/11A Konak/İzmir` in
   Turkey, `Bahnhofstrasse 1, 8001 Zürich` in Switzerland. AllThePlaces
   (ATP) often gives only part of it, such as a street and house
   number, or a city in the wrong form. The context fills in the rest
   from OSM, so the app can format a whole address for any place
   ([osmdiffs-app#159](https://github.com/brawer/osmdiffs-app/issues/159)).
2. **Setting tags by OSM's conventions.** When the app suggests
   `addr:*` tags, they should look like the tags that mappers nearby
   already use. OSM has no single convention: the state is
   `addr:state=CA` in the United States and `addr:province=東京都` in
   Japan; the neighbourhood is `addr:neighbourhood` in Turkey and
   `addr:suburb` in Brazil; Biel's `addr:city` is `Biel/Bienne`, which
   is neither of its `name:de` and `name:fr`. Each unit of the context
   has an `osm_tag` with the key and value that OSM uses there, where
   we know them. For the state, `expected` also says whether OSM's
   addresses there usually have the tag at all, so the app doesn't
   suggest `addr:state` in India, where few addresses have it.
3. **Localization.** The app shows the address in the reader's
   language where it can. The state, city and neighbourhood have
   `names` by BCP 47 language tag, from OSM's `name:<lang>` tags, so a
   French reader sees `Bienne` and a German one `Biel`. A unit with only
   a `name` gives it under `und`, the tag for an undetermined language.
   In Japan, OSM has readings too, as `ja-Hira` and `ja-Latn`. The app
   gets the names of countries from the browser.

`address.tags` is different. It holds the `addr:*` tags to write, and
needs a street that OSM confirmed. The context follows from the
location alone, so every row that has a location has one, even where
ATP's address couldn't be matched.

## Why it isn't a simple lookup

A point-in-polygon lookup gives the units around a place, but not which
of them is the state, the city or the neighbourhood, nor how addresses
name them. OSM's data model leaves that to each country, and sometimes
to each region:

- **`admin_level` means different things.** 4 is a canton in
  Switzerland and a prefecture in Japan; 8 is a municipality in
  Germany and a *mahalle* in Turkey. In the Philippines, addresses
  name the province (4), not the region (3).
- **`addr:city` names different levels.** In most of Germany it is the
  municipality (8), but in Berlin the state (4), never its districts.
  In Greater London it is the post town `London`, not the borough.
  In Turkey it is the province, and the district goes into
  `addr:district`.
- **Keys and forms differ.** The state is `addr:state` or
  `addr:province`, as a code (`NSW`) or a name (`Nova Scotia`), and in
  Canada this differs by province. The neighbourhood has no common key
  at all.
- **Units are mapped in different ways.** A neighbourhood may be a
  boundary relation, a `place=*` area, or only a `place=*` node. Some
  states have no `ISO3166-2` code in OSM (in Korea), or one of another
  country (Puerto Rico's is `US-PR`).
- **Borders overlap in our table.** The admin-unit table simplifies
  polygons and grows them by up to 200 m, so that no place falls out
  of its unit. Near a border, two units of the same kind are found.

A table by country would be wrong in Berlin, London, Canada and Italy
from the start. So where we can, we learn the conventions from OSM's
own features, unit by unit, and keep hand-written tables for what
can't be learned reliably.

## How each field is computed

The location is the centroid of the matched OSM feature, or else of
the ATP feature, which is usually less accurate. The admin-unit table
gives the units whose (grown) polygon contains it. Before matching,
`conflate` goes once over every OSM feature in the feature index and
counts how its `addr:*` tags name the units around it
(`osm_addresses::learn`); that is what "learned" means below.

| Field | Which unit | `osm_tag` | Source |
|---|---|---|---|
| `country` | the built-in country borders | none | code built in; Wikidata item from the `admin_level=2` unit |
| `state` | the unit with an `ISO3166-2` code of the country at the lowest `admin_level`, or the kind that the state table names | `addr:state` or `addr:province`, code or name | hand-written state table (`state_table.rs`) |
| `city` | the most local unit that OSM's `addr:city` values name | `addr:city`, OSM's most common spelling | learned (`city_names.rs`) |
| `neighbourhood` | the same, within the city, from the country's key | the country's key and spelling | learned (`neighbourhoods.rs`), countries and two keys by hand |
| `postcode` | no unit: the `addr:postcode` that most OSM features around have | `addr:postcode`, the value if found, and `expected` | learned (`postcodes.rs`), formats by hand (`postcode.rs`) |

### Country

The code comes from the country borders that the pipeline has built
in, which are coarse but have no gaps. The Wikidata item is the
`wikidata` tag of the `admin_level=2` unit with that `ISO3166-1` code.

### State

The state is the unit with an `ISO3166-2` code of that country, at the
lowest `admin_level` that has one: the canton (`CH-ZH`), the US state
(`US-CA`), the French region (`FR-ARA`) rather than the département.
Where the state table knows which kind of unit addresses name, it is
one of those instead, with or without a code: the province in the
Philippines, Puerto Rico as a state of its own.

`osm_tag` comes from that hand-written table, for the United States,
Puerto Rico, Canada, Australia, India, Uruguay, Japan, Korea, the
Philippines and South Africa. We first tried to learn the convention
from OSM, as the state-conventions note describes. The planet run
showed that a rule by unit predicts 97.5% of OSM's values, but OSM
itself is inconsistent in Canada, Mexico and Argentina. A short table,
seeded from those logs and taginfo, is predictable and easy to fix.

`names` come from the boundary, like the city's. We also looked at
CLDR, whose Japanese subdivision names have no readings, and at
Wikidata, where all 47 prefectures have a reading in kana, but only 4
the property for the one in Latin letters. In OSM, all 47 have
`name:ja-Hira` and `name:ja-Latn`. Its names in other languages have
more gaps in some countries, such as Czechia.

### City

`CityNames` counts, for every OSM feature with `addr:city`, which unit
around it the value names, by name, `name:<lang>`, `ref` or match key.
A unit's *share* is the part of the features in it whose `addr:city`
names it, once at least 10 features lie in it. A unit counts as a city
if its share is at least one half. Berlin's share is close to 1, and
Charlottenburg's close to 0, since its features say `Berlin`. The
city is the most local boundary that counts, or else a `place=*`
area.

A small village has fewer than 10 features with `addr:city`, too few
to tell. It still counts if it is of the kind that the country's
`addr:city` usually names: the kind that at least half of OSM's
values in the country name, such as `admin_level=8` in Switzerland.

`osm_tag.value` is the spelling that most of the unit's features use,
if at least 3 do. The same counts already normalize ATP's own
`addr:city` in `address.tags`, as the admin-units note describes.

### Neighbourhood

Only some address formats name a unit below the city. The list is the
13 countries where both Google's
[libaddressinput](https://github.com/google/libaddressinput) (a `%D`
line) and OpenCage's
[address-formatting](https://github.com/OpenCageData/address-formatting)
templates have one: Brazil (*bairro*), China and Korea (区, 구),
Colombia, Ireland (townland), Iran, Mexico (*colonia*), Malaysia, New
Zealand, the Philippines (*barangay*), Pakistan, Thailand (*tambon*,
*khwaeng*) and South Africa. Turkey is added by hand: neither source
has a line for it, but Turkish addresses name the *mahalle* first, as
the address-formats note found. Elsewhere, there is no
`neighbourhood`, even if OSM has `place=suburb` areas, so the app
doesn't add a part that local addresses leave out. OpenCage's
templates have a neighbourhood line in about 60 countries, but they
follow what Nominatim returns more than postal practice.

The key differs by country, so in those countries `Neighbourhoods`
counts, for each of `addr:neighbourhood`, `addr:suburb`,
`addr:quarter`, `addr:district`, `addr:subdistrict` and
`addr:townland`, what `CityNames` counts for `addr:city`. A country's
key is the one most of its features have, if at least 10 do. In Turkey
and Thailand, `addr:district` is a larger unit (the *ilçe*, the
*amphoe*) that may be tagged more often than the neighbourhood, so
their keys are fixed: `addr:neighbourhood` and `addr:subdistrict`.
The unit is then found as for the city, from the values of that key,
but only among units within the city: a boundary at a higher
`admin_level` than the city's, or a `place=*` area.

### Postcode

OSM maps postcode areas as boundaries in only a few places: taginfo
counts about 60,000 `boundary=postal_code` ways and relations, against
124 million features with `addr:postcode`. So the postcode isn't a
unit of the admin-unit table, but is learned from the features. In the
same pass as the city, `Postcodes` counts each OSM feature's
`addr:postcode` in the S2 cell of about 150 m around its centroid, in
the canonical form of its country's formats (`osm_postcode`, the one
that also splits postcodes out of ATP's one-line addresses). A value
in none of the formats, such as `8001;8002`, or of a country whose
formats we don't know, is not counted. A ZIP+4 code counts as its
five-digit ZIP code, the area that addresses name.

At a place, it looks at the cells around it, of about 150 m, 300 m,
600 m and 1.2 km, and takes the first with at least 3 counted
features. The postcode is the one that at least three quarters of
them have. If none has, as on the border of two postcode areas, the
place's own `addr:postcode`, OSM's or else ATP's, picks one of theirs.
Otherwise there is none. The feature index has the features that
might match ATP's, not every address point, so a postcode area
without shops or amenities in OSM has no postcode in the context.

In most countries a postcode is an area of a few kilometres, but in
some it is a street, a block or a building. A British postcode has
about 15 addresses, a Dutch one a side of a street, an Irish Eircode a
single address, a Singaporean one a building; in Brazil, cities have
one CEP per street. There, a neighbour's postcode is often wrong.
Rather than a table of such countries, `Postcodes` measures each
country's agreement: of the features in cells of about 600 m with at
least two, the share whose postcode is the most common of their cell.
A country gets postcodes only if that is at least 80%, over at least
100 features. We expect the United Kingdom, the Netherlands, Ireland
and Singapore to fall below, and Switzerland, Germany, France and the
United States to stay well above; the next planet run will tell.

Where no postcode is found, the app should still offer an
`addr:postcode` field if OSM's addresses there usually have one, as in
Britain. So the postcode has an `osm_tag` with the same fields as the
state's, `key`, `value` and `expected`, but `value` is null where none
was found. `expected` is learned: it is true if at least half of the
country's OSM features with `addr:housenumber` have `addr:postcode`,
over at least 100 of them. Without enough features to tell, the
postcode is null.

#### Does it need localization?

No. A postcode is the same in every language. Google's libaddressinput
has data by country and language (`data/CH--fr`, `data/CA--fr`), and
in none of them does the postcode pattern (`zip`) change with the
language; OSM's `addr:postcode` has no `:<lang>` variants either. So
unlike the city, the postcode has no `names`, just the value and
whether OSM expects it.

What does differ, and is up to the formatter in the app
([osmdiffs-app#159](https://github.com/brawer/osmdiffs-app/issues/159)),
is how an address writes it:

- **Where.** Before the city in most of Europe (`8001 Zürich`), after
  the state in the United States (`CA 94043`), on a line of its own in
  Britain. For 14 countries, libaddressinput has a Latin format
  (`lfmt`) besides the local one (`fmt`), and in China and Japan they
  put it in different places: first in an address written in Chinese
  or Japanese, last in one written in Latin letters.
- **Prefix.** libaddressinput's `postprefix` adds `CH-`, `FL-`, `FI-`,
  `SE-` and others in 15 countries for international mail, and Japan's
  format writes `〒` before it. Neither belongs in `addr:postcode`.
- **Label.** A form asks for a "postal code" in 240 countries, a "ZIP
  code" in 10 (the United States and its territories), a "PIN code" in
  India and an "Eircode" in Ireland (`zip_name_type`).
- **No postcode.** 70 countries and territories have none in
  libaddressinput, such as the United Arab Emirates, Hong Kong and
  most of Africa. There, `postcode` is null, since `osm_postcode`
  knows no format for them.

### Near a border

Where the grown polygons overlap, two countries, states, cities or
neighbourhoods are found. OSM asks mappers to tag the address near
borders, so the place's own tags pick one: `addr:country`, `addr:state`
or `addr:province`, `addr:city`, or the neighbourhood's key, the OSM
feature's first, else ATP's. Without a tag that picks one, the field
is null rather than a guess. The country and state also have
`near_border`, which is true exactly there, so a formatter can prefer
the place's own tags. The city and neighbourhood have none: a
neighbouring city is as plausible as the one found, and the hint or a
null already covers it.

## What we don't do yet

- **Postcode boundaries.** Where OSM has `boundary=postal_code`, as in
  parts of Germany and Russia, they could fill the gaps of the learned
  postcodes, where no feature around has one.
- **Neighbourhoods as place nodes.** Neighbourhoods that OSM maps only
  as nodes, not as areas, give no `neighbourhood`. Turkey's *mahalle*
  are boundaries, but Brazil and Mexico may lose some. The street
  matcher's neighbourhood-name index, which has nodes, could fill this.
- **Deletion candidates** have no context yet, since they have no ATP
  feature.
- **Size.** Some states and cities have `name:<lang>` in 100 or more
  languages. What that adds to `details.zip` is in
  [the note on feature details](2026-12-23-feature-details.md). The
  state keeps only its names in its official languages; the city and
  neighbourhood still have all.

## What the next planet run should tell us

| Question | Logged as |
|---|---|
| Which kind of unit `addr:city` names, by country | `admin units: OSM addr:city in XX`: `kinds` |
| Which key each country uses for the neighbourhood, and how many values name a unit | `admin units: OSM neighbourhoods in XX`: `key`, `kind`, `values_matched` |
| Whether the state table agrees with OSM | `admin units: addr:state table against OSM in XX`, as in the state-conventions note |
| Which countries' neighbouring features agree on the postcode | `admin units: OSM addr:postcode in XX`: `agreement`, `has_postcodes` |

If a country's neighbourhood key or kind looks wrong, as `addr:district`
did for Turkey, it can get a fixed key like Turkey and Thailand.
