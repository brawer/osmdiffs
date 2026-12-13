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

## Not in this step

- Rewriting ATP's `addr:state` in the `address` column.
- Adding a state where ATP has none, or dropping it in countries where
  OSM rarely uses one (Germany, Switzerland).
- Picking a language for the `localized` form; a unit only says that
  one of its `name:<lang>` matched, not which.
