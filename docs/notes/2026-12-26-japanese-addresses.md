# Japanese addresses: splitting them into OSM tags

*December 2026. Design note for
[#1249](https://github.com/brawer/osmdiffs/issues/1249), part of
[#1158](https://github.com/brawer/osmdiffs/issues/1158). Phase 1 is
built in [#1356](https://github.com/brawer/osmdiffs/pull/1356).
It replaces the Japan sketch in
[`2026-12-08-address-splitting.md`](2026-12-08-address-splitting.md).*

This note is for readers who don't know OSMDiffs: the OpenStreetMap
Japan community, the OSMF Licensing Working Group (LWG), and
contributors to this project. It explains:

- what we're trying to do;
- why addresses have to be split into parts;
- how Japanese addresses are built;
- how far the data already in OpenStreetMap (OSM) gets us;
- which other datasets exist, and what their licences allow;
- what we measured;
- our plan, and what we would like to ask the community and the LWG.

## What OSMDiffs does

[AllThePlaces](https://alltheplaces.xyz/) (ATP) is an open-source
project that collects the locations of shops, restaurants, banks,
fuel stations and other places from the companies' own websites,
such as their store finders. Each website has a small program, a
*spider*, that reads it. ATP publishes the result every week under
CC0. In
[2023](https://osmfoundation.org/wiki/Licensing_Working_Group/Minutes/2023-08-14#Ticket%232023081110000064_%E2%80%94_First_party_websites_as_sources),
the LWG confirmed that a company's own website is an acceptable
source for OSM.

OSMDiffs compares ATP with OSM. When an ATP place and an OSM feature
are the same place (a *match*), OSMDiffs suggests edits that fill in
what OSM lacks, such as opening hours, a phone number, or an
address. **OSMDiffs never edits OSM by itself.** Its suggestions go to
review tools, where a person checks each one before it is saved to
OSM ([`TECHNICAL_DESIGN.md`](../TECHNICAL_DESIGN.md)). For now,
address suggestions are switched off in every country. They are
switched on one country at a time, once a labelled sample shows that
they are right often enough.

## Why addresses must be split

OSM stores an address in parts, each in its own tag. ATP mostly gives
the address as one line of text, the way the company's website shows
it. In Japan, 83% of ATP's places have only such a line, in
`addr:full` or `addr:street_address`:

```text
ATP:  addr:full=静岡県袋井市上山梨４丁目１番１号

OSM:  addr:province=静岡県
      addr:city=袋井市
      addr:neighbourhood=上山梨四丁目
      addr:block_number=1
      addr:housenumber=1
```

So before OSMDiffs can suggest an address, it has to cut the line
into these parts, and write each part the way OSM's mappers write it.
In the example, OSM writes the chōme in kanji (`四丁目`), while the
website uses a full-width digit (`４丁目`). In most countries the
parts are a street and a house number, and we check the street
against the names of nearby OSM streets
([`2026-12-08-address-splitting.md`](2026-12-08-address-splitting.md)).
Japan works differently.

## How Japanese addresses are built

Most Japanese addresses don't name a street. They name areas inside
areas, and then numbers inside the smallest area:

| part | example | OSM tag |
|---|---|---|
| prefecture (都道府県) | 静岡県 | `addr:province` |
| county (郡), only for some towns and villages | 周智郡 | `addr:county` |
| city, town or village (市区町村) | 袋井市 | `addr:city` |
| ward of a large city (区) | 中央区 | `addr:suburb` |
| district (町字), often with a chōme (丁目) | 上山梨四丁目 | `addr:neighbourhood` |
| numbers | 1番1号, 1-1, 123番地4 | `addr:block_number`, `addr:housenumber` |

The tags follow
[JA:Key:addr:*](https://wiki.openstreetmap.org/wiki/JA:Key:addr:*)
and the
[approved 2022 proposal for place names](https://wiki.openstreetmap.org/wiki/Proposed_Japan_tagging/Places).
The proposal says that a district with its chōme, such as
`八幡一丁目`, is a single name. It is mapped as one
`place=neighbourhood`, with the chōme in kanji. Where a district has
both a 大字 and a 小字, the 大字 goes into `addr:quarter`.

**There are two numbering systems,** and the numbers mean different
things in each:

- **住居表示 (residence indication).** Since 1962, many towns number
  their houses by block. `四丁目1番1号` means chōme 4, block 1,
  house 1. OSM tags the block as `addr:block_number=1` and the house
  as `addr:housenumber=1`.
- **地番 (land-lot numbers).** Elsewhere, the address is the number of
  the land lot in the land register. `123番地4` means lot 123,
  sub-lot 4.

Both are often written in a short form, such as `1-1` or `123-4`.
**From the text alone, a short form can't be told apart.** Only the
explicit form `N番N号` is always 住居表示. To read a short form, one
has to know which system the district uses.

ATP writes the numbers like this. These are the 331,216 brand places
whose city we could recognise (see [Measurements](#measurements)):

| how the numbers are written | places |
|---|---:|
| explicit `N丁目N番N号` or `N番N号` | 9,747 (3%) |
| `N番地` (land lot, explicit) | 10,605 (3%) |
| `N丁目` and a short form, such as `4丁目1-1` | 34,704 (10%) |
| short `N-N-N` | 79,941 (24%) |
| short `N-N` | 99,865 (30%) |
| a single number | 52,296 (16%) |
| other, or no numbers | 44,058 (13%) |

Websites also mix full-width digits (`１２３`), several kinds of dash
(`－`, `‐`, `ー`), kanji numerals (`一丁目`), and the spellings
`ヶ`/`ケ`/`が`. Before comparing, OSMDiffs folds all of these to one
form.

## What OSM already knows

The Japan extract of 2026-11-05 has:

- 129,741 `place=neighbourhood` and 78,493 `place=quarter` nodes, most
  of them from the
  [MLIT ISJ import](https://wiki.openstreetmap.org/wiki/JA:MLIT_ISJ/import2019_outline);
- 306,393 objects with `addr:neighbourhood` and 141,003 with
  `addr:quarter`;
- 322,964 objects with `addr:block_number`, of which 203,001 also have
  `addr:neighbourhood` and `addr:housenumber`.

Mappers write these addresses in two styles: `addr:quarter=本町` with
`addr:neighbourhood=2丁目`, or `addr:neighbourhood=本町二丁目`. In
land-lot towns, they put the lot number in `addr:block_number` and the
sub-lot in `addr:housenumber`, as in Saku:
`addr:neighbourhood=平賀`, `addr:block_number=2386`,
`addr:housenumber=11`.

So from OSM alone, we can find:

- **the district,** by checking whether the line, just before the
  numbers, ends with the name of an OSM district nearby (within about
  1.5 km), and then writing OSM's spelling;
- **the numbers,** if the line uses the explicit `N番N号` form;
- **more numbers,** if the line uses a short form, but OSM already
  has an address nearby with the same district, chōme and block.
  This shows that the district uses 住居表示. It only helps where
  mappers have entered many addresses already.

## Other datasets

| dataset | publisher | what it has | licence |
|---|---|---|---|
| [Address Base Registry (ABR)](https://www.digital.go.jp/policies/base_registry_address), 町字 table | Digital Agency (デジタル庁) | every district (605,000), its spelling and reading, and whether it uses 住居表示 | [PDL 1.0](https://www.digital.go.jp/resources/open_data/public_data_license_v1.0), with ABR's [notes](https://www.digital.go.jp/policies/base_registry_address_tos) |
| ABR, 住居表示 tables | Digital Agency, from the municipalities | every block and house number in 住居表示 districts, with a point for each | the same |
| ABR, 地番 tables | Digital Agency, from the Ministry of Justice's land-register maps | land-lot numbers | PDL 1.0, but also the Ministry of Justice's [terms for its land-register maps](https://www.geospatial.jp/ckan/dataset/houmusyouchizu-riyoukiyaku), whose public-order clause the OSM Japan community considers incompatible with OSM |
| [位置参照情報](https://nlftp.mlit.go.jp/isj/) | Ministry of Land (MLIT) | points for districts and blocks | MLIT's own [terms of 2013](https://nlftp.mlit.go.jp/isj/agreement.html), not PDL: free use with attribution |
| [japanese-addresses-v2](https://github.com/geolonia/japanese-addresses-v2) | Geolonia | a ready-to-use build of ABR | derived from ABR |
| Wikidata | | about 11,000 districts as [chōchō](https://www.wikidata.org/wiki/Q5327369) items, and no property that says whether a district uses 住居表示 | CC0 |

[jp-address2osm](https://github.com/nyampire/jp-address2osm) and the
OSM Japan community's
[import of medical facilities](https://wiki.openstreetmap.org/wiki/Import/Catalogue/Japan_mhlw_facilities/address)
already use ABR in this way. They take the district from the 町字
table. They take the block and house number only if that pair is in
the 住居表示 table. For land-lot addresses, they write no numbers.

Wikidata can't stand in for ABR. It has a fiftieth of the districts,
and nothing about numbering.

## Licences

**PDL 1.0.** The Public Data License (公共データ利用規約 1.0) is the
Japanese government's standard open-data licence. The LWG's page
[PDL Japan and variants](https://osmfoundation.org/wiki/PDL_Japan_and_variants)
says that the plain PDL 1.0 is compatible with ODbL (LWG minutes of
2025-10-06). But each dataset may add its own "important notes" to
the PDL, and some notes may not be compatible. So the LWG reviews
PDL datasets one by one. So far it has approved one, a set of
orthophotos.

**ABR's notes** (本サイトのコンテンツの利用に係るPDL1.0に関する重要情報)
say three things:

1. Cite the source, in a given format.
2. If you edit or process the data, say so, and say who did it. Don't
   present the edited data as if the government had published it
   unchanged.
3. The 地番 tables (地番マスター and 地番マスター位置参照) also fall under
   the Ministry of Justice's terms for its land-register maps.

The LWG's page names notes like the first two, a citation format and
noting modifications, as compatible. The third is why we leave the
地番 tables out entirely.

**位置参照情報** is under MLIT's own terms of 2013, not PDL 1.0. So
the LWG's ruling doesn't cover it. We don't need it: the ABR 町字
table has the districts too.

**Our reading,** which the LWG has not yet confirmed: ABR's 町字 table
and its 住居表示 tables can be used for OSM, with attribution, and
with a note that we changed the form of the data. The 地番 tables
can't.

## Measurements

Inputs: ATP's run of 2026-12-12, OSM's Japan extract of 2026-11-05
(openstreetmap.fr), and ABR as Geolonia's build of 2024-12-25. We
used that build only to measure, because the Digital Agency's own
download didn't respond from our test machine. The scripts are in the
project's working files; they will move to `scripts/` if we build
phase 2.

ATP has 955,582 places in Japan. We counted these separately:

- **street furniture,** such as vending machines, public telephones,
  AEDs, bike-share stations, photo booths, parcel lockers, parking
  and standalone ATMs (498,791). ATP gives these the address of a
  nearby building. So OSMDiffs suggests no `addr:*` for them, only
  possibly `object:*` (see [question 4](#questions-for-the-osm-japan-community));
- **the MHLW medical facilities** (114,577), a government dataset
  under PDL 1.0 that OSMDiffs drops today, because it doesn't yet
  recognise that licence.

That leaves **342,214 brand places, of which 340,589 have a one-line
address:**

| step | OSM only | with ABR |
|---|---:|---:|
| prefecture and city | 331,216 (97%) | 331,216 (97%) |
| district | 316,808 (93%) | 317,701 (93%) |
| block and house number, explicit form only | 9,400 (3%) | |
| ... or OSM has the same district, chōme and block nearby | 29,331 (9%) | |
| ... or ABR says the district uses 住居表示 | | 130,150 (38%) |
| district uses 地番, by ABR | | 138,230 (41%) |

**The district.** OSM finds it about as often as ABR does. Where both
find one, they agree. The 37,000 cases that look like disagreements
are the same district, written with the chōme in a separate tag
(`addr:quarter=本町` and `addr:neighbourhood=2`).

**The numbers.** This is where ABR helps. With ABR, 4.4 times as many
places get a block and house number: 130,150 against 29,331.

**Precision.** We checked a random sample of 1,500 of the 130,150
against ABR's 住居表示 table:

| result | share |
|---|---:|
| the block and house are in the table | 74% |
| ... and the table's point is within 100 m of ATP's | 68% |
| ABR marks the district as 住居表示, but has no house table for it | 18% |
| not in the table | 8% |

So the 住居表示 flag alone isn't enough: one in twelve would be wrong.
Checking each number against the table, and its point against ATP's,
leaves about 89,000 places. That is three times as many as from OSM
alone.

**Phase 1 on the Japan extract.** The pipeline with
[#1356](https://github.com/brawer/osmdiffs/pull/1356) found a
district, block and house number for 17,179 ATP places, street
furniture included. Of the lines in the explicit form, 95% got a
district. Where the matched OSM feature already has
`addr:block_number` and `addr:housenumber`, ours agree in 1,360 of
1,451 cases (94%). In 19 of the 91 others, OSM has a land-lot number.
How the district is tagged agrees less often. Of the 1,489 matched
features with `addr:neighbourhood`:

| OSM's tagging | features |
|---|---:|
| the same single tag, `addr:neighbourhood=上山梨四丁目` | 706 |
| ... with the chōme written another way, such as `上山梨4丁目` | 27 |
| split, `addr:quarter=上山梨` and `addr:neighbourhood=四丁目` or `=4` | 664 |
| something else | 92 |

So the community's answer to the first question below matters.

**Land lots.** For the 138,230 places in 地番 districts, ABR can only
say that the numbers are land lots. The numbers themselves come from
the company's website. Nothing that we may use can check them.

## Plan

1. **Phase 1, OSM only:** [#1356](https://github.com/brawer/osmdiffs/pull/1356).
   For a line in the explicit form `N番N号`, find the district among
   OSM's district names nearby, and fill the `address` column of
   `conflated.parquet` with `addr:neighbourhood` in OSM's spelling,
   `addr:block_number` and `addr:housenumber`. No suggestions are made
   yet. The run log counts how often this agrees with the matched OSM
   feature's own address.
2. **Phase 1b, OSM's own blocks:** also read the short forms, when OSM
   already has the same district, chōme and block nearby. This needs a
   small index of OSM's Japanese addresses, built by `import_osm`.
3. **Ask the OSM Japan community** the questions below, and take
   their answers into phases 1 and 1b.
4. **Labelled sample, then switch on Japan** for address suggestions,
   if a labelled sample shows they are right often enough. A person
   still reviews each one.
5. **Ask the LWG** about ABR's 町字 and 住居表示 tables, as their page
   asks: name the dataset, give a machine translation of ABR's
   important notes, and say how accurate we think it is. We would
   welcome help from a Japanese speaker with this.
6. **Phase 2, with ABR, if the LWG agrees:** download ABR from the
   Digital Agency, and build a compact table of districts and 住居表示
   blocks in `fetch_inputs`. Read short forms in 住居表示 districts,
   and suggest numbers only when the block and house are in ABR's
   table and its point is within 100 m of ATP's. Cite ABR in the
   changeset's `source`, and list it on
   [Contributors#Japan](https://wiki.openstreetmap.org/wiki/Contributors#Japan).
   Never use the 地番 tables.
7. **Land lots: undecided.** Suggest them only if the community wants
   them, and only in the form it prefers.

Separately, the LWG's ruling on PDL 1.0 may also let OSMDiffs use
ATP's government datasets under that licence, such as the MHLW
medical facilities, which the community has already imported. That is
outside this note.

### Questions for the OSM Japan community

1. **Tagging the district.** Of the places that OSMDiffs matched and that
   already have an address, about half write the district in one tag and
   half split it ([Measurements](#measurements)). Should a suggested address write the
   district with its chōme as one `addr:neighbourhood`, as in
   `addr:neighbourhood=上山梨四丁目`, following the 2022 proposal? Or
   should it follow the nearby addresses where these use
   `addr:quarter=上山梨` and `addr:neighbourhood=四丁目`? Should it
   also add `addr:province`, `addr:city` and `addr:suburb`, or are
   these left to the boundaries?
2. **The numbers.** Is `addr:block_number=1` and
   `addr:housenumber=1` right for `1番1号`? How should a building
   number after the house number be written, as in `1番1-101号`?
3. **Land lots.** Should OSMDiffs suggest land-lot numbers from the
   companies' websites at all, and if so, as `addr:block_number=123`
   and `addr:housenumber=4` for `123番地4`?
4. **Street furniture.** ATP gives vending machines, public telephones,
   post boxes, AEDs, bike-share stations and lockers the address of a
   nearby building, not an address of their own. In other countries,
   OSMDiffs suggests such an address as
   [`object:*`](https://wiki.openstreetmap.org/wiki/Key:object:*)
   instead of `addr:*`, as in `object:street` and `object:housenumber`.
   It pre-approves these only in Germany, where mappers use `object:*`
   most. In Japan this would be `object:neighbourhood`,
   `object:block_number` and `object:housenumber`. In Japan's OSM
   data, `object:*` is used on a single object. Street furniture there
   mostly has no address at all: 215 of 53,494 vending machines, 118 of
   11,981 telephones and 1,227 of 19,745 post boxes have some `addr:*`.
   The exception is bike-share stations, where 14,050 of 20,394 do. ATP
   has 349,621 such objects with a one-line address in Japan. Should
   OSMDiffs suggest `object:*` tags for them, or leave their addresses
   out, even though they could help someone find a machine or a post
   box?
5. **Review.** Would Japanese mappers be willing to review address
   suggestions for shops whose OSM feature has no address yet, and in
   which tool?
6. **ABR and the LWG.** Could someone help us prepare the LWG request
   for ABR: check the machine translation of ABR's important notes,
   and share what the medical-facilities import learnt?
7. **ATP.** ATP puts some districts into `addr:street`
   ([#1248](https://github.com/brawer/osmdiffs/issues/1248)). Should
   this be reported to ATP as a bug, or is it wanted?

### Question for the Licensing Working Group

May data from the Digital Agency's Address Base Registry, namely the
町字 table and the 住居表示 tables, both under PDL 1.0 with the notes
quoted in [Licences](#licences), be used for edits to OSM? The edits
would be district names, block numbers and house numbers, each
reviewed by a person, with ABR cited as a source. The 地番 tables
would not be used.
