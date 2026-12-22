# Splitting AllThePlaces addresses into OSM address tags

Investigation note and plan for suggesting address tags. The
implementation is tracked in
[#1158](https://github.com/brawer/osmdiffs/issues/1158). It follows
on from [#1126](https://github.com/brawer/osmdiffs/issues/1126),
which asked for Japanese addresses to be split before they are
suggested.

## Background

[AllThePlaces](https://alltheplaces.xyz/) (ATP) collects the locations
of shops, banks, fuel stations and other places from the websites of
the companies that run them. Each website has a small program, a
*spider*, that reads its store finder. OSMDiffs compares ATP with
[OpenStreetMap](https://www.openstreetmap.org/) (OSM). When an ATP
place and an OSM feature are the same place (a *match*), OSMDiffs can
suggest edits that fill in what OSM is missing, such as a phone
number or opening hours. A person checks each suggestion before it
goes into OSM.

Addresses would be a useful thing to fill in, but OSMDiffs doesn't
suggest them yet. The problem is their shape.

**OSM** stores an address in parts. A shop in Berlin has
`addr:street=Müllerstraße` and `addr:housenumber=10`, plus
`addr:postcode` and `addr:city`. The street is written out in full,
without abbreviations.

**ATP** mostly stores it as one line of text, the way the company's
website shows it: `addr:street_address=Müllerstr. 10` or
`addr:full=Müllerstr. 10, 13353 Berlin`. ATP's
[data format](https://github.com/alltheplaces/alltheplaces/blob/master/DATA_FORMAT.md)
says it doesn't try to split addresses, and that users should
interpret them themselves.

So before OSMDiffs can suggest an address, it has to split the line
into street and house number, and spell the street the way OSM does.

## Short answer

- **Yes, split them.** 82% of the places ATP collects from brands
  have only a one-line address.
- **Finding the house number is easy.** About 100 lines of simple
  rules find it 91–99% of the time in the countries we tested.
- **Spelling the street is the hard part.** In Massachusetts only 26%
  of the streets come out as OSM writes them (`MAIN ST` against
  `Main Street`).
- **So take the spelling from OSM.** Look the street up among the
  names of OSM streets within 300 m, and write OSM's spelling. Then
  80–90% of addresses come out right in the US, Germany,
  Switzerland and the UK, and 55–77% in France, Italy and Brazil.
- **Don't use libpostal's parser.** libpostal is the best-known
  address parser. On ATP's addresses it was no better than the simple
  rules, and it would need about 2 GB of memory, a 1.9 GB model, and
  a C library. Its abbreviation lists are useful, though, and small.
- **Leave Japan for later.** Japanese addresses work differently, and
  a correct split needs either a government address register or
  confirmation from OSM. See [Japan](#japan).

## How ATP gives addresses

ATP run of 2026-11-28, counting only brand spiders (4,798 of 5,905
spiders, 6.2 million places). The other spiders mostly collect trees,
power poles and address points, which OSMDiffs doesn't edit.

| form | places | share |
|---|---:|---:|
| only `addr:street_address` | 3,748,915 | 61% |
| only `addr:full` | 1,314,103 | 21% |
| no address | 709,958 | 12% |
| `addr:street` and `addr:housenumber` | 314,833 | 5% |
| `addr:street` without a house number | 86,134 | 1% |

Of the spiders, 3,184 mostly give `addr:street_address`, 1,193
`addr:full`, and only 189 give the parts. Most one-line addresses
come with the postcode or city in separate tags (96% of the
`addr:street_address` ones), so the line usually holds just the
street and number.

Where the house number sits differs by country, but within most
countries it's predictable:

| country | places | one-line only | house number |
|---|---:|---:|---|
| US | 1,433,211 | 97% | first in 95% |
| Japan | 890,770 | 83% | Japanese block address |
| UK | 471,579 | 91% | first in 30%; a third have none |
| Germany | 407,103 | 50% | last in 96% |
| France | 338,128 | 77% | first in 62%; a quarter have none |
| Italy | 203,485 | 98% | last in 66%, often after a comma |
| Switzerland | 195,679 | 22% | last in 84% |
| Poland | 191,691 | 66% | last in 85% |
| India | 158,553 | 100% | free text |
| Brazil | 57,248 | 85% | last in 61% |

Countries where addresses are mostly free text, such as India,
Turkey, Russia, China and Korea, would each need their own work, and
are left out for now.

Since run `2026-12-19-13-33-01`, ATP itself fills `addr:street`,
`addr:housenumber` and sometimes `addr:unit` from `addr:street_address`
by libpostal, and marks such places with `@addr:parsed_by`. We drop
these three tags on import and split the line by our own rules, as
before
([brawer/osmdiffs#1290](https://github.com/brawer/osmdiffs/issues/1290)).
In that run, 2,594,354 places had the marker. Where libpostal gave
both street and number, our rules gave the same street and number for
2,154,297 of them (95%); 33,501 differed (street 17,553, number 7,616,
both 8,332), and for 67,865 our rules gave something else, mostly
`Unsplit` (59,225, half of them Japanese, Hungarian `41.` and
Korean lines). Where they differ, our rules are right more often for
Turkish `No:`, Polish `lok.`, French `bis`, ranges such as `17 - 19`
and letters such as `42 A`; libpostal is right more often for an
American suite number after the street, as `3411 Trinity Mills Rd 310`.

Some places in countries with a non-Latin script have their address
written in Latin letters. See [Other scripts](#other-scripts) for
how often, and what we plan for those countries.

## How we measured

For seven regions we took 2,000 random ATP places with a one-line
address and paired each with the nearest OSM address within 60 m
whose house number appears in the ATP text. That OSM address is the
reference. The regions were Berlin, Massachusetts, Switzerland,
Greater London, Île-de-France, Lombardia and Brazil's Sudeste.

Because the pairs are chosen by house number, the sample leans
towards addresses that agree. It measures how well we split and
spell, not how often ATP is wrong.

"Right" below means the house number is right and the street is
spelled exactly as in the reference, apart from upper and lower case.

## Splitting: simple rules or libpostal

The rules take the number from the start or the end of the line
(`123 Main St`, `Hauptstr. 5`). They also handle a number after a
comma (`Via Roma, 6`), a number before a comma (`439, avenue …`),
unit and floor suffixes (`Ste 100`, `lok. U1`), and skip postcode and
city parts.

[libpostal](https://github.com/openvenues/libpostal) is a
statistical address parser trained on OSM data.

| region | right house number: rules / libpostal |
|---|---|
| Berlin | 93% / 94% |
| Massachusetts | 98% / 99% |
| Switzerland | 99% / 99% |
| Île-de-France | 95% / 96% |
| Lombardia | 91% / 92% |
| Greater London | 95% / 95% |

After the street lookup described below, libpostal was within 3
points of the rules everywhere, except London, where the rules did
13 points better. Both trip over the same kinds of noise in ATP's
text, such as a locker number (`Degewo 1423, Havensteinstraße 30`).
The rules' failures are easy to see and fix. libpostal's are harder
to fix: it took postcode and city into the street
(`w falmouth hwy 02574 west falmouth`), and it returns all text in
lower case.

libpostal's authors report 99.45% accuracy, but on clean addresses
that they generated from OSM data
([part 2](https://medium.com/@albarrentine/statistical-nlp-on-openstreetmap-part-2-80405b988718)).
ATP's lines are messier than that, which explains why it shows no
advantage here.

The cost is the deciding point. The table compares only the
splitting; both approaches also need the street-name index described
below, since neither knows how OSM spells a street.

| | rules + libpostal's word lists | libpostal's parser |
|---|---|---|
| time per address | 0.008 ms (splitting only) | 0.11 ms |
| data files | about 2 MB (the street-related word lists and number words) | 1.9 GB (model and word lists) |
| memory for them | a few MB (about 7 MB for eight languages in the Python prototype) | about 2 GB |
| build | Rust only | a C library; no static build out of the box |

The production pipeline is sized for 8 GB of memory, and its
container has no shared C libraries
([PRODUCTION.md](../PRODUCTION.md),
[SUPPLY_CHAIN_SECURITY.md](../SUPPLY_CHAIN_SECURITY.md)).

## Spelling the street

Splitting `1661 MASS AVE` gives `MASS AVE`, but OSM has
`Massachusetts Avenue`. Only a minority of split streets match OSM
as written:

| region | split street equals OSM |
|---|---:|
| Massachusetts | 26% |
| Brazil Sudeste | 30% |
| Berlin | 56% |
| Lombardia | 55% |
| Île-de-France | 58% |
| Greater London | 76% |
| Switzerland | 84% |

The fix is to look the street up in OSM. We compare the split street
with the names of OSM streets within 300 m, after removing case and
accents and expanding abbreviations. If exactly one street matches,
we write OSM's spelling of it. If none matches, we suggest nothing.

This is just as needed when ATP already gives `addr:street` as a
separate tag (6% of places). Within 300 m, ATP's street is:

| region | places | as OSM writes it | only differs in case | matches one OSM street after normalizing | no match |
|---|---:|---:|---:|---:|---:|
| Switzerland | 9,083 | 97% | 0% | 0% | 3% |
| Berlin | 5,338 | 32% | 0% | 54% | 14% |
| Île-de-France | 227 | 26% | 15% | 20% | 39% |
| Greater London | 351 | 11% | 50% | 4% | 35% |
| Massachusetts | 397 | 9% | 1% | 17% | 73% |

Typical differences are `Berliner Str.` for `Berliner Straße`,
`Harvard Ave` for `Harvard Avenue`, and `RUE DU GENERAL LECLERC` for
`Rue du Général Leclerc`. So every ATP street goes through the same
lookup, whether we split it ourselves or ATP did, and only OSM's
spelling is ever written. The samples outside Switzerland and Berlin
are small; the 73% without a match in Massachusetts is worth a look
in stage 4.

### Where the street names come from

We compared two sources of names: the `addr:street` of nearby OSM
addresses, and the names of nearby `highway=*` ways. The address
lookup leaves out the reference address itself, because in real use
the feature we edit has no address yet.

| region | right, using addresses | right, using highways | using both |
|---|---:|---:|---:|
| Berlin | 87% | 88% | 88% |
| Massachusetts | 88% | 88% | 90% |
| Switzerland | 90% | 89% | 90% |
| Greater London | 79% | 80% | 81% |
| Île-de-France | 69% | 73% | 74% |
| Lombardia | 49% | 53% | 54% |
| Brazil Sudeste | 52% | 53% | 55% |

Highway names alone do as well as addresses, and better where OSM
has few addresses. Using both adds at most 2 points. That matters,
because OSMDiffs drops highways and plain address points when it
reads OSM, and keeping all addresses would mean keeping hundreds of
millions of extra objects. We'll index highway names only.

In 2–8% of cases the lookup found a different street than the
reference. In the examples we read, the reference was usually the
odd one out: a building on another street that happens to have the
same number, a corner building, or OSM disagreeing with itself (the
highway is `Avenida Henrique Terra`, the address says
`Rua Henrique Terra`).

### Abbreviations: libpostal's word lists

libpostal has two halves: a statistical parser, and a rule-based
normalizer that expands abbreviations. The normalizer's data are
plain text files under the MIT licence: per-language word lists
(62 languages, 4 MB) and number words (39 languages, 0.5 MB). Each
line of a word list gives a word and its abbreviations, such as
`alley|aly|ally|alee|al`.

Following the
[first libpostal article](https://medium.com/@albarrentine/statistical-nlp-on-openstreetmap-b9d573e6cc86),
we map each word to the set of its possible full forms (`st` can be
`street` or `saint`). Two names are equal when, word by word, their
sets overlap. Starting from a small hand-made table:

| region | hand-made table | libpostal lists | + number words, Roman numerals, dropping `de`/`of` |
|---|---:|---:|---:|
| Berlin | 87.6% | 87.6% | 87.6% |
| Massachusetts | 88.2% | 88.7% | 89.0% |
| Switzerland | 89.2% | 89.1% | 89.7% |
| Greater London | 80.4% | 81.1% | 81.8% |
| Île-de-France | 72.9% | 74.5% | 76.8% |
| Lombardia | 53.3% | 56.1% | 58.1% |
| Brazil Sudeste | 53.0% | 53.5% | 54.9% |

The lists help where the hand-made table was thin (France, Italy).
Number words fix a few names such as `Rua Treze de Maio` against
`Rua 13 de Maio`. German umlauts need transliterating
(`Kurfuerstendamm` is `Kurfürstendamm`), as libpostal does.
Otherwise Berlin loses 11 addresses. Wrong streets rise by at most
one point.

What's left in Italy and Brazil is mostly ATP leaving out first names
(`Via Curiel` against `Via Eugenio Curiel`) or writing the surname
first (`VIA BONARDI EDOARDO`). No word list fixes that; it needs a
looser match (stage 6 of the plan).

## The street-name index

### How big it would be

Counting distinct pairs of (area of about 1 km², street name) from
highway names: Switzerland has 300,000, Massachusetts 226,000, and
Brazil's Sudeste 1.1 million. Scaled up from these extracts, the
planet would have roughly 50–100 million pairs, or about 1–2 GB on
disk. The pipeline would read it from disk as needed rather than
load it into memory.

The first planet run with the index (release 0.9.7, OSM planet of
2026-11-30) measured:

| | planet |
|---|---:|
| rows, i.e. (cell, name) pairs | 49.6 million |
| distinct names | 11.5 million |
| street-name index on disk | 1.1 GB |
| street nodes kept after thinning | 120 million |
| intermediate files in `prune` (node IDs, coordinates) | 0.96 GB + 1.93 GB |
| time of the extra way pass (`import_osm.streets`) | 9 minutes |
| extra time in `import_osm.prune` | under 1 minute |
| anonymous memory of `import_osm.streets` | 23 MB |

So the index is at the low end of the estimate, and the coverage
filter described below isn't needed.

Reading it from disk is cheap if the lookups come in the same order
as the table. The table is sorted by S2 cell, which follows a Hilbert
curve, and the `conflate` step visits AllThePlaces features in that
same order. So consecutive lookups touch neighbouring parts of the
table, and the operating system's page cache only needs to hold a
small window of it. This is the same reasoning as for
`OsmFeatureIndex`
([TECHNICAL_DESIGN.md](../TECHNICAL_DESIGN.md#why-conflate-doesnt-need-its-own-cache)). `make_edits`, by contrast, decides modifies in order of OSM ID, which
isn't spatial.

### Where the result goes

So the street is looked up in `conflate`, and
the result written to `conflated.parquet`, which `make_edits` reads
anyway. The split address is also useful to anyone else who uses
`conflated.parquet`, so it belongs in the public file. A possible
shape, as a new top-level column:

```text
address          STRUCT, nullable — null unless OSM confirmed the street
  tags           MAP<UTF8, UTF8>, non-null — addr:* tags as OSM would write them
```

A struct, so that more fields can be added later without breaking
the schema, such as a geocoded position of the address. The tags are
a map rather than fixed fields, because the keys differ by country
(Japan uses `addr:neighbourhood` and `addr:block_number`, not
`addr:street`), and because `atp.tags` and `osm.tags` are maps too.
It sits outside `atp`, because `atp.tags` holds what AllThePlaces
published, unchanged, while `address` mixes ATP's text with OSM's
spelling. It doesn't say which OSM street confirmed the spelling;
that could be added later as another nullable field of `address` if debugging
needs it. It's also filled in for `missing_in_osm` rows, so that new
features could get an address too. Adding a nullable column doesn't
break the schema, so it's a minor release
([RELEASING.md](../RELEASING.md)).

### How the index gets built

`import_osm` builds the index alongside `OsmFeatureIndex`. It
already reads the planet file in several passes, so it can add passes
of its own. Today, its first pass (`prune.rs`) drops highways,
because nothing downstream needs them. The street index adds:

1. A pass over the ways. For every `highway=*` way with a `name`, it
   keeps the way's first and last node, and every Nth node in
   between (see below).
2. A pass over the nodes. For each node kept in step 1, it records
   the S2 cell the node lies in.
3. A second pass over the ways. For each named highway, it writes one
   row per (cell, name) pair that the way's kept nodes fall in.

Each row holds:

- the S2 cell, at a level where a cell is about 1 km across
  (level 13);
- the street's `name`, which is what `addr:street` should say;
- the name to match against: `name` itself, a Latin form
  (`name:en`, `name:*-Latn`), so that Serbian `Улица Краља Петра`
  can be found from ATP's `Ulica Kralja Petra`, or a name in one
  language (`name:fr`, `name:de`, ...) where it differs from `name`,
  so that `Rue de Boujean` finds `Rue de Boujean / Bözingenstrasse`
  in Biel/Bienne (see [Bilingual places](#bilingual-places)).

Names go into a string pool, as in `OsmFeatureIndex`, so a row is a
few integers. The rows are sorted by cell. The table keeps names as
OSM spells them, and the matcher normalizes them at query time. That
way, improving the normalizer doesn't need a new index.

A lookup takes the cell of the AllThePlaces feature and its eight
neighbours, which covers at least 1 km around it, and compares the
names found there. Our measurements used 300 m from the nearest
node. A wider radius finds more candidate streets, but a street is
only accepted when exactly one nearby name matches, so mostly it just
costs a little more work.

The expensive part is the nodes. `import_osm` currently keeps the
coordinates of about 290 million nodes. Named highways have many
more, likely a few billion. Two things keep this manageable:

- **Thinning.** The lookup only needs to know which 1 km cells a
  street touches, and taking the neighbouring cells hides small
  gaps. So keeping the first and last node of each way, and every
  Nth node in between, should be enough, and cuts the number of
  nodes roughly 5 to 10 times. Only the cell of a node is kept, not
  its coordinates.
- **Coverage of AllThePlaces, if needed.** Streets far from any
  AllThePlaces feature are never looked up. We counted the length of
  highways within reach of an AllThePlaces feature (its cell of
  about 1 km and the eight around it):

  | region | street length kept |
  |---|---:|
  | Berlin | 100% |
  | Switzerland | 96% |
  | Massachusetts | 90% |
  | Thailand | 74% |
  | Brazil Sudeste | 69% |
  | Bulgaria | 68% |
  | UAE | 66% |
  | Greece | 62% |
  | Serbia | 27% |

  With cells of about 10 km instead, 95–100% would be kept almost
  everywhere, so the cells have to be fine for this to help. Our
  extracts are mostly populated regions, so on the whole planet the
  saving is probably larger. The positions of Chinese spiders aren't
  corrected yet at this point, but their shift is under about
  700 m, which the neighbouring cells cover. The
  [ATP history design](2026-11-30-atp-history.md#where-the-merge-runs)
  merges the AllThePlaces runs in `fetch_inputs`, before `import_osm`,
  so the coverage could be one more output of that merge, without
  splitting AllThePlaces processing. The index then depends on both
  the planet and AllThePlaces, so a cached index must be rebuilt when
  either changes.

Stage 3 builds the index with thinning and measures its disk, memory
and time cost on the planet (see [How big it would be](#how-big-it-would-be)
for the result). The coverage filter is added only if that's still too
much, once the history merge exists.

The index is rebuilt with every run, like `OsmFeatureIndex`, and
isn't published.

## Street furniture

Some features in AllThePlaces are street furniture: post boxes,
parcel lockers, vending machines, standalone ATMs and charging
stations. AllThePlaces usually gives them the address of a nearby
building, or of the shop they stand in. In `addr:*` tags, that would
say the object is at that address. Some OSM mappers, mostly in
Germany, use `object:street`, `object:housenumber` and so on for
this. But taginfo shows that neither is common: only about 1% of
416,000 post boxes have `addr:street`, and `object:street` is rarer
still. Of 106,000 parcel lockers, 9.4% have `addr:street` and 1.0%
have `object:street`. Most of the 169,000 objects with
`object:street` are trees from imports.

We first planned not to suggest address tags for street furniture
at all. Since then, the web app lets mappers review each suggested
tag, so on 2026-12-09 we decided to suggest `object:street` and
`object:housenumber` for street furniture, never `addr:*`. The
street must match a nearby OSM street, as for every address
suggestion. In Germany, where mappers use `object:*`, the pipeline
pre-approves these tags; elsewhere, they show as unapproved, for a
mapper to decide. Unlike `addr:*`, they aren't limited to the
countries that a labelled sample has turned on. The `address` column
of `conflated.parquet` is filled for these features as for any
other.

## Other scripts

In some countries OSM writes street names in a non-Latin script,
while ATP's companies often write them in Latin letters. For
example, ATP has `Kneza Miloša 94` in Belgrade, where the street's
`name` in OSM is `Кнеза Милоша`. To match these, the lookup needs
another way to get from one script to the other. There are two:

- **OSM's own Latin names.** Mappers often add `name:en`, or a Latin
  form such as `name:sr-Latn`, to a street.
- **Transliteration**, converting the OSM name letter by letter, as
  libpostal does with Unicode CLDR's rules. We tried a simple
  transliterator (Python's `unidecode`, similar to Rust's
  `deunicode`).

We measured five countries. For each, we took up to 3,000 random ATP
places with a one-line address, split the Latin-script ones, and
looked the street up among OSM highways within 300 m. As before,
"right" compares against the nearest OSM address with the same house
number, where there is one. OSM extracts: Serbia, Greece and Bulgaria
cut by bounding box from Geofabrik's Europe extract (via the
[GWDG mirror](https://ftp5.gwdg.de/pub/misc/openstreetmap/download.geofabrik.de/));
Thailand and the UAE from the OSMDiffs eval regions.

| country | ATP addresses in Latin letters | nearby streets with a Latin name in OSM | Latin addresses that split | one street found: `name` / + Latin names / + transliteration | right, with Latin names |
|---|---:|---:|---:|---|---:|
| Serbia | 99% | 99% | 69% | 0% / 81% / 81% | 82% (5% another street) |
| Greece | 35% | 35% | 63% | 0% / 24% / 28% | 34% (36% with transliteration) |
| Bulgaria | 28% | 74% | 72% | 0% / 4% / 5% | 11% |
| Thailand | 28% | 71% | (89%) | 0% / 7% / 7% | (5 of 29) |
| UAE | 95% | 88% | 20% | 0% / 4% / 4% | (5 of 10) |

What this shows, country by country:

- **Serbia works as well as Western Europe**, as long as the index
  knows the Latin names. Serbian is written in both scripts, nearly
  every OSM street has `name:sr-Latn`, and with it 82% of addresses
  come out right. Without it, almost none do. Transliteration adds
  nothing here, because `name:sr-Latn` is already there. Serbian
  Cyrillic converts to Latin letter by letter, so transliteration
  would be a reliable fallback where it's missing.
- **Greece is partly there.** Only a third of Greek streets in OSM
  have a Latin name, and companies romanize informally (`MARKOU
  MPOTSARI`, `Messoghion Avenue`), so 24–28% are found. Addresses
  written in Greek do better: 32% are found, and 53% of those with a
  reference are right.
- **Bulgaria needs a better splitter first.** ATP's Bulgarian lines
  often start with the town and district (`VARNA kv. Vinitsa ul.
  Dimitar Solunski 2`). Many addresses name a housing block instead of
  a street (`ж.к. Дружба 2, бл. 210`). Cutting at the street-type word
  (`ul.`, `bul.`, `ул.`, `бул.`) would fix the first problem. The
  block addresses have no street, much like Japan.
- **Thailand and the UAE mostly don't have street addresses** in the
  sense the splitter expects. Thai addresses use village numbers and
  lanes (`75 Moo 4, Bang Pa In`, `108/28 M.5`), and the UAE uses
  landmarks and districts (`Jumeirah Beach Road, Umm Suqeim 1`). The
  "split" figure for Thailand counts lines like `Moo 4`, which aren't
  streets. Where a real street is named, Latin names do find it:
  `69 SUKHUMVIT RD.` matches `ถนนสุขุมวิท` through its `name:en`.

### What this means for the design

- **The street-name index stores each street's Latin names too**
  (`name:en`, `name:*-Latn`, and possibly `int_name`). Each one points
  back to the street's `name`, which is what we write into
  `addr:street`, because OSM wants that in the local script. This
  makes the index somewhat bigger, but it's what makes Serbia work, so
  it's part of stage 3.
- **Transliteration stays out for now.** It only helped in Greece, by
  4 points. Serbian Cyrillic to Latin is a simple table of 30
  letters; that one we can add as a fallback without a library.
- **Per-country splitting rules** come with each new country. For
  Bulgaria, cut at the street-type word and skip block addresses.

### Plan for these countries

- **Serbia:** include it in stage 4, once the index has Latin names.
  Write `addr:street` in Cyrillic only, as Serbian mappers do.
- **Greece:** later. Add libpostal's Greek word list and a Greek
  romanization (ELOT 743) as a fallback, and measure again.
- **Bulgaria:** later. Add the Bulgarian splitting rules first, then
  measure again.
- **Thailand, the UAE, and other countries without street addresses:**
  no address edits. Their addresses would need a different model, as
  Japan's do.

### Bilingual places

In bilingual towns, such as Biel/Bienne in Switzerland, a street's
`name` holds both languages, and `name:fr` and `name:de` hold one
each. ATP gives only one of them: `Rue de Boujean 88`. Of the 7,376
OSM addresses in Biel/Bienne, all have `addr:street`, and it's the
street's full `name`: `Rue de Boujean / Bözingenstrasse`, or just
`Mettstrasse` for some streets. Many add the languages separately:
2,890 have both `addr:street:fr` and `addr:street:de`, and 3,514
have `addr:street:fr` only.

So the general rule already gives the right `addr:street`: ATP's
`Rue de Boujean` matches the street's `name:fr`, and we write the
street's `name`. Whether to also add `addr:street:<lang>` depends on
the place. Worldwide, `addr:street:it` (106,000) and `addr:street:de`
(105,000) are common, from South Tyrol and Switzerland, but
`addr:street:nl` has only 2,100 uses, so Brussels mostly doesn't
do it, although its street names are bilingual too.

Serbia looks similar at first, because streets have `name` in
Cyrillic and `name:sr-Latn` in Latin. But of 2.9 million Serbian
addresses, 9 have `addr:street:sr-Latn`. Serbian mappers write
`addr:street` in Cyrillic and nothing else, so we do the same, even
when ATP gives the Latin form.

The plan: always write the street's `name` as `addr:street`. Add
`addr:street:<lang>`, taken from the street's `name:<lang>`, only in
places on a short list where most existing addresses do so (to start
with, Biel/Bienne and South Tyrol), and check that list against OSM
before adding to it.

## Street corners

Some addresses name a corner instead of a house number: `Cnr Logan &
Charles De Gaulle Crescent` (South Africa), `BELGRANO ESQ. SARMIENTO`
(Argentina), `45 Polaris cor. Badajos St.` (Philippines),
`99 Smithe Street @ Beatty` (Canada). About 40,000 of ATP's 5.1
million one-line addresses (0.8%) look like this. Most are in South
Africa and Australia (`Cnr`), Latin America and Spain (`esquina`,
`esq.`), and the Philippines (`cor.`).

OSM has `addr:street:corner` for the second street, but it's rare:
4,400 uses worldwide, mostly in the Philippines, and only about a
fifth of them with a house number.

The plan: the splitter recognizes these forms, so that it doesn't
take the second street for the first, or a street for a house
number. For now we suggest nothing for them. Later, in places where
mappers use `addr:street:corner`, we could suggest it when both
street names match OSM streets close to the feature.

Corner addresses now give `addr:street:corner` when OSM has both
streets near the feature; see "Street corners" in
[2026-12-11-address-formats.md](2026-12-11-address-formats.md).

## Japan

Japanese addresses mostly name blocks, not streets. OSM tags them
with `addr:province`, `addr:city`, `addr:quarter` and
`addr:neighbourhood` for the area, and `addr:block_number` and
`addr:housenumber` for the numbers
([JA:Key:addr:*](https://wiki.openstreetmap.org/wiki/JA:Key:addr:*),
[JA:住所](https://wiki.openstreetmap.org/wiki/JA:%E4%BD%8F%E6%89%80)).
ATP's brand spiders have 891,000 places in Japan, 83% of them with only a one-line address.

Neither the rules nor libpostal can split these. libpostal cuts
`神奈川県相模原市` (Sagamihara, Kanagawa) into `神奈川県相模` and
`原市`.

There are two numbering systems. In towns with 住居表示 (residence
numbering), `一丁目5番3号` means district 1, block 5, house 3. In
other towns, numbers are 地番 (land-lot numbers): `123番地4` means
lot 123, sub-lot 4. A short form like `2-24-3` can be either. Telling
them apart needs to know which system each town uses.

### How jp-address2osm does it

[jp-address2osm](https://github.com/nyampire/jp-address2osm) is a
web service around
[nja-osm-tags](https://github.com/nyampire/nja-osm-tags), which uses
Geolonia's
[normalize-japanese-addresses](https://github.com/geolonia/normalize-japanese-addresses).
It looks the address up in the government's Address Base Registry
(ABR): first the prefecture and city, then the district, then the
numbers. If the numbers are in the registry's 住居表示 table, it
outputs the block and house number. If they're in the 地番 table, it
outputs only the district, because of the 地番 data's licence (see
the table below). That was 43% of its test sample.

| dataset | publisher | licence |
|---|---|---|
| [ABR](https://www.digital.go.jp/policies/base_registry_address): districts and 住居表示 tables | Digital Agency | [公共データ利用規約 1.0](https://www.digital.go.jp/resources/open_data/public_data_license_v1.0) (PDL 1.0), an attribution licence |
| [位置参照情報](https://nlftp.mlit.go.jp/isj/), for districts missing from ABR | Ministry of Land (MLIT) | PDL 1.0 |
| ABR 地番 tables | Digital Agency, from Ministry of Justice land maps | [separate terms](https://www.digital.go.jp/policies/base_registry_address_tos) with a public-order clause, which nja-osm-tags considers incompatible with OSM |

The built data is about 5.2 GB and takes about 4.5 hours to build.
PDL 1.0 is meant to be compatible with CC BY 4.0. We found no ruling
by the OSMF Licensing Working Group on PDL 1.0 or the ABR, and OSM
usually needs an explicit permission for CC BY 4.0 sources.

### Plan for Japan

1. **Phase 1, without outside data.** Split the text in Rust. Confirm
   the district name against nearby OSM `place=neighbourhood` and
   `place=quarter` names and `addr:neighbourhood`/`addr:quarter`
   values, as we do for streets. Emit numbers only for the explicit
   `N丁目N番N号` form, which is always 住居表示. Short forms like
   `1-9-1` get no numbers. Before building it, measure how many
   Japanese ATP addresses use the explicit form, and how often a
   nearby OSM district name matches.
2. **Ask the OSMF Licensing Working Group.** This can start now, in
   parallel with phase 1. Ask whether data under PDL 1.0 (ABR and
   位置参照情報) may be used for OSM edits, and if not, what kind of
   permission would be needed. Ask the same about the 地番 tables'
   terms of use, to confirm they are out of bounds. A search of the
   talk-ja mailing list found the question raised for 位置参照情報 in
   2012, but no answer.
3. **Seek a waiver from the Digital Agency**, if the Working Group
   says one is needed. This would need someone in Japan to make the
   request and follow it up, ideally with the OSM Japan community. It
   may well not succeed, but it's worth trying.
4. **Phase 2, once the licence is cleared.** Use ABR's tables to tell
   住居表示 from 地番 towns, so that short forms can be split too.
   Use the 地番 tables only if they are cleared as well.

## Monitoring

We need to know how well this works on every run, by country and by
spider, not just in a one-off evaluation. Three measures, all cheap:

- **Agreement with OSM.** Many matched OSM features already have
  `addr:street` and `addr:housenumber`. For these, `conflate`
  computes the `address` column anyway, and compares it with OSM's
  tags: same address, different street, different house number, or
  no address found. This is a ground truth that comes free with
  every run, in every country. Like the measurements in this note, it
  leans towards places that are easy to match, so it shows how well
  we split and spell rather than how often ATP is wrong.
- **The funnel.** Of the ATP places with an address: how many split,
  how many found exactly one nearby street, how many found several
  or none, and how many became a suggestion. A drop at one step
  points at what to fix: the splitter, the normalizer, or the index.
- **By spider.** A spider whose agreement is much lower than others
  in its country usually has its own address format, such as a mall
  name before the street. These are worth a look one by one, and
  sometimes a fix in AllThePlaces.

These counts go into `spider-stats.parquet`, next to the per-spider
tag counts it already has, so the dashboard can show them by spider
and by country. The run log gets one line with the overall figures,
so that a sudden drop is easy to spot. Before turning suggestions on
in a new country, its agreement with OSM should be high enough,
perhaps 90%, and the eval regions
([2026-11-06-eval-regions.md](2026-11-06-eval-regions.md)) show
whether a code change made things better or worse.

### First measurements

With the `address` column (stage 4), on the ATP run
`2026-11-28-13-32-35` and the eval extracts. "Found" is the share of
ATP features matched to an OSM feature, whose address text gave
exactly one nearby street. "Agrees" compares the `address` column
with the matched OSM feature's own `addr:street` and
`addr:housenumber`, where it has both:

| region | found | compared | agrees | other street | other number |
|---|---:|---:|---:|---:|---:|
| Switzerland | 88% | 7,040 | 90% | 4% | 7% |
| Berlin | 92% | 3,613 | 84% | 2% | 13% |
| Massachusetts | 91% | 7,276 | 89% | 4% | 8% |
| Brazil Sudeste | 57% | 1,554 | 75% | 13% | 12% |

Most disagreements we read are real differences rather than errors:
a shop in a corner building that OSM gives the address of the other
street, a range (`28-36`) where OSM lists the numbers
(`28;30;32;34;36`) or only one of them, or OSM's own spelling of the
street differing between the street and its addresses
(`Avenida Antônio Frederico Ozanam` and `Ozanan`). In Brazil, many
addresses aren't found because there's no number (`S/N`, or a bike
station `em frente ao número 50`), the street type is missing
(`OLEGARIO MACIEL 32`), or a number is written in digits where OSM
writes words (`Rua 15 de Novembro` against `Rua Quinze de
Novembro`). Switching the house-number evidence of `conflate` to the
splitter of stage 1 changed no match in Switzerland, and made two more
pairs agree on `addr:street` and `addr:housenumber`.

### Checking suggestions against OSM's own addresses

`make_edits` would suggest an address for a matched OSM feature with
no address tags (or `object:*` tags on street furniture). To see how often such
a suggestion would be right, we compared each with the addresses
that OSM already has around the feature: the building the feature
stands in, and address points and buildings within 50 m. For houses
with several numbers (`28;30` or `28-36`), any one of them counts.

| region | would suggest | building has it | building has another | nearby has it | nearby has another (within 15 m) | no address nearby |
|---|---:|---:|---:|---:|---:|---:|
| Switzerland | 4,975 | 2,130 | 312 | 1,880 | 178 | 475 |
| Berlin | 817 | 203 | 36 | 475 | 25 | 78 |
| Massachusetts | 1,548 | 648 | 180 | 308 | 33 | 379 |
| Brazil Sudeste | 1,234 | 70 | 20 | 60 | 34 | 1,050 |

Where OSM can tell, the suggestion agrees with it 89% of the time in
Switzerland, 92% in Berlin and 82% in Massachusetts. Most of the
rest aren't wrong: a building that spans several numbers, where OSM
has another of them (`Romanshornerstrasse 115` in a building tagged
`113`), or a shop on a corner whose building OSM gives the other
street. Few are clearly wrong, such as `Vi 335` against `Stradun 335`
in the Engadin. In Brazil, OSM has too few addresses to tell.

Half of the suggestions in Switzerland and Massachusetts are for a
feature inside a building that already has an address. As planned,
these should get nothing, since the address is already in OSM. But
`import_osm` drops buildings that are nothing else, so `make_edits`
can't see them yet. That check comes before any country is turned
on. The labelled lists are in the project files
(`address-splitting/labels/`).

### First planet run

Release v0.9.8 ran stage 4 on the whole planet for the first time
(production run of 2026-12-10, planet of 2026-11-30). The run log's
line `conflate.address: street lookups` counts every ATP feature
with a point, 5,692,914 of them, not only those matched to an OSM
feature:

| outcome | features | of those with an address |
|---|---:|---:|
| no address | 476,106 | |
| found: exactly one nearby street | 2,765,329 | 53.0% |
| unsplit: no street and house number | 1,551,279 | 29.7% |
| no nearby street of that name | 857,612 | 16.4% |
| street corner | 27,540 | 0.5% |
| ambiguous: several streets | 15,048 | 0.3% |

Where the matched OSM feature has its own street and house number,
the `address` column agrees with it for 627,829 of 713,204 features
(88.0%); the street differs for 4.9%, the house number for 7.0%. That
is in line with the eval regions above.

"Found" is lower here than in the table above, because this counts
all ATP features, also those that match nothing in OSM. The large
unsplit share needs a look by spider, which the log doesn't give;
spiders of trees and street lights, whose addresses name only a
street, may be much of it. Japan isn't split yet ([Japan](#japan)).

Which addresses don't split, and the rules for formats of single
countries, such as Turkey's `Mah. … Cad. No:12`, are in
[2026-12-11-address-formats.md](2026-12-11-address-formats.md).

### Memory: the street-name cache

The same run doubled the peak heap of `conflate`, from 1.1–1.2 GiB in
v0.9.7 to 2.3 GiB. The cause was a cache in `conflate::address`:
every thread keeps the `street_key` of the street names it looked
up, since cutting a name into words and their full forms is costly,
and each lookup compares every name in a cell and its 8 neighbours.
The cache held up to 200,000 names per thread, and a cut name takes
about 0.7–1 KB of heap, so six threads held about 1.2 GiB. In the
log, heap reached 1.1 GiB within 90 seconds of matching (v0.9.7: 0.2
GiB), and 1.49 GiB was still held at the end of `conflate` (0.17
GiB).

`conflate` works in spatial order, so a much smaller cache does as
well. Measured with 4 threads; each cell gives the hit rate of the
lookups and the time of the whole `conflate` step:

| names cached | Brazil Sudeste | Berlin | Massachusetts | Switzerland |
|---:|---|---|---|---|
| 200,000 | 89.6%, 11.5 s | 98.6%, 61.3 s | 97.8%, 244 s | 97.6%, 36 s |
| 20,000 | 87.7%, 12.1 s | 98.6%, 61.2 s | 97.3%, 245 s | 97.2%, 36 s |
| 5,000 | 85.5%, 12.0 s | 98.2%, 61.6 s | 96.2%, 243 s | 96.8%, 37 s |
| 2,000 | 83.0%, 11.9 s | 97.8%, 60.7 s | 95.3%, 232 s | |
| 1,000 | 78.2%, 12.4 s | 97.2%, 61.1 s | 93.8%, 226 s | |
| 500 | 57.0%, 16.2 s | 95.3%, 60.2 s | | |
| 100 | 6.9%, 23.2 s | 12.3%, 67.8 s | | |
| none | 0%, 22.9 s | 0%, 68.2 s | | 0%, 63 s |

Brazil Sudeste, with São Paulo, is the densest of these regions:
there, the hit rate collapses below about 1,000 names, and the
street lookups then take twice as long. So the cache now holds
5,000 names per thread, about 3.5 MB.

## Plan

The stages, tracked in
[#1158](https://github.com/brawer/osmdiffs/issues/1158):

1. **Splitter.** A Rust function in
   [`matchers/address.rs`](../../src/matchers/address.rs) that splits
   a one-line address into street and house number. It builds on
   `split_house_number` in
   [`pipeline/conflate/evidence.rs`](../../src/pipeline/conflate/evidence.rs).
   Recognize street corners (`Cnr A & B`, `A esq. B`, `A cor. B`,
   `A @ B`) and suggest nothing for them, as described in
   [Street corners](#street-corners).
2. **Street-name normalizer.** Include libpostal's street-related
   word lists and number words (with attribution), and match names
   word by word as above. This replaces or absorbs the abbreviations
   from [#982](https://github.com/brawer/osmdiffs/issues/982).
   Also fold Latin letters to ASCII with CLDR's Latin-ASCII rules, or
   a crate like [deunicode](https://crates.io/crates/deunicode).
   Removing accents through Unicode decomposition leaves `ł`, `ø`,
   `đ`, `æ` and `ß` as they are, so `Łódzka` wouldn't match
   `Lodzka`.
3. **Street-name index.** While reading OSM, keep the names of
   `highway=*` ways, their Latin names (`name:en`, `name:*-Latn`) and
   their names in single languages (`name:fr`, `name:de`, ...), in a
   sorted on-disk table, keyed by
   [S2 cell](https://s2geometry.io/devguide/s2cell_hierarchy) (a
   square of the map about 1 km across). Thin out each street's
   nodes, and measure the cost on the planet, as described in
   [How the index gets built](#how-the-index-gets-built). Restrict it
   to the areas AllThePlaces covers only if that's needed.
4. **Address suggestions.** Look the street up in `conflate`, which
   works in spatial order, and write the result to the new `address`
   column of `conflated.parquet`. Do this for every ATP street,
   including those ATP already gives as `addr:street`. Then, in
   `make_edits`, for a matched OSM feature without
   `addr:housenumber`, suggest `addr:street` and `addr:housenumber`
   when exactly one nearby street matches:
   - `addr:street` is always the street's `name` in OSM. Add
     `addr:street:<lang>` only in places where mappers do so
     ([Bilingual places](#bilingual-places)).
   - Never pre-approve a change to an existing address. Since the
     web app lets mappers decide each tag, a value that differs from
     OSM's, or a tag on a feature that already has some address, is
     suggested unapproved (decided 2026-12-09). Suggest nothing if the building
     around the feature already has the address, because mappers
     often put a shop's address on its building.
   - On street furniture, suggest `object:*` instead of `addr:*`,
     pre-approved only in Germany ([Street furniture](#street-furniture)).
   - Leave out units and floors (`Ste 100`) for now.
   - Leave out `addr:postcode` and `addr:city` at first. ATP's city
     isn't always what OSM uses for `addr:city` (a post town in the
     UK, a municipality elsewhere). First measure, on matches where
     OSM has these tags, how often ATP agrees, and add them per
     country where it does.
   - Add the counts described in [Monitoring](#monitoring) to
     `spider-stats.parquet` and the run log.
   - Check precision on a labelled sample before turning it on, and
     turn it on country by country, where agreement with OSM is
     high enough.
5. **More countries:** Greece and Bulgaria, as described in
   [Other scripts](#other-scripts). Serbia comes with stage 4.
6. **Looser matching** for Italy and Brazil: accept a street when
   every ATP word appears in exactly one nearby OSM street name.
7. **Japan, phase 1**, as above.
8. **Japan, licence:** ask the Licensing Working Group, and if
   needed, seek a waiver from the Digital Agency.
9. **Japan, phase 2**, once the licence is cleared.
10. **Postponed countries:** look again at the countries left out so
    far, such as Thailand, the UAE, India, Turkey, Russia, China and
    Korea, whose addresses are mostly free text or don't name a
    street. Each needs its own look at how its addresses work, and
    possibly a different model, as Japan does.

## Data and scripts

The measurements used the ATP run `2026-11-28-13-32-35` and the
OSMDiffs eval extracts. Île-de-France, Lombardia and Greater London
came from the regional extracts that OpenStreetMap France publishes
at [download.openstreetmap.fr/extracts](https://download.openstreetmap.fr/extracts/).
These are OSM France's own extracts, not a copy of Geofabrik's. The measurements were done with
throwaway Python scripts, which aren't checked in: a splitter of
about 100 lines, ctypes bindings to libpostal (its master branch of 2025-12-06, data v1.0.0), a normalizer
reading libpostal's word lists, and the comparisons.
