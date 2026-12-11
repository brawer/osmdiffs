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

### Not yet handled

- Abbreviations not in the list, such as `Bul.` (`SULTAN ALPASLAN
  BUL. NO.96A`), and words broken by a space (`C AD.`, `SOK AK`).
- Lines without a house number (`Cumhuriyet Mh. Karlıdere Cd.`),
  which are most of the 18,433 Turkish lines that still don't split.
- Neighbourhood names. The postal service publishes
  [a list of neighbourhoods with their postcodes](https://postakodu.ptt.gov.tr/Dosyalar/pk_list.zip),
  but we found no licence for it, so we don't vendor it. We don't
  need it either, since ATP marks the neighbourhood with `Mah.` or
  `Mahallesi`. If we ever do, OSM has about 24,000
  `place=neighbourhood`, `quarter` or `suburb` features and 17,000
  `admin_level=8` boundaries in Turkey, from which the pipeline
  could build a list, as it does for street names.
