# State conventions: learning `addr:state` from OSM

*December 2026. Issue:
[#1185](https://github.com/brawer/osmdiffs/issues/1185); builds on the
admin-unit table ([`2026-12-12-admin-units.md`](2026-12-12-admin-units.md)).*

AllThePlaces (ATP) always writes the state-level part of an address as
`addr:state`. OpenStreetMap (OSM) has no single convention for it, so
the conflated `address` column should spell it the way OSM does in each
place. This note looks at what OSM does, proposes to learn the convention
from OSM itself, and describes the logging that the next planet run
should use to check this idea. The output doesn't change yet.

## What OSM does

The table below comes from taginfo for each country (Geofabrik's
extracts, December 2026), together with the wiki pages for
[`addr:state`](https://wiki.openstreetmap.org/wiki/Key:addr:state) and
[`addr:province`](https://wiki.openstreetmap.org/wiki/Key:addr:province).
On the planet, `addr:state` is on 28.9 million features and
`addr:province` on 10.7 million.

| Country | Key | Values |
|---|---|---|
| United States | `addr:state` | USPS codes: `NY` 4.6M, `CA` 2.3M |
| Australia | `addr:state` | codes only: `VIC` 195k, `TAS` 112k, `NSW` 111k |
| Canada | `addr:province` | differs by province: `QC` 509k, `BC` 97k and `AB` 76k as codes, but `Nova Scotia` 221k and `Ontario` 42k (vs `ON` 28k) as names |
| Brazil | `addr:state` | mostly codes (`PR`, `PE`, `MA`, `ES`, `SP`, `RJ`), with names in some states (`Ceará`, `Minas Gerais`) |
| Mexico | `addr:state` | mostly names (`Guanajuato`, `Nuevo León`), some abbreviations (`Oax`, `CDMX`), although the wiki asks for abbreviations |
| India, Malaysia | `addr:state` | names |
| Japan | `addr:province` | full prefecture names with suffix: `東京都`, `長野県` |
| Korea, Philippines, Indonesia | `addr:province` | full names, by the wiki |
| Italy | `addr:province` | the *provincia* (`admin_level=6`), names (`Macerata`, `Milano`) mixed with sigle (`TN`, `SP`, `GE`) |

So the key, the form and even the admin level vary by country, and in
Canada and Italy they also vary within one country. A table by country
would be wrong for those from the start.

## Learning the convention from OSM

Before matching, `conflate` goes over every feature of the OSM feature
index once (`StateConventions::learn` in
`src/pipeline/conflate/state_conventions.rs`). For each feature with
`addr:state` or `addr:province`, it looks up the admin units at the
feature's centroid and finds which unit the value names, and in which
*form*:

| Form | Example |
|---|---|
| `ref` | the unit's `ref`, or its `ISO3166-2` code without the country: `NSW` |
| `name` | its `name`: `New South Wales` |
| `localized` | one of its `name:<lang>`: `Nouvelle-Écosse` |
| `folded` | another current name, or one of the above spelled differently, by match key: `Vic`, `official_name` |
| `alternative` | `alt_name`, `short_name`, ... |
| `historic` | `old_name` |

When a value names several units, the best form wins, and then the
highest unit, so the canton of Zürich wins over the city. For each unit,
the pass counts features by (key, form). A unit with at least 10
features gets the (key, form) used most as its *convention*. A unit
with fewer falls back to the convention of its country.

The feature index only holds features that ATP can match, not every
address point in OSM. That's probably the right population, since those
are the features ATP's are compared to. Imported building addresses
(such as Québec's `QC`) weigh less, though.

The table stays as it is. The convention lives in memory for the
duration of `conflate`.

## What the next planet run should tell us

| Question | Logged as |
|---|---|
| How long the extra pass takes | `admin units: learned addr:state conventions from OSM`: `elapsed_ms`, `features`, `features_with_tag` |
| How many OSM values name a unit at all | same line: `matched`, `no_match`, `no_units` |
| Which convention each country has, and at which admin level | `admin units: addr:state conventions in XX`: `country_convention`, `forms`, `kinds` |
| Whether a rule by country would be enough, or we need one by unit | same line: `country_rule_share` and `unit_rule_share`, the share of OSM values each rule predicts, and `units_by_convention` |
| Which units have no clear convention, maybe worth asking the local community about | `admin units: mixed addr:state convention in ...`: the 100 units with the most features (at least 20) whose convention covers less than 90% of them |
| How ATP's values compare | `admin units: ATP addr:state against OSM conventions`, and one `admin units: ATP addr:state in XX` line for each of the 40 countries with the most values: `agree`, `other_form`, `other_key`, `other_key_and_form`, `no_match`, `no_convention`, `by_country` |
| What rewriting would actually do | same line: `top_rewrites`, such as `addr:state=Ontario→addr:province=ON:120` |

If `unit_rule_share` is close to 1 in most countries, rewriting can go
by unit as planned. Where it is low, as it might be in Canada or Italy,
OSM itself is inconsistent. There, it may be better to leave ATP's value
as it is and to ask the local mapping community to settle on one
convention.

## Measured on the planet (v0.9.9, December 2026)

The v0.9.9 run of 2026-12-14 (planet 2026-12-07, ATP run
`2026-12-05-13-32-33`) logged the following.

**The extra pass** took 5.9 minutes (`elapsed_ms` 356,203) over
175.8 million indexed features, of which 1.99 million have
`addr:state` or `addr:province` (1.49 million and 0.51 million
values). 1,941,713 values (97%) name a unit around the feature,
59,903 don't, and 25 features have no unit at all. 1,097 of the
1,939 units that OSM values name have at least 10 features and so a
convention of their own.

**By country or by unit.** Over the 60 countries, weighted by
values, a rule by country predicts 95.5% of OSM's values and a rule
by unit 97.5%. Without the United States, which is 62% of all values
and nearly uniform, it is 88.4% against 93.7%. The rule by unit helps
most where countries are federal or mixed: Italy (0.59 → 0.90),
Thailand (0.65 → 0.97), Iraq (0.44 → 0.85), China (0.76 → 0.93),
Chile (0.66 → 0.94), Brazil (0.81 → 0.93). It reaches 0.95 or more in
24 of the 60 countries, among them the US, Japan, Korea, Australia,
India, Peru, the Philippines and South Africa. It stays below 0.8 in
Canada (0.68), Mexico (0.80), Argentina (0.78), Vietnam (0.72),
Poland (0.74) and a few small samples. 167 units with at least 20
features have no convention that covers 90% of them, for example
Ontario, Québec, Alberta, São Paulo, Minas Gerais, Ciudad de México,
Buenos Aires, Delhi, Maharashtra, 北京市 and 上海市.

**ATP against OSM.** Of 2,976,064 ATP values, 1,904,825 (64%)
already agree with the convention, 125,795 are in another form,
362,017 use the other key, 236,399 both, 304,204 name no unit and
41,655 are in units and countries without a convention. 475,561 were
compared with their country's convention because their unit had too
few OSM features. By country:

- **US**: 1,464,387 of 1,468,836 agree.
- **Japan**: 90,531 agree; 32,635 use `addr:state` where OSM uses
  `addr:province` (`addr:state=東京都` 3,685 times).
- **Canada**: 4 of 114,243 agree, since ATP always writes
  `addr:state`. The convention then differs by province:
  `addr:state=ON→addr:province=Ontario` (42,879), but `QC`, `BC`, `AB`
  and `SK` stay codes.
- **Australia**: 69,681 agree; 6,490 full names would become codes
  (`Victoria→VIC`).
- **Brazil**: 27,333 agree; 18,054 are in the other form, in both
  directions (`MG→Minas Gerais`, `São Paulo→SP`), as OSM itself is
  mixed by state.
- **India**: 53,241 agree; most of the 11,771 others are in capitals
  (`GUJARAT→Gujarat`).

**What the `top_rewrites` show is wrong.** Rewriting as logged
would do harm in these cases:

1. *Values that name the country.* `addr:state=Thailand→addr:province=ประเทศไทย`
   (1,418), `UK→United Kingdom` (736), `Česká republika→Česko`,
   `ID→Indonesia`, `TW→臺灣`. Mexico has 3,269 OSM values that name an
   `admin_level=2` unit. These should be dropped, not rewritten; a
   country is never a unit for this.
2. *Conventions learned from a handful of values.* France, Great
   Britain and Germany have hardly any `addr:state` in the feature
   index (Great Britain 111 values, Germany 98), but the country
   convention applies anyway, so all of France's regions would move to
   `addr:province` (`Ile-de-France→addr:province=Île-de-France`,
   10,992), and `Scotland` would become `Alba / Scotland`. A country
   convention needs a minimum count, like the unit's 10. Below it, the
   question is rather whether to drop the value.
3. *Changing the key also changes the level.* `addr:state=Lombardia→addr:province=Lombardia`
   (1,976) keeps the region but moves it to the key that Italy uses
   for the *provincia*; `addr:state=Stockholm→addr:province=Stockholms kommun`
   picks a municipality. A rewrite should only change the key if the
   unit is at the level that the convention's units are at.
4. *The log shows a form where it should show a value*:
   `addr:state=mazowieckie→addr:province=alternative` (4,796),
   `Ciudad de México→addr:state=alternative`, and in the US
   `addr:state=MI→addr:state=?` (29). Only the log is affected, but a
   rewrite would need the value.

So, for the decisions in the plan on
[#1185](https://github.com/brawer/osmdiffs/issues/1185): rewriting
by unit looks safe for the US, Japan, Korea, Australia, South Africa,
the Philippines and India (case only), once country-level units and
thin country conventions are left out. Canada, Mexico, Argentina,
Brazil, Poland and Vietnam are mixed in OSM itself, so their ATP
values are better left as they are.

## Changed for the next run

The four problems above are fixed in the logs, so that the next run
measures what a rewrite would really do. The `address` column still
doesn't change.

1. A unit of `admin_level=2` never counts as named. Values that name
   the country are logged as `names_country`, for OSM's values and for
   ATP's, and are not rewritten.
2. A country gets a convention only if at least 500 of its OSM values
   name a unit (`min_country_samples`). Below that, ATP's values in
   units without a convention of their own count as `no_convention`.
3. For each country and key, the log gives the kind of unit that most
   OSM values of that key name (`addr_state_kind`,
   `addr_province_kind`). An ATP value whose unit is of another kind
   than the convention's key names is logged as `other_level` and not
   rewritten: `Lombardia` (a region) is not moved to Italy's
   `addr:province`, which names the *provincia*, and a city such as
   `San Jose` is not turned into a state code.
4. Each unit keeps how OSM's features spell it, by key and form. A
   rewrite takes the most common spelling in the convention's form,
   else the unit's `ref` or `name`. If there is none, the value is
   logged as `no_value` and not rewritten, instead of `?` or the
   form's label.

## Measured on the planet (v0.9.10, December 2026)

The v0.9.10 run, on the same planet and ATP data, shows that the four
fixes work: 10,991 ATP values name the country (`Thailand` 1,419,
`UK` 826); France and Germany fall under `no_convention`; 41,222
values would change level and are held back (Italy 14,925, Russia
13,849); only 306 have no value to write. The learning pass took 8.9
minutes, as it now also learns city names (#1188).

What learned rules would still get wrong: they copy odd spellings that
OSM uses most for a unit (`İzmir→IZMIR`, `Ciudad de México→México`,
`Oaxaca→Oax`); they follow units where OSM itself is split (Québec
48%, Ontario 55%); a unit with 10 OSM values gets a rule even in a
country that hardly uses the key (New Zealand has 83 values, yet
`Canterbury→addr:province` 616 times); and Italy falls back to a
country rule that fits 59% of its values.

## A table written by hand

So rather than rewriting by what each run learns, `conflate` now
follows a table in the code (`src/pipeline/conflate/state_table.rs`),
which is predictable and easy to fix. It was seeded from the v0.9.10
logs and taginfo:

| Country | Key | Form | Share of OSM's values (v0.9.10) |
|---|---|---|---|
| US | `addr:state` | ref | 0.999 |
| AU | `addr:state` | ref | 1.0 |
| PR | `addr:state` | ref | 1.0 |
| IN | `addr:state` | name | 0.956 |
| UY | `addr:state` | name | 1.0 |
| JP | `addr:province` | name | 0.998 |
| KR | `addr:province` | name | 1.0 |
| ZA | `addr:province` | name | 0.999 |
| PH | `addr:province` | name | 0.965 (0.997 by unit) |

Countries where OSM is mixed get entries by unit, where OSM is
consistent for that unit. In Canada, British Columbia uses
`addr:province=BC` (94% in all of OSM) and Nova Scotia
`addr:province=Nova Scotia` (100%); the other provinces are mixed, and
are left out. Brazil has too few `addr:state` values in OSM, and its
two-letter codes collide with other countries' in taginfo (`SC`,
`PA`, `MA`), so no state could be checked; it is left out for now.
Peru's `addr:province` names both departments (`admin_level=4`) and
provinces (`6`), so it is left out too.

The rules, for ATP's `addr:state`, else its `addr:province`:

- Only in countries of the table. Elsewhere ATP's value stays.
- The value must name a unit around the feature, which is not the
  country, and is of the table's kind (`admin_level=4`).
- The value written is the unit's `ref` or its `name`, never a
  spelling learned from OSM.
- It goes into the `address` column, and replaces ATP's `addr:state`
  and `addr:province` in the OSM-ready tags.

The learning pass still runs. `admin units: addr:state table against
OSM in XX` logs, for each country of the table, the share of OSM's
values that follow it and the units whose features mostly don't; and
for each unit entry, the share of its features. `admin units: ATP
addr:state by the convention table` logs what happened to ATP's
values (`same`, `rewritten`, `names_country`, `other_level`,
`no_convention`, ...), with the top rewrites by country.

## Not in this step

- Dropping values that name the country. The `address` column has no
  way yet to say that a tag should go.
- Adding a state where ATP has none, or dropping it in countries where
  OSM rarely uses one (Germany, Switzerland).
- Picking a language for the `localized` form; a unit only says that
  one of its `name:<lang>` matched, not which. CLDR's subdivision names
  might help here.

## Passing the tag to the web app

*December 2026.*

The normalized tag in `address.tags` is only there if the street was
confirmed. In the release of 2026-12-21, 2 of 129,725 places in Japan
with a state from ATP had it. So the web app compared ATP's
`addr:state` with OSM's: of its 791,601 suggestions to add a state to a
matched place, 453,163 were in countries that aren't in the table, where
OSM rarely has one, and 15,690 suggested `addr:state` for a feature that
already had `addr:province`.

`address.context.state.osm_tag` now has the tag for the place's
location, for every place in a country of the table. Two things changed
in the table:

- **`expected`** says whether OSM's addresses usually have the tag. How
  consistently they spell it doesn't tell: India spells it consistently,
  but only 2% of the matched features with `addr:city` have it, and in
  Uruguay none does.
- **Canada** is now covered as a whole. The key is clear, and ATP's
  `addr:state` was wrong everywhere but in two provinces. The form isn't:
  matched features in Ontario have `Ontario` 1,569 and `ON` 1,044 times,
  in Québec `QC` 757 and `Québec` 725 times. We write the code, as the
  OSM wiki asks, except in Nova Scotia, New Brunswick and Prince Edward
  Island, where most features have the name. This also applies to
  `address.tags`.

In countries of the table, `address.context.state` is the unit of the
table's kind. In the Philippines, this moves it from the region to the
province, which is what `addr:province` names there.
