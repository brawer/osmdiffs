# Address formats by country

[2026-12-08-address-splitting.md](2026-12-08-address-splitting.md)
describes how OSMDiffs splits the one-line addresses of AllThePlaces
into `addr:street` and `addr:housenumber`. Its rules are general, and
some countries write their addresses in a way that they miss. This
note collects the formats that need rules of their own, one country
or language at a time, with an evaluation for each.

## Which addresses don't split

In the first planet run with address splitting (release v0.9.8, ATP
run `2026-11-28-13-32-35`), 1.55 million of the 5.22 million ATP
addresses split into nothing. We ran the splitter again over the
published `conflated.parquet` and sorted the unsplit lines into
classes by pattern:

| class | lines | share | where |
|---|---:|---:|---|
| Chinese, Japanese, Korean or Thai script | 616,405 | 39.7% | Japan (503k), Korea, Thailand, China, Taiwan |
| no digit at all, mostly a bare street or place name | 423,334 | 27.3% | France, Great Britain, India, Italy, Germany |
| postcode only | 120,136 | 7.7% | `royal_mail_gb` post boxes |
| other | 106,552 | 6.9% | |
| Cyrillic, with a number | 85,880 | 5.5% | Russia, Ukraine, Bulgaria |
| shop, unit or mall | 65,503 | 4.2% | Great Britain, South Africa, India |
| road and kilometre | 51,467 | 3.3% | Italy, Spain, Great Britain, USA |
| Turkish `No:` | 42,625 | 2.7% | Turkey |
| two streets | 21,146 | 1.4% | India, Turkey, USA |
| `S/N` (no number) | 18,496 | 1.2% | Spain, Portugal, Mexico, Brazil |

The first three classes, three quarters of all, can't give a street
and house number as written: Japan needs its own approach (see
"Japan" in the address-splitting note), and the others have no
house number. The script, the counts and the unsplit lines are in
the project files, under `address-splitting/unsplit/`.

## Turkey

### The format

Turkish addresses name the neighbourhood (*mahalle*) first, then the
street with its type, then the house number after `No:`, and often
the district and province:

```
Kiremitli Mah. Atatürk Cad. No:12-D
SABUNİ MAHALLESİ SARAÇLAR CADDE No: 17 MERKEZ EDİRNE
Halkapınar Mahallesi Pakistan Bulvarı No:19/11A Konak/İzmir
Kazım Dirik-Turan Mh. 2. SokakN:93
```

This is also the format of the postal service's
[handbook](https://postakodu.ptt.gov.tr/Dosyalar/adres.pdf), which
the [OSM wiki](https://wiki.openstreetmap.org/wiki/Addresses#Turkey)
quotes: `İbrahim Paşa Yokuşu No: 13/A` becomes `addr:street=İbrahim
Paşa Yokuşu` and `addr:housenumber=13/A`, keeping the slash. The wiki
also says that street names with a slash, such as `1/1. Sokak`, are
streets of their own.

The general rules got these lines wrong in two ways. Most didn't
split, because the number after `No:` follows a neighbourhood and a
street, which the rules don't expect. Those that did split mostly
took the neighbourhood into the street (`Kardelen Mah. Baskent
Bulvari No:`), or took a neighbourhood named after a date, such as
`19 Mayıs Mahallesi` or `30 Ağustos Mh.`, for a house number `19`.

### The rule

`src/matchers/address/turkish.rs` handles these lines before the
general rules:

- A street ends in one of the Turkish street types, also abbreviated:
  `Caddesi`, `Cadde`, `Cad.`, `Cd.`, `Sokak`, `Sokağı`, `Sok.`,
  `Sk.`, `Bulvarı`, `Bulv.`, `Blv.`, `Yolu`, `Karayolu`, `Meydanı`,
  `Şosesi`. Letters compare without case and Turkish accents, so
  `CADDESİ` and `Caddesi` are alike.
- The house number follows the street type, after `No:`, `No.`,
  `No`, `N:`, `N O:` or `B.No:`, also stuck to the type
  (`SokakN:93`, `Cd.N:5`). It keeps its slashes and dashes: `12-D`,
  `16/A`, `22/J-K-L`, `19/11A`. A repeated sign (`No:2N:2`) is cut
  off.
- The street starts after the last neighbourhood or village word
  (`Mahallesi`, `Mah.`, `Mh.`, `Beldesi`, `Köyü`, `Mevkii`) and any
  note in brackets after it, or else after the last comma. A slash
  never starts a street, so `1202/6 Sokak` stays whole.
- Without a `No:` sign, a number right after the street counts only
  if no sign comes later (`Atatürk Cad. 17 Burda AVM No: 207` is a
  mall, not number 17), and only if it isn't a five-digit postcode or
  a kilometre (`Bakı-Quba yolu 30-cu kilometr`, in Azerbaijan).
- The rule only applies to lines with a neighbourhood word, an
  unabbreviated Turkish street type or a `No:` sign. Abbreviations
  alone aren't enough, since `CD 673` is a departmental road in
  France and `Bl. 15` a block of flats in Romania.

### How we measured

- **All Turkish lines.** The 65,974 ATP features with
  `addr:country=TR` whose address needs splitting (they don't give
  both `addr:street` and `addr:housenumber`), from the published
  `conflated.parquet` of release 2026-12-09. To see whether a split
  street is a real street, we compared it with the names of all
  named highways in Turkey in OSM, after folding case and accents
  and expanding the street types (`Cad.` → `caddesi`). This doesn't
  check that the street is nearby, so it is an upper bound.
- **A Turkey run.** The pipeline on the Turkey extract of
  openstreetmap.fr (fetched 2026-12-11) and the ATP features in or
  near Turkey, comparing the `conflate.address: street lookups` line
  of the run log, which looks for the street among the OSM streets
  near the feature.
- **libpostal**, built from commit
  [`25099c5`](https://github.com/openvenues/libpostal/commit/25099c506612b34b23b1bfe286ca6321fcf06f35)
  of 2025-12-06 with its v1.0.0 model, on the same lines, with the
  country set to `tr`. We took its first `road` and
  `house_number`.

### Results

| | split | street exists in OSM (Turkey) |
|---|---:|---:|
| general rules (before) | 8,290 | 568 |
| Turkish rule (after) | 47,536 | 34,706 |
| libpostal | 46,335 | 10,228 |

In the Turkey run, the number of ATP features whose street was found
near them went from 365 to 15,662. Of the 994 found addresses whose
matched OSM feature has its own street and house number, 80% name the
same street, 66% the same street and the same number before any
letter or slash, and 41% the very same house number. The house
numbers differ mostly in their form: ATP writes `9/A` where OSM has
`9A` or `9`, and the other way around. OSM itself has both, with
193,000 plain numbers, 21,000 like `9/A` and 14,000 like `9A` among
the 262,000 house numbers in Turkey. Since a different house number
is never pre-approved, a mapper decides each one.

libpostal splits as many lines, but mostly keeps the neighbourhood
in the road (`sabuni mahallesi çilingirler caddesi`) and the sign in
the house number (`no 4/1`), so its roads rarely name an OSM street.
Its parser wasn't trained on many Turkish addresses.

Outside Turkey, 34 lines changed, all of them Turkish addresses: 29
in Northern Cyprus (`Bedrettin Demirel Caddesi No:31 Girne`), and a
few Turkish shops that ATP places in another country. No line in
another format changed.

### Neighbourhoods

A Turkish address names its neighbourhood (*mahalle*) before the
street: `Kiremitli Mah. Atatürk Cad. No:12`. When the street of such
an address is found, the `address` column also gets
`addr:neighbourhood`, spelled as OSM spells that neighbourhood
nearby. The OSM key is `addr:neighbourhood`, in British spelling.

The name is the text before the first `Mahallesi`, `Mah.` or `Mh.`
of the line, back to a comma, slash or bracket. `import_osm` builds a
second index next to the street names, of the neighbourhood names that
OSM uses within about 1 km: the `addr:neighbourhood` of nodes and
ways, and the `name` of `place=neighbourhood`, `quarter` and `suburb`
nodes. Names compare after folding case and Turkish letters, without
`Mahallesi`, `Mah.` or `Mh.`, and without spaces, so `KAZIM DİRİK
MAH.`, `Kazım Dirik Mahallesi` and `Kazımdirik` are one name.

OSM spells one neighbourhood in several ways, so we pick one. A name
in mixed case beats one in capitals alone or in small letters alone.
Then the name with the most Turkish letters wins, so `Kemalpaşa`
beats `Kemalpasa`. Then the spelling used in the most cells wins.
The output is that name with `Mahallesi`, which is how 6,065 of the
38,205 rows of the Turkey index end, against 3,195 for `Mah.`. A
name that OSM has only in capitals is put in title case by Turkish
rules (`IŞIKLAR` → `Işıklar`). There are two exceptions. A name
whose winning spelling ends in `Mahalle` keeps it, because OSM mostly
spells *Yeni Mahalle* that way, 112 times against 45 for `Yeni
Mahallesi`. And some OSM names carry `i̇`, an `i` with a combining
dot, left by lowercasing `İ` outside Turkish; we drop the dot.

Turkey's neighbourhoods are also `admin_level=8` boundary relations
in OSM, 13,868 of them named. We don't read them yet: the 222,000
features with `addr:neighbourhood` and the place nodes already give
the results below.

In the Turkey run, 13,939 of the 15,662 found addresses name a
neighbourhood. OSM knows 12,914 of them (93%) near the feature. Where
the matched OSM feature has its own `addr:neighbourhood`, 745 have the
same name and 70 another one (91% agree). Among the 70 are OSM
features with a whole address in `addr:neighbourhood`, and features
that ATP and OSM put in different neighbourhoods, such as `Şeyhli`
and `Kurtköy` in Pendik.

How the 12,914 names compare with what ATP wrote:

| change | addresses | share |
|---|---:|---:|
| `Mah.` or `Mh.` expanded to `Mahallesi` | 9,051 | 70.1% |
| case fixed (`EGE MAH` → `Ege Mahallesi`) | 2,176 | 16.8% |
| Turkish letters restored (`Goztepe` → `Göztepe`) | 1,006 | 7.8% |
| spaces as in OSM (`Turgutreis` → `Turgut Reis`) | 612 | 4.7% |
| unchanged | 2,875 | 22.3% |

One address can have several changes. In 54 addresses, OSM also
differs in punctuation (`Kuvai Milliye` → `Kuva-i Milliye`,
`8.Kasım` → `8 Kasım`). Some of OSM's spellings are doubtful, such as
`Or-An` for Ankara's Oran. Since the column only proposes tags, a
mapper sees them first.

The other 1,025 neighbourhoods aren't in OSM nearby, or the name
before `Mah.` holds more than the neighbourhood (`Görükle Beldesi
Sakarya Mahallesi`). The boundary relations could fill the first
gap.

### Not yet handled

- Abbreviations not in the list, such as `Bul.` (`SULTAN ALPASLAN
  BUL. NO.96A`), and words broken by a space (`C AD.`, `SOK AK`).
- Lines without a house number (`Cumhuriyet Mh. Karlıdere Cd.`),
  which are most of the 18,433 Turkish lines that still don't split.
- Neighbourhoods that OSM knows only as a boundary relation, and
  names after a town (`Görükle Beldesi Sakarya Mahallesi`). The
  postal service publishes
  [a list of neighbourhoods with their postcodes](https://postakodu.ptt.gov.tr/Dosyalar/pk_list.zip),
  but we found no licence for it, so we don't vendor it.
