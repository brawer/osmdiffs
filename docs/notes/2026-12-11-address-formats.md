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

The v0.9.9 run of 2026-12-14 used the same ATP run as v0.9.8 (with
the planet of 2026-12-07). Its `conflate.address: street lookups`
line counts 1,393,261 unsplit lines, against 1,551,279 in v0.9.8,
and 2,929,700 addresses with a street found, against 2,765,329.

### Measured on the planet (v0.10.3)

v0.10.3 brought the rules for most of the countries below. Its
release (2026-12-30, planet 2026-12-28) used the same AllThePlaces
run as v0.10.2 (2026-12-26), so the differences between the two
releases' `conflated.parquet` are the code, plus one week of
OpenStreetMap. `conflate.address: street lookups` found 3,792,865
addresses, against 3,639,539, and left 1,161,621 lines unsplit,
against 1,241,108. The conflate step took 44 minutes, against 46.

Shares are of the rows with a one-line address
(`atp.address_line`), by `address.context.country`: a street
(`addr:street` or `addr:place`), a house number, and the whole line
understood (`unparsed` empty).

| country | lines | street | house number | whole line |
|---|---:|---:|---:|---:|
| Poland | 105,885 | 63.6 → 91.0% | 63.5 → 90.9% | 62.6 → 89.3% |
| India | 100,782 | 1.3 → 13.2% | 1.3 → 2.4% | 0.5 → 1.7% |
| Australia | 75,791 | 78.1 → 89.5% | 72.1 → 78.9% | 61.9 → 66.7% |
| Brazil | 51,730 | 74.9 → 79.1% | 66.4 → 70.1% | 62.7 → 67.4% |
| Netherlands | 47,035 | 89.7 → 93.0% | 89.7 → 93.0% | 89.0 → 91.9% |
| Korea | 43,515 | 2.7 → 86.8% | 2.7 → 86.8% | 2.2 → 45.4% |
| Sweden | 36,749 | 76.4 → 79.2% | 76.4 → 77.1% | 75.3 → 77.9% |
| China | 32,124 | 2.3 → 36.2% | 2.2 → 36.2% | 1.6 → 8.0% |
| Belgium | 30,056 | 81.3 → 85.4% | 81.2 → 85.3% | 80.0 → 83.3% |
| Portugal | 25,892 | 68.5 → 71.8% | 43.4 → 45.1% | 49.0 → 52.6% |
| Norway | 25,571 | 87.2 → 92.6% | 87.1 → 91.4% | 85.1 → 90.4% |
| Romania | 20,766 | 60.5 → 75.7% | 58.9 → 69.8% | 45.4 → 54.8% |
| Hungary | 16,600 | 62.1 → 88.9% | 61.1 → 82.4% | 56.8 → 82.3% |
| Denmark | 14,667 | 91.9 → 94.1% | 91.9 → 94.1% | 87.5 → 92.4% |
| Greece | 13,748 | 54.6 → 60.0% | 52.5 → 53.5% | 51.6 → 53.1% |
| Ireland | 11,800 | 11.0 → 54.5% | 11.0 → 11.8% | 6.9 → 29.7% |
| Indonesia | 10,848 | 17.0 → 41.8% | 15.5 → 26.1% | 9.8 → 19.8% |
| Malaysia | 9,735 | 13.9 → 41.7% | 13.5 → 20.8% | 8.4 → 13.6% |
| Colombia | 4,766 | 4.6 → 58.6% | 3.6 → 57.6% | 3.4 → 44.7% |
| Israel | 4,436 | 22.0 → 60.8% | 21.5 → 59.8% | 20.2 → 52.4% |
| Iran | 3,728 | 0.1 → 48.5% | 0.1 → 3.5% | 0.1 → 3.7% |
| Latvia | 3,044 | 85.4 → 90.2% | 85.4 → 90.2% | 62.8 → 87.1% |
| Singapore | 2,697 | 75.8 → 87.8% | 75.7 → 82.9% | 37.6 → 40.4% |
| Luxembourg | 2,653 | 46.0 → 47.2% | 45.3 → 46.5% | 43.7 → 45.0% |
| Georgia | 2,062 | 17.9 → 60.2% | 17.9 → 52.2% | 15.6 → 56.2% |
| Ghana | 1,117 | 1.7 → 17.5% | 1.6 → 2.2% | 1.3 → 14.0% |
| Cyprus | 1,059 | 24.9 → 54.2% | 24.1 → 51.9% | 19.1 → 43.6% |
| Nigeria | 916 | 7.4 → 18.8% | 6.8 → 8.3% | 4.8 → 7.1% |
| Iceland | 422 | 55.5 → 73.5% | 55.5 → 73.5% | 54.7 → 71.8% |

Countries without new rules barely moved: the US, France, Germany,
Switzerland, Austria, the UK and Bulgaria stayed within 0.1 points
for the street. In India, Iran, Ireland and Ghana most addresses have
no house number, so the street alone is the gain. Greece now has 613
addresses on a road at a kilometre (none before), and Cyprus 574
with a street (264). The narrow fixes held too: French `19 et 21`
gives `19;21`, not `19-21` (#1399); Bulgarian `бл.38 и 39` no longer
gives `бл. 38и` (#1231); New Brunswick's 1,856 `addr:province` are
`New Brunswick` (#1369); and `amazon_locker_us` lines with the host
before the street are understood whole in 11,182 of 14,013 rows,
against 4,455 (#1274).

Ten rows had an internal marker, `\0warning=direction_differs`, in
`address.tags`, from lookups for single countries that return before
the warnings are taken out (Netherlands, Poland, US); fixed in
[#1469](https://github.com/brawer/osmdiffs/pull/1469).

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
in OSM, 13,868 of them named. The neighbourhood-name index doesn't
read them, but the admin-unit table of #1188 does. When the index has
no neighbourhood of that name near the feature, `conflate` looks for
it among the units of the admin-unit table that contain the feature,
and takes the unit's `name`. The index stays first, so the results
below still hold.

Measured on the Turkey extract (#1188), with the log's new
`neighbourhood_from_admin` count:

| source | found | agrees with OSM's `addr:neighbourhood` |
|---|---:|---:|
| index only | 13,375 | 920 of 1,014 (91%) |
| boundaries only | 11,318 | 863 of 926 (93%) |
| index, then boundaries | 13,483 (108 from boundaries) | 920 of 1,015 (91%) |

So the boundaries can't replace the index. Of the 2,165
neighbourhoods that the index finds and boundaries alone don't, 1,249
lie in no `admin_level=8` boundary at all: the extract has 13,851 of
them, not enough for all of Turkey. 663 lie just outside a boundary of
that name, within about 1.5 km, which the index's search around the
feature still reaches. The rest are spelled otherwise (`8 Eylül` for
`Sekiz Eylül`) or are merged boundaries (`Hasanefendi - Ramazan
Paşa`). Where both find one but spell it differently (319), it is
spaces (`Kazımdirik` and `Kazım Dirik`) or `Mahalle` against
`Mahallesi`, too few with an OSM `addr:neighbourhood` (19) to tell
which is better.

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

### The leftovers (#1199)

After #1186 and #1187, 18,428 of the 47,437 Turkish one-line
addresses in the `conflated.parquet` of release 2026-12-09 still
didn't split (features with `addr:country=TR` that don't give both
`addr:street` and `addr:housenumber`). We looked at them and added
these rules:

- **Words broken by a space.** `sok_tr` cuts its lines at a fixed
  width, as in `BARBAROS CADDE Sİ`, `TAŞKÖPRÜ C ADDESİ`, `Kuvayi
  Milliye Bul varı` or `GÜNDOĞMUŞ SOKA K`. Two words that make a
  street type together count as that type. The street keeps its
  break, as written, and the street lookup mends it
  (`mend_turkish_street`), so that `BARBAROS CADDE Sİ` finds
  `Barbaros Caddesi`.
- **More street types:** `Bul.` (*Bulvarı*, in about 230 lines before a
  number), `Asfaltı` (`Eski Edirne Asfaltı`), and `Yokuşu`, a street
  up a slope (`Cağaoğlu Yokuşu`). A `No` sign stuck to a type needs
  a `:` or `.` after it now, so that `Cadden Rd`, in the USA, is no
  `Cadde` with a sign.
- **A building between the street and the number.** Turkish
  addresses often name an apartment block, a business centre, a
  site or a mall before the door number: `Güllük Cad. Birlik Apt.
  No:125/A`, `Gazi Bulvarı Ziya Sarı İş Merkezi No:66/A`, `FATİH CAD
  BELEDİYE SARAYI GİRİŞİ NO32E`, `Fikri Erten Caddesi Özdilek
  Alışveriş Merkezi Numara: 2`, `662 Sk. Dış Kapı No:25` (*outer
  door*). The number after the first `No:`, `N:` or `Numara:`
  sign within eight words counts, unless a number, a street type or
  a neighbourhood comes first: in `Rıfkı Tongsir Cad. Nidakule 4.
  Kat No:115`, `4. Kat` is a floor, but in `Atatürk Cad. 17 Burda
  AVM No: 207` the `17` may be the street's number. Notes in brackets
  are skipped, as in `3071. Sokak (Çiftlik Caddesi) No:1-A`.
- **A number before the street**, as `a101_tr` writes its lines:
  `Kuştepe Mh. 12 Mesut Cemil Sokak`, `Uğurmumcu Mh. 43/1 Fatih Sultan
  Mehmet Cd.`, `Osmanağa Mh. 3 Halitağa Cd.N:16`. Where we could
  check, against the matched OSM feature, the number before the
  street was its house number (`43/1`, `5/A`, `12`). A number after
  the street wins over it. Not taken are numbers that name the
  street: `2148/9 Sk.`, `100. Yıl Caddesi`, `400 NOLU CADDE`
  (*numbered*), and dates such as `15 Temmuz Caddesi` or `23 Nisan
  Bulvarı`.
- **A street after another street**, as in `Mimar Kemalettin Blv.
  Gülbahçe Sok. No:1` or `Prof.Dr.N.Erbakan Cd.33. Sk.`: the street
  of the number is the last one, so the street starts after the
  earlier type, and after `Üzeri` (*on*), `Yanı` (*beside*),
  `Karşısı` (*opposite*) or `Köşesi` (*corner*) that follow it, as in
  `E5 Kara Yolu Üzeri 1. Saray Sokak No: 2`. A run of types, as in
  `Gürpınar Yolu Caddesi`, is still one name.
- **A street without a house number**, as in `Cumhuriyet Mh.
  Karlıdere Cd.`, `MITHATPAŞA MAHALLESI ATATÜRK CADDESI` or `Fatih
  Mh. Yalı Caddesi No:-`. These give the new
  `SplitAddress::StreetOnly`, and the `address` column gets
  `addr:street`, and `addr:neighbourhood` if OSM knows it, without
  a house number. The line needs a neighbourhood word or an
  unabbreviated street type, so `Selimiye Cad.` alone doesn't count;
  it must name only one street; and nothing that looks like a house
  number may follow the street, apart from a postcode or a zero
  (`No:0`, `000000`). The issue asked whether some of these lines
  say that they have no number, as `No:yok` would, for
  `nohousenumber=yes`. None do: two lines say `No:-`, and none `yok`
  or `numarasız`, so these lines don't get `nohousenumber`.
- **A neighbourhood after a town or village.** In `Görükle Beldesi
  Sakarya Mahallesi`, the neighbourhood is `Sakarya`: its name now
  starts after `Beldesi`, `Köyü` or `Mevkii`.

| | street and number | street only | not split |
|---|---:|---:|---:|
| before | 29,009 | – | 18,428 |
| after | 36,242 | 3,699 | 7,496 |

To see whether the streets are right, we compared them with the
`addr:street` of the matched OSM feature, after folding case and
Turkish letters and expanding the type (`Cad.` → `caddesi`). Many
matched features carry another address, such as that of a mall, so
this undercounts. Of the lines that split before, 338 of 1,159 (29%)
named the same street; after, 668 of 1,565 (43%) do. Of the
street-only lines, 112 of 219 (51%) do. Where the street differs, it
is mostly another street of a corner or a mall.

Outside Turkey, 21 of the 2,280,863 one-line addresses in the same
file split differently, all Turkish ones: 17 in Northern Cyprus
(`Karaoğlanoğlu Caddesi Sea Side Plaza II No:105`, which split into
`Karaoğlanoğlu Caddesi Sea Side Plaza II No:105 Alsancak Girne
K.K.T.C.` and `0` before), and one each in Greece, Iraq, Kazakhstan
and Azerbaijan.

### Streets that OSM spells otherwise

In a run on the openstreetmap.fr extract of Turkey of 1 January 2027
and the ATP run of 26 December 2026, 27,692 of the 57,067 Turkish
one-line addresses (48.5%) got a street. Of the rest, 25,265 split
into a street, but no OSM street nearby had its name; 4,934 didn't
split; and 5,777 (from `ziraat_bankasi_tr` and `ekomini_tr`) have no
address at all. We compared the streets that weren't found with the
names of the OSM roads within 500 m:

| | lines |
|---|---:|
| no similar name nearby | 13,423 |
| one name holds the other's words | 3,455 |
| no named road within 500 m | 2,503 |
| other spaces (`NENEHATUN` and `Nene Hatun`) | 1,580 |
| another type (`Girne Caddesi` and `Girne Bulvarı`) | 1,421 |
| the same name and type, spelled otherwise | 1,362 |

So we added three rules:

- **One type with and without its suffix.** libpostal's dictionary
  takes `Cadde` and `Caddesi`, `Sokak` and `Sokağı`, and `Bulvar` and
  `Bulvarı` for different types, but they are one word with and
  without its possessive suffix, and ATP and OSM mix them: `ptt_tr`
  writes `İSTİKLAL CADDE` for OSM's `İstiklal Caddesi`, and OSM
  Istanbul has `Çeçen Sokağı` where ATP has `Çeçen Sokak`.
  `street_abbreviations_extra.txt` now joins them, with `Bulv.` and
  `Bul.` for `Bulvarı`, and also `Meydan`, `Yokuş` and `Çıkmaz`. Where
  OSM has both spellings nearby in as many cells, as in `PTT Sokak`
  and `PTT Sokağı`, the one written as in the line wins.
- **Other spaces.** A Turkish street that isn't found as written is
  compared without its spaces and with its type in one form
  (`turkish_street_key`), so that `NENEHATUN CAD.` finds `Nene Hatun
  Caddesi`, `Reşitpaşa Cd.` finds `Reşit Paşa Caddesi`, and `İpekyolu
  Bul.` finds `İpek Yolu Bulvarı`. This also mends words that `sok_tr`
  breaks inside the name (`MUSTAFA KE RİMOĞLU CADDESİ`), not only in
  its type, and drops the leading zero of `09081.CADDE`.
- **Another type.** If that finds nothing either, `Cadde` may stand
  for `Bulvar` and the other way around, and `Karayolu` for `Yolu`,
  as long as OSM has no other street of that name nearby, of any
  type. We tried any other type first. Against the matched OSM
  feature (see below), `Cadde` for `Bulvar` and back agreed in 44 of
  53 cases (83%), but `Sokak` for `Cadde` and back in 18 of 27 (67%),
  below the 76% of the streets with the type as written, a `Meydanı`
  for a `Caddesi` in none of 3, and numbered streets in none of 8,
  since `816. Cadde` and `816. Sokak` are two streets. So only `Cadde`
  and `Bulvar` count, and `Karayolu` for `Yolu` (`Nevşehir Gülşehir
  Karayolu` for `Nevşehir-Gülşehir yolu`), which we couldn't check:
  none of its 12 lines had a matched feature with a street.

`turk_telekom_tr` gives the neighbourhood and the street in
`addr:street` (`YILMAZ MAH. EDİRNE CADDESİ`), and in
`addr:housenumber` a number, a letter, an `X` or `UNKNOWN`. In Turkey,
such an `addr:street` is now split as a line, and a house number
without a digit is dropped. Of its 877 features, 41 got a street
before and 580 after.

| | one-line addresses with a street |
|---|---:|
| before | 27,692 (48.5%) |
| after | 31,573 (55.3%) |

In the run's log, `turkish_spacing` counts 1,791 streets found with
other spaces and `turkish_other_type` 568 with another type. As
before, we compared the new streets with the `addr:street` of the
matched OSM feature, after folding case and Turkish letters and
taking the type in one form. Of the streets found before, 2,142 of
2,644 (81%) agree. Of the new ones, 215 of 278 (77%) agree: 170 of
223 of those with the type as written, and 44 of 53 of those with
another type. Where they differ, the matched feature mostly has the
address of a mall or of another street at a corner (`Ziyafet
Sokağı` and `Kebapçi Şerif Sokağı`). 127 streets changed their
spelling, as in `Halk Sokak` to OSM's `Halk Sokağı`, and 6 lines lost
their street, because OSM has two spellings nearby and neither is
the one in the line (`ADLİYE CADDE` with `Adliye Cd.` and `Adliye
Caddesi`).

The numbers come from the extract alone, so features outside Turkey
didn't change; the new dictionary words are Turkish, and the two
lookups only run in Turkey.

### Not yet handled

- About 7,500 Turkish lines still don't split. Most name no street
  type at all (`Avşa Mah. Avşa Adası`, `ADA:113, PAF:-, PARS:1 25`,
  a cadastral parcel), name two streets without a number
  (`RECEP PEKER CADDESİ SİNAN MAH.1257 SK`), or have a number between
  the street and a building (`Mithat Paşa Cad. 2 Köksal No:113/A`).
- Misspelt types, as in `AĞRI CAD ESİ`. Words broken inside the
  street name rather than its type (`SUNBATLA R`) are found since
  the rules above.
- 13,423 streets have no similar name among the OSM roads nearby.
  Many are numbered streets (`6529.SOKAK`) that OSM hasn't named, and
  some are spelt otherwise (`MİTATPAŞA` for `Mithatpaşa`). In 3,455
  more, the street holds more than its name (`AYDINLI BAŞKOMUTAN CD.`,
  a neighbourhood without `Mah.`) or OSM's does (`Yeni Etlik` and
  `Etlik`).
- The postal service publishes
  [a list of neighbourhoods with their postcodes](https://postakodu.ptt.gov.tr/Dosyalar/pk_list.zip),
  but we found no licence for it, so we don't vendor it.
- Turkish addresses in Cyrillic, from `lukoil`, are #1195.

## Cyrillic script

### The format

Russia, Ukraine, Belarus, Kazakhstan and Bulgaria write the street
first and the house number last, as the general rules expect, but
these rules missed most of their lines:

```text
г. Москва, Варшавское шоссе, д. 87
Москва, Родниковая улица 5А
Санкт-Петербург, Проспект Науки 17к2
вул. Космічна, 119 (біля складу)
бульв. Миколи Міхновського, 8а, під'їзд №1 (ТІЛЬКИ ДЛЯ МЕШКАНЦІВ)
ул. "Витоша" №1
```

- The settlement and region come first: `г. Москва` (city), `пгт`,
  `с.`, `станица`, `м. Київ`, `Динской р-н`, `Краснодарский край`.
  Some lines start with a country and a postcode, `Россия, 392000,
  …`.
- A sign may stand before the house number: `д.` or `дом` (house),
  `буд.` (Ukrainian), `зд.` (building), `соор.`, `вл.`, and `№` in
  Bulgaria. `вл` (владение, holding) is often glued to the number:
  `Москва, ул. Перерва, вл65с1`. We write the number without it
  (`65 с1`), as OSM mappers mostly do: of 127 ATP features with a
  `вл` address whose OSM match had a house number, 78 wrote the
  plain number and 33 kept `вл` (#1225).
- Some lines, mostly from Nova Poshta, write a backslash for the
  slash: `вул. Кармелюка, 5\5`. We read it as `5/5`.
- The house number has a Cyrillic letter (`5А`, `121А`, `1 б`) and
  often a building number after `к` or `с`, written as OSM writes it
  in Russia: `17к2`, `54 к3`, `13к5с2`, `д 3 стр 1`.
- Nova Poshta, with 30,000 of the Ukrainian lines, adds an entrance
  and a note: `під'їзд №1 (ТІЛЬКИ ДЛЯ МЕШКАНЦІВ)`, "entrance 1 (for
  residents only)". Old street names follow in brackets:
  `вул. Алмазна(Погребняка), 37`.

### The rule

A line whose letters are mostly Cyrillic goes to
`src/matchers/address/cyrillic.rs` before the general rules. If that
rule finds nothing, the general rules still try.

- Notes in brackets are dropped, and the line is cut at the commas
  outside brackets.
- Parts that name a settlement, region or country are skipped, by
  their first word (`г`, `пгт`, `с`, `м`, …) or last word (`р-н`,
  `край`, `обл.`, …).
- A part that ends in a house number gives street and number:
  `Родниковая улица 5А`, `ул. Смърч №20`. Otherwise, a part with
  letters is the street if the next part is a house number, with or
  without a sign: `Варшавское шоссе, д. 87`.
- A house number may be followed by an entrance, a room or a note,
  which is cut off (`8Б під'їзд №1`, `5 прим. 81`), but not by `км`,
  so `1024 км` stays a kilometre post. A postcode of five or six
  digits is never a house number, and neither is an ordinal such as
  `6-я` in `линия 6-я`.

The street lookup in `conflate` needed two changes as well:

- **Word order.** Russian puts the street type after an adjective
  but before a name in the genitive: `Коммунистическая улица`, but
  `улица Ленина`. Addresses write `ул. Коммунистическая` regardless.
  Ukrainian addresses also put the surname first: `вул. Павлова
  Академіка` for `вулиця Академіка Павлова`. If either name has a
  Cyrillic street type (`улица`, `вулиця`, `проспект`, `переулок`,
  `шоссе`, `бульвар`, `площадь` and a few more), the words may come
  in any order. Other names, such as `Main Street` and `Street
  Main`, still need the same order.
- **Abbreviations.** libpostal's dictionaries lack `пр-т` and `пр-кт`
  (проспект), `б-р` and `бульв.` (бульвар), `мкр` (микрорайон) and a
  few others, which are now in
  `src/matchers/street_abbreviations_extra.txt`, next to the
  generated list.

### How we measured

- **All Cyrillic lines of the planet.** The lines of the published
  `conflated.parquet` of release 2026-12-09, as for Turkey.
- **A Ukraine run and a Central Russia run.** The pipeline on the
  extracts of openstreetmap.fr: the 27 Ukrainian oblast extracts,
  merged with osmium and deduplicated (OSM data of 2026-12-09), and
  the Central Federal District of Russia (2026-12-09). ATP features
  come from run `2026-11-28-13-32-35`, those in a bounding box
  around each region. For each region, the same workdir ran
  `conflate` once with the rules of `main` and once with the new
  ones.
- **libpostal**, the same build as for Turkey, on the 86,536 Cyrillic
  lines of the two runs that needed splitting, with the country set
  to `ua` or `ru`. To see whether a street exists, we compared it
  with all named highways of the region, after expanding the common
  abbreviations and ignoring word order.

### Results

On the planet, the Cyrillic lines that split went from 93,426 to
173,101. The unsplit ones went from 96,407 to 16,732. No line in
another script changed.

| country | split before | split after | still unsplit |
|---|---:|---:|---:|
| Russia | 62,103 | 102,324 | 8,461 |
| Ukraine | 19,226 | 51,392 | 867 |
| Bulgaria | 7,491 | 12,862 | 6,143 |
| Belarus | 2,057 | 3,010 | 134 |
| Kazakhstan | 1,428 | 2,170 | 163 |

In the regional runs (`conflate.address: street lookups`):

| | Ukraine before | Ukraine after | Central Russia before | Central Russia after |
|---|---:|---:|---:|---:|
| street found | 9,576 | 43,125 | 12,032 | 26,275 |
| no such street nearby | 16,177 | 13,947 | 7,350 | 7,096 |
| several streets match | 120 | 843 | 87 | 270 |
| unsplit | 32,969 | 927 | 17,085 | 2,913 |

Where the matched OSM feature has its own street and house number,
ours agree as well as before. In Ukraine, 91% name the same street
(87% before) and 78% also the same house number (76% before). In
Central Russia, 97% name the same street (95% before) and 82% also
the same house number (83% before). Of the house numbers that
differ, 82% (Ukraine) and 83% (Central Russia) start with the same
number and differ in form only. In Ukraine, ATP and OSM write the
letter differently (`57-Г` against `57г`, `30А` against `30-А`). In
Russia, OSM puts a space before the building and capitalizes the
letter (`46к1` against `46 к1`, `53б` against `53Б`). Since a
different house number is never pre-approved, a mapper decides each
one.

Against libpostal, on the 86,536 lines of the two runs:

| | Ukraine: split | street exists | Central Russia: split | street exists |
|---|---:|---:|---:|---:|
| general rules (before) | 19,049 | 16,059 | 18,312 | 14,227 |
| Cyrillic rule (after) | 51,092 | 46,274 | 33,224 | 29,431 |
| libpostal | 49,753 | 44,268 | 32,162 | 25,015 |

libpostal does much better here than on Turkish lines, since its
parser was trained on many Russian addresses. Where both split a
line, they agree on the street for 96% of the Ukrainian lines and
84% of the Russian ones. libpostal often keeps the settlement in the
road (`посёлок городского типа никологоры советская улица`) and the
sign in the house number (`д. 105/7`).

Of the regional lines that split but found no street, most of a
sample of 30 were split right, but named streets that OSM lacks
nearby or spells otherwise.

### Follow-up: Bulgaria and other leftovers (#1195)

A second pass looked at the Cyrillic lines that still didn't split,
from the `address` column of `conflated.parquet` of release
2026-12-09. Of the 6,108 Bulgarian lines among them, 3,628 have no
digit at all: most come from `ecopack_bg` and `ecobulpack_bg`, whose
recycling containers are placed by a note such as `в двора на
училището` (in the schoolyard), not by an address. Another 1,141 name
a block in a housing estate. The rest were mostly these, which the
rule now handles:

- **The settlement and the street in one part**, without a comma, as
  in `гр. София ул. Феникс No 11` (`speedy_bg`) or `м.Конотоп вул.
  Успенсько-Троїцька, буд. 102`. If a part starts with a settlement
  and goes on with a street type before the name (`ул.`, `вул.`,
  `бул.`, `пр-т`, `пл.` and a few more), the street starts there.
  A postcode in square brackets, as in `гр. Първомай [4270] ул.
  Цариградска`, separates parts like a comma.
- **A district in capitals before the street**, as `ecobulpack_bg`
  writes it: `ОРЛАНДОВЦИ Железопътна №43`, `ЖК ХРИСТО СМИРНЕНСКИ Иван
  Димитров-Куклата, № 116 Б`. Capitals of at least four letters
  before a word in small letters are skipped. `ЖК Дзен-Кварталы` and
  `СТ Дарьял`, where the capitals are only a type, keep theirs.
- **`No` as a number sign**, as `speedy_bg` writes `№`.
- **A note after a number sign**: `ул. Солун №31 до Била` (next to
  Billa), `ул. Феникс No 11 ПЛАТЕН ПАРКИНГ`, `Ул. Чипровци №32 -
  Лидл`, `ул. Изгрев №2/Детска градина/`. Without a sign, only words
  in capitals may follow the number (`Суходолска 195 ТРИАДА МАРКЕТ
  АД`), and only if the street isn't in capitals too. So the Turkish
  lines in Cyrillic of `lukoil` (`ГАЗИАНТЕП ЁЛУ УЗЕРИ 2 КМ.`) still
  don't split; they are better fixed in the spider. `56 и ул. Кирил и
  Методий` (56 and …) and `19 с ул. …` (19 at the corner with …) are
  not house numbers with a letter.
- **A building in a part of its own**, as in `д. 8, корп. 2` or `д.
  3, стр. 1`, or written out after the number (`д. 1 корп.1`, `дом 14
  корп4`), now stays with the house number.

House numbers are now written as OSM mostly writes them in Russia,
Ukraine, Belarus, Kazakhstan and Bulgaria
(`osm_house_number` in `src/matchers/address/cyrillic.rs`). Among the
house numbers of OSM features that matched an ATP feature in release
2026-12-09, Russia writes `53Б` 3,157 times against `53б` 28 times,
and `46 к1` 758 times against `46к1` 18 times; Ukraine writes `57-Г`
864 times against `57Г` 153 times. So a Cyrillic letter is a capital,
right after the number (in Ukraine, after a hyphen), and a building
is ` к` or ` с` with its number: `8, корп. 2` becomes `8 к2`, `13к5с2`
becomes `13 к5 с2`. This also applies when ATP gives
`addr:housenumber` itself.

Results on the Cyrillic lines of release 2026-12-09 that needed
splitting:

| country | split before | split after | still unsplit |
|---|---:|---:|---:|
| Russia | 40,221 | 40,250 | 8,427 |
| Ukraine | 32,166 | 32,190 | 769 |
| Bulgaria | 5,371 | 5,887 | 5,592 |
| Belarus | 953 | 954 | 133 |
| Kazakhstan | 742 | 742 | 158 |

The 67 lines that no longer split were all split wrongly before,
such as `до` and `142-144` for `ул. Мих.Такев, до №142-144` (near
number 142–144), or `Кавказский бульвар 51к2.` and `1` for
`Кавказский бульвар 51к2.1`. Another 279 lines split differently,
mostly because a building now stays with the house number (`ул.
Наримановская, д.22, корп.1` gives `22, корп.1`, written `22 к1`).

Where the matched OSM feature has a house number, ours is now the same
more often:

| | same as OSM before | same as OSM after | of |
|---|---:|---:|---:|
| Russia, split from a line | 6,837 | 8,297 | 9,995 |
| Russia, ATP `addr:housenumber` | 566 | 575 | 871 |
| Ukraine, split from a line | 1,755 | 2,115 | 2,666 |
| Ukraine, ATP `addr:housenumber` | 528 | 581 | 747 |
| Belarus, split from a line | 425 | 464 | 576 |
| Kazakhstan, split from a line | 126 | 136 | 189 |
| Bulgaria, split from a line | 682 | 690 | 798 |

In Ukraine, 56 house numbers that agreed before now differ, mostly where OSM
writes `16Б` and we now write `16-Б`; 469 that differed now agree.

### Blocks in housing estates

Bulgarian housing estates (*жилищен комплекс*) have numbered blocks
and no streets: `ж.к. Люлин 4, бл. 417`. Bulgarian mappers tag the
estate in `addr:place` and the block in `addr:housenumber`. Of the OSM
features of release 2026-12-09 that matched an ATP feature in
Bulgaria, 53 have `addr:place`, such as `addr:place=ж.к. Люлин 4`
with `addr:housenumber=бл.417`. Another 30 have a house number that
starts with `бл.` or `бл. `.

OSM maps the estates in several ways. Sofia's `ж.к. Младост 1` and
`ж.к. Дружба` are `boundary=administrative` relations at
`admin_level=9`, and so are Plovdiv's districts. `ж.к. Люлин 6` is a
`place=quarter` area, and Varna's `кв. Христо Ботев` is only a
`place=suburb` node. We checked these few places with Nominatim, not
all of Bulgaria.

- `split_estate_block` in `src/matchers/address/cyrillic.rs` finds
  the estate, which starts with `ж.к.`, `жк`, `кв.`, `к-с` or
  `комплекс`, possibly after a settlement. It then finds the block,
  after `бл.` or `блок`, in the same part or the next. It gives
  `SplitAddress::Block`. A street type, number sign or note between
  the estate and the block (`жк. Чародейка Юг до бл.211`, next to
  block 211) gives nothing.
- `conflate` first looks the estate up among the areas of the
  admin-unit table that contain the feature. If none fits, it looks
  among the `place=suburb`, `quarter` and `neighbourhood` nodes
  nearby in the neighbourhood-name index, if just one name fits. The
  address column then holds `addr:place`, as OSM spells the estate,
  and `addr:housenumber` as `бл. 417`. That spelling follows
  Bulgarian typography; OSM writes `бл. 417` and `бл.417` about
  equally often.
- So that `жк. Люлин 6` and `Люлин 6` find `ж.к. Люлин 6`, a unit
  whose name starts with an estate word also gets a match key without
  that word (`estate_key`), as Turkish neighbourhoods do without
  `Mahallesi`.

Of the Cyrillic lines of release 2026-12-09 that still didn't split,
423 Bulgarian lines now split this way, mostly from `ecopack_bg`
(293), `ecobulpack_bg` (43) and `bulgarian_posts_bg` (31). How many
of them OSM knows the estate for shows only in a run, as `block` and
`block_no_estate` in the `conflate.address: street lookups` log
line.

In the v0.9.9 planet run (2026-12-14), `conflate` found the estate
for 417 blocks (`block`) and not for 358 (`block_no_estate`), so for
54%. In its `conflated.parquet`, 352 Bulgarian ATP features have
`addr:place`, 190 of them from `ecopack_bg`, 37 from `ecobulpack_bg`
and 33 from `speedy_bg`. One came out wrong: `жк. Орфей, бл.38 и 39`
gives `addr:housenumber=бл. 38и`, with the `и` (and) read as the
letter of a block.

### Blocks on a street (#1224)

Many Bulgarian lines name a block on a street rather than in an
estate, without a house number: `ул. Петко Каравелов, бл.20`,
`бул. Македония бл.51`, `ж.к. "Борово", ул. "Ген. Ст. Тошев",
бл.223А, вх.В`. Most come from `ecopack_bg`, which also puts a zone
before some of them: `А1; ул. Млада гвардия, бл.217`.

#### How OSM tags them

We asked Overpass (2026-12-22) for every object in Bulgaria with a
block in `addr:housenumber` or `addr:housename`, or with
`addr:block`. Of the 11,582 objects, 8,372 have the block in
`addr:housenumber` with `addr:place` and no street; these are the
estates above. With a street:

| tagging | objects |
|---|---:|
| `addr:street`, `addr:housenumber=бл. 20` | 578 |
| `addr:street`, `addr:housenumber=76 бл.41` | 157 |
| `addr:street`, `addr:housenumber=26`, `addr:housename=бл. 2` | 747 |
| `addr:street`, `addr:housename=бл. 2`, no house number | 33 |
| `addr:block` or `addr:block_number` | 29 |

So where there is no house number, mappers put the block in
`addr:housenumber`, 578 times against 33. Where there is one, most
keep the number there and put the block in `addr:housename`, but not
all, so we leave those lines alone for now. 36 objects have both
`addr:street` and `addr:place` with a block; we don't suggest
`addr:place` for these lines.

#### The rule

- `split_street_block` in `cyrillic.rs` returns
  `SplitAddress::StreetBlock { street, block }`. The block is found as
  for estates (`бл.`, `блок`, maybe with `№`), and the street is the
  part before it, or the part before that if the block starts its
  part. The street must start with a street type (`ул.`, `бул.`,
  `пл.`), maybe after a settlement, an estate or a zone ending in
  `;`. Entrances and notes after the block are left out.
- Lines are not split if the street ends in a number (`бул. Тодор
  Каблешков 18, бл. 5`, `ул. Антим1 бл.131`), if a second street or
  block follows (`ул. Бригадирска и ул. Млада гвардия, бл.214`, `бл. 46
  и бл.44`), or if a note says the place is only near the block
  (`ул. Петрохан до бл.87`, `срещу бл. №22`).
- `conflate` looks the street up as for any other address, and writes
  `addr:street` as OSM spells it and `addr:housenumber=бл. 20`. Two
  new counters, `street_block` and `street_block_no_street`, are
  logged with the street lookups.
- A block letter at the very end of a line is now kept: `бл. 80Б.`
  gives `бл. 80Б`, not `бл. 80`. This applies to estates as well.

#### Streets without `ул.`

Looking at these lines showed that hardly any Bulgarian `ул.` street
could be found until now: OSM Bulgaria names streets without the word, as
`Петко Каравелов`, but keeps it for boulevards, as `бул. Никола
Мушанов`. Of the 94,349 named highways in Bulgaria, 274 start with
`ул.` and 8,809 with `бул.`. And `street_key` keeps the type, so `ул.
Петко Каравелов` and `Петко Каравелов` are not the same street to
it. Leaving `ул.` out of the key for every Cyrillic line would break
Russia, where `ул. Коммунистическая` must find `Коммунистическая
улица`. So, only in Bulgaria (by `addr:country`, or else by where the
feature lies), if a street with `ул.` or `улица` isn't found, `conflate`
tries again without the word. The counter `bulgarian_untyped` counts
these.

#### Measured

Of the 12,278 Bulgarian lines that didn't split in release 2026-12-09,
309 now split as a block on a street: 251 from `ecopack_bg`, 12 from
`bulgarian_posts_bg`, and a few from banks and shops. Of these, 268
name a `ул.` street, which only the new fallback can find. With the
rules of today, another 4,560 of those 12,278 lines split into a `ул.`
street and a house number. These, and the Bulgarian `ул.` lines that
already split in that release, now have a chance to find their
street. How many do shows only in a run, in `street_block`,
`street_block_no_street` and `bulgarian_untyped`.

### Villages without streets (#1221)

In Russia, many villages have no streets, and their houses are
numbered directly: `деревня Мотяково, Деревня Мотяково 6а` (village
Motyakovo, house 6a). `wildberries` writes nearly all its rural
pickup points this way, with the village twice, as a settlement and
then with the house number.

#### How OSM tags them

Mappers put the village in `addr:place`, without the word `деревня`
or `посёлок`, and the number in `addr:housenumber`. In the Moscow
Oblast extract of openstreetmap.fr (2026-12-15), 257,928 objects with
a house number have `addr:place` and no `addr:street`, and only 258
have an `addr:street` that is the name of a village or hamlet. Most
`addr:place` values are the `name` of a `place=village` or `hamlet`
(`Мотяково`), some keep the word because the name does (`посёлок
Калинина`), and many name garden associations (`СНТ «Химик»`) or
microdistricts (`1-й микрорайон`; see #1222). Structures and plots
without a house number of their own get `с1`, `вл4` or `уч22` as
their number (about 900 values).

#### The rule

- `split_village_number` in `src/matchers/address/cyrillic.rs` gives
  `SplitAddress::Place`. The village starts with a settlement word
  (`деревня`, `д.`, `посёлок`, `п.`, `село`, `с.`, `пгт`, `рабочий
  посёлок`, `хутор`, `станица` and others) and is followed by a house
  number, in the same part (`Деревня Мотяково 6а`) or the next
  (`деревня Троицкое, 2Ас1`, `поселок Развилка, д 1/2`). The number
  must end the line. `с19`, `вл1` and `уч22` count as numbers, as OSM
  writes them.
- A line with a street before the village (`вул. Спортивна, с. Чагор,
  12-А`), a name with a street, microdistrict or territory word in it
  (`Квартал № 1 4`, `Территория Мещерино-1 101`), or a name that ends
  in a number (`Посёлок Сосны 20 2`) gives nothing. A one-letter word
  must be lowercase and followed by a capital, so that `С.Волкова, д.
  6` (S. Volkova Street) and `с лев. стор.` (on the left side) give
  nothing.
- `conflate` looks the village up as it does Bulgarian estates
  (`Streets::find_place`): first the areas of the admin-unit table
  that contain the feature, such as `place=village` areas; then the
  neighbourhood-name index; then the place nodes of the place-name
  index within about 2 km (villages, hamlets) or 18 km (towns), if
  just one name fits. Names are compared with and without the
  settlement word (`village_key`). The address column then has
  `addr:place`, as OSM spells the village, and `addr:housenumber`
  written as OSM writes it in Russia (`77 к18`, `18А`).
- If no village is found, the whole place is looked up as a street,
  since some towns give a street the name of a former settlement
  (`Канск, Посёлок Мелькомбината 21а`). The address column then has
  `addr:street` instead.

New counters in the `conflate.address: street lookups` log line:
`place`, `place_as_street` and `place_unknown`, and
`osm_same_place` and `osm_other_place` for matched OSM features that
have `addr:place`.

#### How we measured

- **The Cyrillic lines of release 2026-12-09** that didn't split
  (Russia, Ukraine, Belarus, Kazakhstan), as for the other Cyrillic
  rules: 546 of them now split this way, 380 from `wildberries`, 50
  from `vernyi_ru` and 24 from `fix_price`. No other line changed.
- **A Moscow run.** The pipeline on the Moscow and Moscow Oblast
  extracts of openstreetmap.fr (2026-12-15), merged with osmium, and
  the 23,491 ATP features of run `2026-12-05-13-32-33` in a bounding
  box around them.

#### Results

In the Moscow run, 799 lines split as a village and house number.
`conflate` found the village for 687 of them (86%), a street of that
name for 3, and nothing for 109. Of the 687, 498 are from
`wildberries` and 80 from `vernyi_ru`. 35 had a matched OSM feature
with `addr:place`, and it was the same place for 32. Two of the three
others differ only in the settlement word (`село Петровское` against
`Петровское`, `дома отдыха «Горки»` against `посёлок дома отдыха
«Горки»`), and one is an industrial area (`территория Восток`). Four more
matched OSM features have the village in `addr:street` instead.

### Measured on the planet (v0.9.9)

The v0.9.9 run used the same ATP run as v0.9.8, so the two
`conflated.parquet` files compare ATP features one to one. ATP
features with a street (or, in Bulgaria, `addr:place`) found, in
v0.9.8 and v0.9.9:

| country | v0.9.8 | v0.9.9 |
|---|---:|---:|
| Russia | 46,419 | 93,042 |
| Ukraine | 9,661 | 43,514 |
| Bulgaria | 1,418 | 2,946 |
| Belarus | 1,836 | 2,878 |
| Kazakhstan | 779 | 1,128 |

This counts every change in v0.9.9, but in these countries nearly all
of it is the Cyrillic rule and its follow-ups. 184 lines with `вл`
and 82 Ukrainian lines with a backslash in the house number now give
a street and house number; no house number from a line keeps the
backslash. ATP's own `addr:housenumber` isn't rewritten, though:
`vkusno_i_tochka_ru` gives `вл 29` and such 23 times, and these keep
the `вл`.

### Not yet handled

- Bulgarian lines with a house number and a block, as in `бул. Тодор
  Каблешков 18, бл. 5`. OSM puts the block in `addr:housename` (747
  objects) or with the number in `addr:housenumber` (157); see
  "Blocks on a street (#1224)".
- Bulgarian lines where `split_cyrillic` takes a note for the street,
  as in `ул. Петрохан до бл.87`, which gives the street `ул. Петрохан
  до бл.` and the house number `87`. Such a street is rarely found,
  but the split is wrong.
- Bulgarian lines where the estate and the street run together
  without a type, as in `кв. Илиянци Илиянско шосе № 8`, since it's
  unclear where the estate ends.
- Turkish addresses written in Cyrillic (`ШАХИН МАХ. САИТ ПОЛАТ
  БУЛЬВАРЫ`), which `lukoil` gives for its Turkish stations; better
  fixed in the spider.

### Microdistricts (#1222)

Many Russian and Kazakh addresses name a microdistrict (*микрорайон*,
`мкр`, `мкрн`, `м-н`) or a numbered quarter (*квартал*) and a house
number, with no street: `Алматы, Микрорайон Коктем-2 19`, `г
Губкинский, мкр 12 36`, `Ачинск, 3-й микрорайон, д.39`, `деревня
Бабенки, Квартал № 16 2`.

OSM tags these in several ways. On taginfo (December 2026), about
60,000 objects have a microdistrict in `addr:place`, 27,000 in
`addr:street`, and 13,000 each in `addr:suburb` and `addr:quarter`,
the last two mostly next to a street. In Almaty both occur:
`addr:place=Аксай 4-й микрорайон` (164 objects) and
`addr:street=Мамыр 4-й микрорайон` (318). Often nothing in OSM has
the microdistrict's name: no object is called `Аксай 4-й
микрорайон`. One microdistrict is also spelled in many ways:
`микрорайон Самал-2`, `Самал 2-й микрорайон`, `Самал 2`, `Самал-2`.
These numbers are for the whole planet.

In Geofabrik's Kazakhstan extract of 2026-12-15, the addresses that
name a microdistrict (in Russian or Kazakh) and no street have it in:

| | `addr:place` | `addr:street` |
|---|---:|---:|
| Almaty | 2,965 | 4,171 |
| Karaganda | 719 | 256 |
| Kazakhstan | 7,485 | 36,743 |

In Karaganda, `addr:quarter` mostly repeats `addr:place`. For 69% of
the objects with such an `addr:street`, a road of that name exists
somewhere in Kazakhstan; for an `addr:place`, 30%.

- `split_microdistrict` in `src/matchers/address/microdistrict.rs`
  finds a part that starts with a microdistrict or quarter word and
  goes on with a name (`Микрорайон Коктем-2`, `мкрн.Химки`, `Квартал
  № 1`), or ends with such a word after up to two words
  (`3-Й Микрорайон`, `Северный мкр`). The house number follows in the
  same part, as its last word, or alone in the next part. It gives
  `SplitAddress::Microdistrict`. A line with a street type or a note
  anywhere gives nothing, so that `мкр Железнодорожный, ул
  Маяковского, д 14` keeps its street. `кв` is left out, since it
  also stands for a flat.
- `conflate` first looks for a street of that name nearby, as some
  Kazakh mappers name the roads of a microdistrict after it; then it
  writes `addr:street`. Otherwise it looks among the areas of the
  admin-unit table that contain the feature, and then among the names
  of the neighbourhood-name index nearby, and writes `addr:place`, as
  OSM spells it. The neighbourhood-name index now also has the
  `addr:place` of OSM's nodes and ways, so that a microdistrict
  mapped only by its buildings' addresses is found. Names that say
  they are a microdistrict or quarter go first, and of several
  spellings the one in the most cells wins. `microdistrict_key` folds
  the spellings: it drops the microdistrict word and the endings of
  ordinals, and ignores word order. A name of numbers only, as in
  `мкр 12`, needs an OSM name that says it is a microdistrict, so it
  never finds a place called just `12`.

Of the 1,552,492 lines that didn't split in release 2026-12-09, 1,009
now give `SplitAddress::Microdistrict`: 783 in Russia, 105 in
Kazakhstan, 100 in Ukraine. 108 of them split into nothing before,
most from `wildberries` (103), and 901 split into a street that was
the microdistrict, such as `мкр Юбилейный` and `22`, or wrongly, such
as `мкрн.` and `7` for `г.Темиртау, мкрн.7, д.56`. No other line
changed. How often OSM knows the microdistrict shows only in a run,
as `microdistrict_street`, `microdistrict_place` and
`microdistrict_not_found` in the `conflate.address: street lookups`
log line.

To check the order of the lookup, we ran it on the Kazakhstan extract
itself, for each OSM address with a microdistrict (in Russian) and no
other street: did a road, an `addr:place` of other addresses, or a
`place=suburb`, `quarter` or `neighbourhood` node of that name lie
within about 1 km, with names folded as `microdistrict_key` does?
Then we compared the tag the lookup would pick with the one the
mapper chose:

| order | same tag | other tag | nothing found |
|---|---:|---:|---:|
| street, then `addr:place` and place nodes (this rule) | 25,930 | 4,993 | 10,353 |
| `addr:place` and place nodes, then street | 24,052 | 6,871 | 10,353 |
| `addr:place` of addresses, then street, then place nodes | 26,997 | 3,926 | 10,353 |

The last order agrees a little more often, but the neighbourhood-name
index doesn't tell the `addr:place` of addresses from place nodes, so
we kept the first. Most of the addresses where nothing is found have
an `addr:street` that no road nearby has, such as `Микрорайон Асар` in
Shymkent (1,656 objects); the lookup suggests nothing for these.

Not yet handled: a building after `стр.` (`г.Караганда, мкр.Орбита-1,
стр.16А`, `г Камышин, мкр 5-й, стр 57а`), since `стр.` is also a
building within a house number; and a name of just a number with a
house number in the same part, as in `Бердск, Микрорайон 15Б`, where
`15Б` may be the microdistrict.

## Roads and kilometres

### The format

Outside towns, Italy, Spain, Portugal and Latin America give an
address as a road and a kilometre:

```text
SS 16 KM 309+314 SNC
N-630, Km 177
CARRETERA DE MIJAS, KM 5, 5
ROD BR 324, SN KM 12
KM 14.5 CARRETERA AL PACIFICO
Carr. #2 Km. 116.7, Bo Ceiba Baja, Aguadilla, 602
```

- The road comes by its number (`SS 16`, `N-630`, `ROD BR 324`,
  `Carr. #2`) or its name (`Carretera de Mijas`). In Central America
  the kilometre may come first.
- The kilometre has metres after a dot, a comma or a plus: `116.7`,
  `5, 5`, `309+314`, `22 + 260`. The plus is the chainage notation
  of road engineering (Italian *progressiva chilometrica*, Spanish
  *punto kilométrico*): kilometre 309 plus 314 metres. So `9+5` is
  9.005 km. One station in south Italy is `S.S. 598 Km 83.200` in ATP
  and `Km. 83+180` in OSM.
- `SN`, `S/N` and `SNC` say there is no house number.

OSM has no accepted tag for the kilometre. The
[proposal](https://wiki.openstreetmap.org/wiki/Proposal:Addr:milestone)
for `addr:milestone` (status *Proposed*, request for comments since
2024-10-07, no vote) puts the road in `addr:street` and the distance
in `addr:milestone`, as kilometres with a dot before any fraction.
On 2026-12-11, [taginfo](https://taginfo.openstreetmap.org/keys/addr:milestone)
counted 6,818 uses of `addr:milestone`, 6,554 of them with
`addr:street`. The alternative `addr:km` has 25 uses. Mappers also
put the kilometre in the house number (`addr:housenumber=km 27+400`),
which 3,230 distinct values of `addr:housenumber` do.

### The rule

`src/matchers/address/milestone.rs` runs before all other rules. It
looks for a kilometre word (`km`, `k.m.`, `kilómetro`, `quilômetro`)
before a number, not followed by a letter (so not `Kmart`).
The road is the comma-separated part before it, skipping an `SN`. If
that part is a plain house number (`Rod Rio Santos, 2424, Km 8`),
the line is left to the general rules. With nothing before the
kilometre, the road is the text after its number. The road loses a
leading corner word and the street it meets (`Esq. Carr. #2`,
`Autopista Orizaba-Córdoba Esq. Av. 21`), and a house number before
a dash (`R. Lagoa Nº 25 - E.N. 8`). The street it meets becomes
`addr:street:corner` if OSM has it nearby, as for other corners (see
"Street corners" below): `RUTA 8 KM 50 ESQ. ACCESO A DERQUI`.

`addr:milestone` gets the kilometre as the proposal writes it:
`309+314` gives `309.314`, `5, 5` gives `5.5`, `63.500` gives `63.5`.
If the line says it has no house number (`S/N`, `SN`, `SNC`, `sin
número`), the address also gets `nohousenumber=yes`. Of the 21,635
planet lines with a kilometre, 2,726 do so: 1,486 in Brazil, 898 in
Italy and 230 in Mexico.

The road is then looked up near the feature, in two ways:

- **By name**, as any street: `Carretera de Mijas`.
- **By number.** The street index now also holds each road's `ref`,
  and a road without a name goes by its `ref`. A road number in the
  line (one to four letters, then digits: `S.S. 16`, `Ctra. N-340`,
  `ROD BR 101 SUL`) is compared with the refs nearby, ignoring dots,
  dashes and spaces. Spain's national roads also come as `N-IV`,
  `Carretera Nacional IV` and `CN-432`, and Italy's as `Strada
  Statale 96`, which are compared as `N-4`, `N-432` and `SS96`. One
  number often names several streets, such as the `N-340` that is
  `Carretera de Cádiz` out of town and `Avenida de Andalucía` in it.
  The name used in the most cells wins, and a real name wins over a
  bare ref.

`addr:street` is the name that OSM gives the road. If the road has
no name, it is the `ref` (`N-630`). If it was found by its `ref` and
also has a name, the `ref` goes into `addr:street:ref`, as OSM spells
it: `addr:street=Carretera de Cádiz` and `addr:street:ref=N-340`.
There is no established key for this. taginfo counts 2 uses of
`addr:street:ref`, and the 599 uses of `addr:ref` are mostly UUIDs,
so this is a trial. In the regional runs, 234 of the 329 milestones
in Andalusia and 1,024 of the 1,163 in south Italy got one.

The street index grows by 10% (Andalusia) to 12% (south Italy) with
the refs.

### How we measured

- **All lines of the planet.** The lines of the published
  `conflated.parquet` of release 2026-12-09, as for Turkey.
- **A south Italy run and an Andalusia run.** The pipeline on the
  extracts of openstreetmap.fr: Campania, Puglia, Basilicata,
  Calabria and Sicily, merged with osmium (OSM data of 2026-12-11),
  and Andalusia (OSM data of 2026-12-07). ATP features come from run
  `2026-11-28-13-32-35`, those in a bounding box around each region.
  Each region ran once with the rules of `main` (commit `0ff4845`,
  after the Cyrillic rules) and once with the new ones.
- **libpostal**, the same build as for Turkey, on the 21,635 planet
  lines that the new rule splits, with the country set.

### Results

On the planet, 21,635 lines now split into a road and a kilometre.
18,299 of them split into nothing before. 3,244 split into a wrong
street and house number, such as `Aguadilla` and `602` for the line
of Puerto Rico above, and 92 counted as a corner. No other line
changed. The class "road and kilometre" of the first table also has
lines that name a road without a kilometre (`Highway 7`, `Route 66`),
which stay unsplit.

| country | lines | unsplit before | split otherwise before |
|---|---:|---:|---:|
| Italy | 6,599 | 6,006 | 593 |
| Spain | 5,245 | 4,642 | 603 |
| Brazil | 2,212 | 1,392 | 820 |
| Mexico | 1,573 | 1,386 | 187 |
| Argentina | 972 | 848 | 124 |
| Puerto Rico | 819 | 621 | 198 |
| Portugal | 612 | 359 | 253 |

In the regional runs (`conflate.address: street lookups`):

| | south Italy before | south Italy after | Andalusia before | Andalusia after |
|---|---:|---:|---:|---:|
| street found | 9,601 | 10,758 | 4,499 | 4,823 |
| of these, with `addr:milestone` | 0 | 1,163 | 0 | 329 |
| no such street nearby | 7,365 | 7,854 | 6,974 | 7,625 |
| several streets match | 126 | 131 | 28 | 28 |
| unsplit | 7,749 | 6,098 | 4,888 | 3,916 |

The other lookups did not change. Where the matched OSM feature has
its own `addr:street`, it is the same as ours for 53 of 105 in south
Italy and 8 of 79 in Andalusia. That is lower than for streets in
towns, for reasons that a mapper can see at once:

- In Andalusia, 42 of the 71 others give the road by its number,
  where we give its name: `A-367` for `Carretera de Ardales a Ronda`,
  `N-431` for `Carretera de Sevilla a Portugal por Huelva`. Of the
  434 features in the Andalusia extract with `addr:milestone` or a
  kilometre in their house number, 282 give the road's name and 152
  its number, so we use the name.
- 13 of the 52 others in south Italy, and 4 in Andalusia, have a
  whole address in `addr:street`, such as `CARRETERA N-322 KM. 119`.
- Most of the rest are in town, where OSM gives the local street
  (`Via Appia`, `Via della Libertà`) and ATP the road through it
  (`SS.7 KM.210+270`).

Of the 27 matched features in Andalusia that have `addr:milestone`,
17 have the same value as ours, within 50 m.

Of the Andalusian lines with a kilometre that found no road, 431
name the road without a number (`Ctra. Sevilla-Málaga`), mostly by
the towns it joins, which OSM rarely has as a name. 164 have a
number that the extract lacks, because the road lies outside
Andalusia (`CM-412`) or has been renumbered (`N-IV`, now `A-4`).
152 have a road with that number 2 km away or more, which we don't
search.

libpostal has no label for a kilometre. Of the 21,635 lines, it
keeps the kilometre in the road for 86% (`rod amaral peixoto km
164`), and gives it as the house number for 7% (`sn km 52`). For 3%,
it gives the road alone.

### Not yet handled

- Roads named by the towns they join (`Ctra. Sevilla-Málaga`,
  `Carretera Guadalajara - Chapala`), where OSM has a ref or another
  name.
- Hectometres in Puerto Rico (`CARR 946 KM 0 HM 9`), which we drop.
- Roads that the line names twice (`VIA TORINO SS 28 KM27+900`), or
  with a section (`A23, LANÇO KM 18, 5`).
- Lines with a road and a house number, such as Brazil's `ROD RJ
  140, N 500, KM 05`, which keep going to the general rules.

### Roads and kilometres in Cyrillic (#1223)

Fuel stations in Russia, Ukraine, Belarus and Kazakhstan give a road
and a kilometre in Cyrillic, mostly from `gazpromneft_ru`, `lukoil`,
`rosneft_ru`, `tatneft_ru`, `teboil_ru`, `upg_ua` and `okko_ua`:

```text
М2 (70 км, слева)
1109 км автомагистрали "Дон"
тер. Магистраль М-4 Дон, 448-й км (в сторону Воронежа)
вдоль а/д Отрадно-Ольгинское-Новокубанск-Армавир км32+900, слева
автошлях Київ-Харків 45км+20м (ліворуч)
20км Ялуторовского тракта
Москва, МКАД, 106-й километр, 1
```

- The kilometre is `км` or `километр` (Ukrainian `кілометр`), before
  or after the number. The number may have an ordinal ending
  (`448-й`, `40й`, `7-ой`, `183-м`) and metres after a plus (`7км+300м`,
  `297 км + 250`, `км 997+008 м`).
- The road comes before the kilometre, after it (`1109 км
  автомагистрали "Дон"`, in the genitive), or before a bracket that
  holds the kilometre and the side of the road (`М2 (70 км, слева)`,
  where `слева` means on the left). It goes by its number (`М2`,
  `Р-254`, `А310`, in Cyrillic letters), by its name in quotes
  (`«Байкал»`), by the towns it joins (`Москва-Челябинск`), or as a
  street (`Каширское шоссе`, which `gazpromneft_ru` shortens to
  `Каширское`). Words such as `а/д` (road), `трасса` and `тер.`
  (territory) stand before it.
- A house number may follow: `МКАД, 106-й километр, 1`, `км. 305-й,
  зд.1`.

#### How OSM tags them

Unlike the countries above, OSM in these countries puts the
kilometre into `addr:street` (or `addr:place`), as the Russian address
register (ФИАС) does, and hardly uses `addr:milestone`:

- The Ukrainian wiki page
  [Uk:Адреси](https://wiki.openstreetmap.org/wiki/Uk:Адреси) asks for
  it: a fuel station outside a settlement gets `addr:street=дорога
  Дніпро — Царичанка — Кобиляки — Решетилівка, 43 кілометр`. The
  Russian [RU:Адреса](https://wiki.openstreetmap.org/wiki/RU:Адреса)
  says nothing about it.
- In the extracts of openstreetmap.fr (2026-12-13), 645 features in
  Moscow oblast have the kilometre in `addr:street` and 261 in
  `addr:place`; 325 and 42 in Tyumen oblast; 64 and 32 in Leningrad
  oblast. One feature in these three has `addr:milestone`. Kyiv oblast
  has 14 in `addr:street`, and 5 more in `addr:housenumber`
  (`Столичне шосе`, `28 км`).
- The forms vary. In Moscow oblast, 405 of the 906 values are `МКАД,
  78-й километр` or `Каширское шоссе, 23-й километр`, the road, a
  comma and the ordinal; 309 put the kilometre first (`25-й километр
  Новорязанского шоссе`, `52 км автодороги М-7 Волга`), and 61 put
  `км` after the road (`Велижанский тракт 7км`), which is the most
  common form in Tyumen. On the planet, taginfo counts 501 values of
  `addr:street` with `километр` and 6 with `кілометр` (`дорога
  Київ—Чоп, 499-й кілометр`). In Kazakhstan, the few that taginfo
  shows put `км` after the road (`тр. Алматы-Талдыкорган 70 км`).
- Russian roads carry their number in Cyrillic (`ref=М-4`, `Р-402`,
  `А-108`) and often a name in quotes (`name=«Дон»`); near Moscow,
  their names are the radial roads (`Каширское шоссе`). Ukraine
  writes its roads with a leading zero (`ref=М-06`) and rarely names
  them outside towns.

So in Russia, Ukraine, Belarus and Kazakhstan (by `addr:country`),
the address gets `addr:street` in the most common form, `<road>,
<N>-й километр` (`кілометр` in Ukraine). The `address` column keeps
`addr:milestone` too, with the metres (`7.3`), for those who read
the column, but it doesn't go to OSM: the OSM-ready tags
(`edits::osm_ready`) take only `addr:street` and `addr:housenumber`
from the column, as they did before for every country. Elsewhere, as
in Bulgaria, `addr:street` is the road alone, as before.

#### The rule

`split_cyrillic_milestone` in `src/matchers/address/milestone.rs`
runs for lines that are mostly Cyrillic, before the other rules, as
the Latin rule does.

- It looks for `км` or `километр`/`кілометр` next to a number, with
  an ordinal ending and metres as above. A distance from a place is
  no kilometre: `2 км от с. Новопичугово`, `5км. на Юго-Восток`.
- The road is the text before the kilometre in its part of the line
  (cut at commas and brackets), else the text after it, else the
  part before (skipping a part with only `справа`) or the text before
  the bracket. `а/д`, `трасса`, `тер.` and the like, the side of the
  road and notes in brackets without a digit are dropped. A
  settlement (`с. Пичугино`), a district (`Сальский р-н`) or a
  building (`д. 5`, `соор.60`) is no road.
- A kilometre after a street type (`ул. 117 км КАД`, `вул. 6-й км
  Овідіопольської дороги, 10/2`) is part of a street's name, so the
  line goes to the other rules. So does a line with a street and
  house number apart from the road, where the road is a note:
  `ул. Придорожная 1а, (М5 Урал 647км справа)`.
- A house number in the next part (`1`, `д. 2`, `зд.1`, `1, с.1`) or
  right after the kilometre (`45-Й Километр 4а`) goes to
  `addr:housenumber`, written as OSM does in Russia (`osm_house_number`).

The road is looked up as before, by name and by number, with three
additions:

- **Cyrillic numbers.** A road number's Cyrillic letters count as the
  Latin letters they look like, so `М2` finds `ref=М-2` and `ref=M2`,
  and `Р402` finds `Р-402`. Leading zeros are dropped, so `М6` finds
  Ukraine's `М-06`.
- **Genitive names.** `Ялуторовского тракта` is also looked up as
  `Ялуторовский тракт`, and `Житомирського шосе` as `Житомирське
  шосе`, for `тракт`, `шоссе`, `шосе`, `дорога`, `трасса`, `кольцо`
  and `шлях` and the adjectives before them.
- **Bare adjectives.** `Каширское` is also looked up as `Каширское
  шоссе`.

The road's OSM name goes first in `addr:street`. A name in quotes
gets the road's number before it (`М-4 «Дон», 448-й километр`), as
road signs give it. A road found by its number whose name nearby is
a town's street (`Трактовая улица` for the `Р-402` through
Ялуторовск) goes by its number instead. The kilometre is a whole
number, so `7км+300м` gives `7-й километр`: the official form has no
metres. `addr:milestone` keeps them.

#### How we measured

- **Lines.** The 96,407 Cyrillic lines that release 2026-12-09 left
  unsplit, run through `split_street_address` of `main` (commit
  `b509eab`) and of this change.
- **Lookups.** The 2,566 ATP features of the published
  `conflated.parquet` (release 2026-12-09) whose line is Cyrillic
  and has `км`, looked up in a street index built from the highways
  of the Moscow, Leningrad, Tyumen and Kyiv oblast extracts of
  openstreetmap.fr (2026-12-13), with `main` and with this change.
  The index was built in Python the way `pipeline::osm::streets`
  builds it (every 8th node, names, `name:*` and refs), so it
  approximates the planet index.

#### Results

896 lines now split into a road and kilometre: 778 in Russia, 68 in
Ukraine, 21 in Bulgaria, 7 in Belarus and 4 in Kazakhstan, and 10
Turkish lines that `lukoil` writes in Cyrillic (`Измир Йолу Узери 32
км`), whose road isn't found. 766 of them split into nothing before.
128 split into a street and house number, mostly with the kilometre
as the street (`106-й километр` and `1` for `Москва, МКАД, 106-й
километр, 1`); 113 of the new splits keep the house number. No line
that split as a road and kilometre before changed.

In the lookup test, 334 features found their road, against 46
before; none that was found before was lost. The unsplit fell from
712 to 82. Most of the rest have no road nearby because they lie
outside the four extracts. Where the matched OSM feature has an
address, ours agrees in spelling, or nearly:

| ATP line | our `addr:street` | OSM |
|---|---|---|
| `Московская область, городской округ Домодедово, А-105, 38-й километр, 4` | `А-105, 38-й километр` | `А-105, 38-й километр` |
| `140163, …, тер. Автодорога Егорьевское шоссе, км 13-й, стр. 2` | `Егорьевское шоссе, 13-й километр` | `Егорьевское шоссе, 13-й километр` |
| `Старый Тобольский тракт (2 км, строение 2)` | `Старый Тобольский тракт, 2-й километр` | `Старый Тобольский тракт, 2-й километр` |
| `Люберецкий р-н, г. Котельники, ш. Новорязанское, 19 км, вл.1А` | `Новорязанское шоссе, 19-й километр` | `19-й км Новорязанского шоссе` |
| `М-11, 63 км.` | `М-11 «Нева», 63-й километр` | `addr:place=М-11, 63-й километр` |
| `Р402 (166 км, слева)` | `Р-402, 166-й километр` | `addr:place=166-й километр автодороги Р-402` |

#### Not yet handled

- A building alone after the kilometre (`километр 52-й, строение 1`,
  `стр. 13`), which OSM writes as `addr:housenumber=с1`; and `з/у`
  (plot) and `вл` (holding) numbers.
- `addr:place` instead of `addr:street`, which a quarter of the OSM
  values in Moscow oblast use. We can't tell from the line which one
  a mapper would pick.
- Roads named by the towns they join (`Москва-Челябинск`,
  `Київ-Одеса`), which OSM names by number or not at all.
- Turkish lines in Cyrillic, which `lukoil` should write in Latin.

## Street corners

### The format

Many addresses name the corner of two streets, sometimes with a house
number on one of them:

```text
Cnr Logan & Charles De Gaulle Crescent
Shop 13 East Maitland Village Walk, Cnr Lawes & High Streets
2340 TAFT AVENUE COR DAGONOY ST MAL
BELGRANO ESQ. SARMIENTO
623-631 FERNTREE GULLY RD (CNR SPRINGVALE RD)
YALE ST AND W 26TH ST
Hauptstr. 199/Leukersdorfer Str.
```

- South Africa and Australia put `Cnr` or `Corner (of)` before both
  streets, joined by `&` or `and`. The street type is often shared
  and plural: `Lawes & High Streets`, `Kerk and Margrietha Streets`.
- The Philippines put `cor.` or `corner` between the streets, and
  Latin America and Spain put `esq.`, `esquina` or `esquina con`
  there. A district and city often follow without a comma: `Asuncion
  Street corner Zaragoza Street Divisoria Tondo Manila`.
- France and Morocco start with `Angle`, and China's English
  addresses with `Intersection of`.
- Without a corner word, the streets are joined by `&`, `and`, `y`,
  `@` or `at` (United States, Canada, Argentina, Greece), or by a
  slash (`/`), as in Germany, where Deutsche Post gives its post
  boxes this way.

OSM tags the second street as
[`addr:street:corner`](https://wiki.openstreetmap.org/wiki/Key:addr:street:corner).
On 2026-12-11, taginfo counted 4,405 uses. The wiki notes that the
key is often used in the Philippines, and the most common values
are streets in Manila, such as `Makati Avenue` (48 uses).
`addr:street2`, with 3,659 uses, means something else: a building
with two addresses, and it goes with `addr:housenumber2`.

### The rule

`src/matchers/address/corner.rs` takes over from the corner check of
the general rules. It cuts the line at commas and brackets, and
finds the corner word:

- **Before both streets** (`Cnr`, `Corner of`, `Angle`,
  `Intersection of`): the streets are on either side of the first
  `&`, `and`, `y`, `/`, `+` or `et`. If nothing follows the join
  word, the cross street is the next part, as in `Cnr Thomas Rd &,
  Kardan Blvd`. If the join word is in the next part, the line names
  three streets, which share a plural type: `Cnr Bloed, Boom And Vd
  Walt Streets` gives `Bloed`, `Boom` and `Vd Walt Streets`. A road number with one letter, such
  as `R37` or `N2`, counts as a street: `Cnr R37 & R555`.
- **At the start of a part**, with no join word after it: the first
  street is the part before, as in `Rizal St., cor. Lacson St.` or
  `623-631 FERNTREE GULLY RD (CNR SPRINGVALE RD)`.
- **Between the streets** (`A esq. B`, `A cor. B`, `A @ B`): the first
  street is before the word, and the cross street after it.

Lines that split no other way, and join two streets in their first
part (`A and B`, `A y B`, `A / B`), are tried as corners too. A slash
next to a short word is an abbreviation, not a corner: `S/N`, `C/`
(calle), `C/O`. `Corner` at the end of a part names a place, not a
corner: `Shop 53, Kyalami Corner, Chestnut Road`.

The lookup in `conflate` then needs OSM to have both streets near the
feature:

- The first street is tried as written (`Calle 5`), and then split
  into a street and a house number (`TAFT AVENUE` and `2340`).
- The cross street is tried as written, and then with words dropped
  from its end, until it names a street (`Zaragoza Street` in
  `Zaragoza Street Divisoria Tondo Manila`).
- A plural type is made singular and shared: `Cnr Lawes & High
  Streets` gives `Lawes Street` and `High Street`.
- A name without a type is tried with `Street`, `Avenue`, `Road`,
  `Drive` and `Boulevard`, if just one of these is found: `Moriones
  cor Nicolas Zamora Sts` gives `Moriones Street`.

With both streets found, the address has `addr:street`,
`addr:street:corner` and, if the line has one, `addr:housenumber`.
At a corner of three streets, `addr:street:corner` lists both cross
streets that OSM has nearby, separated by a semicolon, as OSM lists
several values: `Cnr Arum, Lee and Ring Roads` gives `Arum Street`
and `Lee Avenue;Ring Road`. On 2026-12-27, taginfo counted 3 such
values of `addr:street:corner`, all in Manila (`Tomas Pinpin
Street;Burke Street`).
If OSM lacks the cross street, a line with a house number still
gives `addr:street` and `addr:housenumber`, and a line without one
gives nothing.

### How we measured

- **All lines of the planet.** The lines of the published
  `conflated.parquet` of release 2026-12-09, as for Turkey.
- **A Gauteng run and a Philippines run.** The pipeline on the
  extracts of openstreetmap.fr: the South African province of Gauteng
  (OSM data of 2026-12-09) and the Philippines (2026-12-09). ATP
  features come from run `2026-11-28-13-32-35`, those in a bounding
  box around each region. Each region ran once with the rules of
  `main` (commit `41c7f1c`) and once with the new ones.
- **libpostal**, the same build as for Turkey, on the 53,335 planet
  lines that the new rule splits, with the country set.

### Results

On the planet, 53,335 lines now split into two streets. Before,
25,536 of them counted as corners and gave nothing, and 27,763 split
into nothing. 2,099 lines still count as corners without two
streets that could be told apart, such as `calle 76 49C esquina`.

| country | lines | corner before | unsplit before |
|---|---:|---:|---:|
| South Africa | 11,934 | 11,043 | 887 |
| Australia | 7,435 | 6,729 | 705 |
| Germany | 6,346 | 1 | 6,345 |
| United States | 3,090 | 635 | 2,452 |
| Turkey | 3,038 | 5 | 3,033 |
| Argentina | 2,503 | 526 | 1,977 |
| India | 2,452 | 28 | 2,424 |
| Great Britain | 2,348 | 283 | 2,065 |
| Mexico | 2,005 | 1,475 | 530 |
| Philippines | 1,956 | 1,808 | 148 |

Lines that join two names without a corner word are often no corner
at all, as most of the Turkish, Indian and British ones show:
`SEYHAN/ADANA` (district and province), `VILLAGE & POST OFFICE
CHAMIYALA`, `The Croft Retail & Leisure Park`. These find no streets
in OSM and give nothing, as before.

In the regional runs (`conflate.address: street lookups`):

| | Gauteng before | Gauteng after | Philippines before | Philippines after |
|---|---:|---:|---:|---:|
| street found | 3,866 | 6,730 | 342 | 958 |
| of these, with `addr:street:corner` | 0 | 2,858 | 0 | 597 |
| no such street nearby | 2,632 | 5,146 | 1,346 | 2,647 |
| several streets match | 1 | 2 | 2 | 11 |
| corner, nothing suggested | 5,363 | 359 | 1,842 | 61 |
| unsplit | 8,099 | 7,724 | 8,343 | 8,198 |

The other lookups did not change. Where the matched OSM feature has
its own `addr:street`, it names one of our two streets for 79% in
Gauteng (192 of 359 the same street, 90 our cross street) and for
88% in the Philippines (200 of 306, and 70). OSM may give either
street of a corner. Of the rest, many in Gauteng hold both streets
in `addr:street`, such as `Cnr Bierman Road & Brickfield Road`. In
the Philippines, 65 matched features have `addr:street:corner`, and
45 of these name one of our two streets.

Most corners that found no streets in OSM are split as written, but
ATP spells a street otherwise (`Osborn` for `Osborne Road`), or OSM
lacks the cross street (`Old Brits Rd`).

libpostal has no label for a cross street. Of the 53,335 lines, it
puts both streets into one road for 59% (`av saquarema 320 esq av
oceanica`), the first street alone for 11%, and no road for 14%.

### Three streets, road numbers and place names (#1200)

The rules for three streets, road numbers, `+` and place names named
`… Corner`, and the cross street of roads at a kilometre, came later
([#1200](https://github.com/brawer/osmdiffs/issues/1200)). We measured
them as before, on the lines of the published `conflated.parquet` of
release 2026-12-21, and in regional runs of Gauteng, the province of
Buenos Aires and Paraguay (OSM extracts of openstreetmap.fr of
2026-12-27, ATP run `2026-12-12-13-32-53`), each once with the rules
of `main` (commit `39e41d0`) and once with the new ones.

On the planet, the lines that count as corners without two streets
went from 1,867 to 971, and the lines that split into two streets from
44,520 to 45,376. Of the lines that counted as corners before, 514 now
split into two streets, most of them in South Africa (`Cnr R21 &
Nellmapius Drive`, `Cnr. Ascot + Lincoln Ave`, `Cnr Bultfontein,
Longholand and Lawson Street`), and 383 are no corner any more, but
a place named `… Corner`, such as `Thorns Corner` or `Shop 13,
Garsfontein Corner, 649 Vercueil Street`. 343 lines that split into
nothing before now name two streets, such as `R40 & Wille Street`,
and 561 corners split into other streets, mostly because a road
number is now the street, not a mall before it: `Diepsloot Mall Cnr R511 & 1st Avenue` gives `R511`
and `1st Avenue`, no longer `Diepsloot Mall` and `R511 & 1st Avenue`.
71 lines on a road at a kilometre now have a cross street, most in
Paraguay, Mexico, Brazil and the Dominican Republic.

In the Gauteng run, 151 more features got `addr:street:corner`, and
6 got `addr:street` and `addr:housenumber` from a line with a place
named `… Corner`. The road numbers are found by their `ref`, so `Cnr
R55 & Marais Ave` gives `Voortrekker Road` and `Marais Avenue`. 2
lines lost their address: `Corner Allandale Rd & M9, Kyalami` took
`Kyalami` for the cross street before, and OSM has no road `M9`
nearby. 17 corners of three streets found their middle street, and
13 of these have both cross streets, such as `Cnr Pitts Avenue, Main
And Begonia Roads`, which gives `Pitts Avenue` and `Main Road;Begonia
Road`. In the run of Buenos Aires, nothing changed. In Paraguay, 2
lines on a road at a kilometre found their cross street, both
right: `LAS RESIDENTAS ESQ. TTE. HERRERO KM 467` gives
`Las Residentas` and `Teniente Herrero`.

Lines with a house number on the cross street (`XICOTENCATL ESQUINA
MATAMOROS 114`) still give the first street and the cross street,
without the number, which stays in `address.unparsed`. Of the 539
planet lines like this, 108 were matched to an OSM feature with
`addr:street`. It names the first street for 22, the cross street
for 10, as in `Av. Ana de Viya esq. C/ Brasil 2`, and neither for 76.
Where the OSM feature has the number of the line, it is on the first
street 3 times, and on the cross street twice. That is too little to
say which street the number goes with.

### Not yet handled

- Streets that ATP misspells (`Osborn` for `Osborne Road`).
- Corners in Germany and the United States were measured on the
  planet only, without a regional run.
- Lines with a corner and a house number on the cross street
  (`PABLO SIDAR NORTE ESQ BENITO JUAREZ 7`), where the number goes
  with neither street. See the measurement above.
- A cross street whose type disagrees with OSM (`Cnr Voortrekker St &
  Merriman St` gives `Merriman Avenue`), which we haven't counted.

## No house number

### The format

Spain, Portugal, Italy and Latin America write that an address has
no house number:

```text
RUA MARECHAL DEODORO DA FONSECA, SN
Calle Mayor S/N
EN 125, S/N, PARQUE CAMPISMO - ESPICHE, ESPICHE
VIA PALMIRO TOGLIATTI SNC
Avda. Salobreña S/N-Pol. La Puchilla. Motril - Granada 18600
Via Roma Snc 1
```

`S/N` and `SN` stand for *sin número* (Spanish) or *sem número*
(Portuguese), and `SNC` for *senza numero civico* (Italian). Poste
Italiane writes a number after `Snc` for its post boxes: `Via Roma
Snc 1`, `Via Del Corallo Snc 27`.

OSM tags such a place
[`nohousenumber=yes`](https://wiki.openstreetmap.org/wiki/Key:nohousenumber),
"for explicitly stating that no house number is assigned to a
place". On 2026-12-11, taginfo counted 133,183 uses of
`nohousenumber=yes`.

### The rule

`src/matchers/address/nonumber.rs` runs after the corner rule and
before the general rules, for lines that say they have no house
number. The street is the text before `S/N` in its part of the line,
or the part before it if nothing precedes `S/N` there (`RUA X, SN`).
Whatever follows in the same part is left out of the street: `Plaza
Juan Carlos I` for `Plaza Juan Carlos I s/n Sector III` (#1201).
The line is left to the general rules if `S/N` is followed by a
join word or preceded by one (`Ruta 127 S/N y Coronel Antelo`,
`Blvd. Luis Encinas y Calzada García López S/N Col. La Quintas`),
which the corner rules handle, or if an `SN` or `S.N.` that starts
its part looks like initials or a survey number, as in India (`SN
Chetty Street`, `S.N. Banerjee Rd`, `SN 199 to 202`). A number sign
before `S/N` is dropped (`AV. CHANCAY NRO. S/N`).

In `conflate`, the street is looked up as any other, and the address
gets `addr:street` and `nohousenumber=yes`. If the street is a part of
its own and isn't found, the part before it is looked up instead, for
a village or district between the street and `S/N` (`Estrada
Nacional 204, Lagoa, s/n`). If OSM has no such
street, but it ends in a number that the general rules take for a
house number (`Carretera de Ojén 180, s/n`), the address gets that
number instead. Corner addresses that say `S/N` (`IRIGOYEN S/N ESQ.
TORNSQUIST`) lose the `S/N` from both streets, and get
`nohousenumber=yes` unless the line has a house number. Roads with a
kilometre already got it in #1190.

### How we measured

- **All lines of the planet.** The lines of the published
  `conflated.parquet` of release 2026-12-09, as for Turkey.
- **Three regional runs**, which ran `conflate` once with the rules of
  `main` (commit `570aba6`) and once with the new ones: Andalusia and
  south Italy, as for roads and kilometres, and Brazil's Sudeste
  region (Rio de Janeiro, São Paulo, Minas Gerais and Espírito Santo),
  from an earlier evaluation, whose street index was built before
  roads were indexed by their `ref`.
- **libpostal**, the same build as for Turkey, on the 21,929 planet
  lines that the new rule splits, with the country set.

### Results

On the planet, 21,929 more lines now give a street without a house
number. 18,556 of them split into nothing before. 3,116 split into a
wrong street and house number before, such as `EN` and `125` for
`EN 125, S/N`, or `Via Mulini Snc` and `1` for a post box. 257
counted as corners before (`Calle ramon y cajal s/n`). Corners that
say `S/N` now lose it from their streets (386 lines). No other line
changed.

| country | lines | unsplit before | split otherwise before |
|---|---:|---:|---:|
| Italy | 6,046 | 3,739 | 2,307 |
| Spain | 5,661 | 5,496 | 165 |
| Portugal | 3,900 | 3,586 | 314 |
| Brazil | 3,138 | 2,883 | 255 |
| Mexico | 2,510 | 2,253 | 257 |

In the regional runs (`conflate.address: street lookups`):

| | Andalusia before | after | south Italy before | after | Sudeste before | after |
|---|---:|---:|---:|---:|---:|---:|
| street found | 4,852 | 5,312 | 10,773 | 11,670 | 10,343 | 10,529 |
| of these, with `nohousenumber=yes` | 1 | 466 | 170 | 1,070 | 343 | 532 |
| no such street nearby | 7,776 | 8,509 | 7,919 | 8,368 | 22,386 | 24,149 |
| several streets match | 29 | 35 | 131 | 138 | 184 | 202 |
| unsplit | 3,885 | 2,686 | 6,018 | 4,665 | 5,296 | 3,329 |

Before, `nohousenumber=yes` came only with a kilometre. Where the
matched OSM feature has its own `addr:street`, the street of the new
addresses is the same for 46 of 77 in Andalusia, 61 of 86 in south
Italy and 19 of 27 in the Sudeste. Most of the others name a nearby
street (`Calle Hortensia` for `C/ DEL GAS S/N`), or spell the same
street otherwise in OSM (`Avenida de Medina Azahara`, `Avenida Otávio
Tasca`).

libpostal takes `S/N` for a house number in 63% of the 21,929 lines.
It gives the same street as ours for 58%, and keeps `S/N` and what
follows in the road for 28% (`av. lacerda agostinho sn area de
virgem santa botafogo`).

### Post box numbers (#1201)

`poste_italiane_postboxes_it` gives 1,879 of its 25,465 post boxes
(run `2026-12-19-13-33-01`) with `Snc` and a number: `1` for 1,254
of them, `2` for 200, up to `58`, and `0` for 7. The number isn't
the box's own identifier, which the spider puts in `ref` (`G7560001`),
nor does it count the boxes at a place: two boxes in Roma at the
same point are both `Viale degli Eroi di Cefalonia Snc 1`, while two
in Poggio Bustone are `Via Francescana Snc 1` and `Snc 2`. Poste
Italiane's map API gives nothing else about it.

OSM has no key for it. On the
[wiki](https://wiki.openstreetmap.org/wiki/Tag:amenity%3Dpost_box),
`ref` is the number on the box's plate, and `post_box:apertures`
counts its slots (3,483 uses on taginfo, 2026-12-21). taginfo counts
1 use of `post_box:count` and none of `post_box:number`, and none of
the spider's refs in OSM.

Rather than drop the number, a feature tagged `amenity=post_box`
gets it in `post_box:ref`, a key of our own: `post_box:ref=1` for
`Via Roma Snc 1`. Other post box properties live under `post_box:`
(`post_box:type`, `post_box:apertures`), and taginfo counts 2 uses
of `post_box:ref`. We avoided these keys:

- `ref`, which the spider fills with the box's own identifier.
- `ref:post_box`, since `ref:*` names the body that issued an
  identifier (`ref:IFOPT`), and on a post box it would read as
  another `ref`.
- `addr:post_box` (2 uses) and `addr:postbox` (932), which hold the
  post office box of an address (`BP 80836`, `CP 4304`, `PO Box
  524`), not a number on a post box.

The number counts as understood, for post boxes and other features
alike, and no longer shows up in `address.unparsed`.

### More after `S/N`, and places before it (#1201)

On the planet lines of release 2026-12-09, 1,603 lines that split
into nothing before now give a street without a house number: 845 in
Spain, 251 in Brazil, 198 in Italy and 197 in Mexico. Most have a
place, a unit or a building after `S/N`: `AVDA. LA PROVINCIA, S/N
ALICANTE`, `Av. Patria S/N Loc. 2 Zona E Col. Country Club`, `C/
Arenal S/N CC Carrefour, Local 19`. 43 lines that gave a corner
before now give the street before `S/N`, nearly all of them between
two streets (`Av. Ocampo s/n entre Mariscal y Abel Ramirez`), which
the corner rule took for a corner of `Av. Ocampo s/n entre Mariscal`.
14 lines lose a number sign from the street (`Aquiles Serdan Num.
SN`). The street of the other 18,791 lines stays the same. 352 lines
have a part before the street to look up if the street isn't found.
In what isn't used, words such as `S/N` before the rest are now left
out: `Sector III` rather than `S/N Sector III`.

## What we didn't parse

### The question

Once an address is found, which parts of the line went into none of
its tags? `Hauptstrasse 5, 2. OG` gives `addr:street` and
`addr:housenumber`, but drops `2. OG` (second floor). For stats,
for debugging, and later for a warning that shows the line in the
web app, `conflated.parquet` now has `address.line`, the line itself,
and `address.unparsed`, the parts of it that we didn't use, as run
lengths in Unicode code points that alternate between used and
unused text.

### The rule

`src/matchers/address/unparsed.rs` takes the line, the slices of it
that the lookup used, and the values of the feature's
`addr:postcode`, `addr:city`, `addr:state`, `addr:province`,
`addr:district`, `addr:suburb`, `addr:neighbourhood`, `addr:county`
and `addr:country`. The lookup in `conflate` uses:

- the street and the house number;
- the road and the kilometre;
- the street of an address with `S/N`;
- for a corner, the first street, and as many words of the cross
  street as were needed to find it: `General Luna` of `General Luna
  Ermita`;
- for a Turkish address, the neighbourhood, if OSM has it nearby.

What is left is split at commas, semicolons, brackets and the used
slices. A part counts as understood if it has nothing but
punctuation, words that only mark other parts (`No.`, `nº`, `S/N`,
`Km`, `Cnr`, `&`, `esq.`, `Mah.`, `д.`, `г.`), and values of the tags
above, in any letter case; or if it is a country name, such as
`South Africa`, `Suisse` or `USA`. A value of the tags only counts
as a whole part or as words of it: with `addr:city=Evaton`, the part
`Evaton Mall` stays unparsed, but `8001 Zürich` is understood with
`addr:postcode=8001` and `addr:city=Zürich`.

The rest goes into `address.unparsed`. Without a one-line address
(`addr:street` and `addr:housenumber` apart), `address.line` is null
and `address.unparsed` empty. Addresses that aren't found have no
`address` at all, as before; their lines are counted, by outcome, in
`conflate.address: street lookups`.

### How we measured

The six regional runs of the sections above, with `conflate` built
from the branch of this change, on top of commit `5a5a291` (the
`S/N` rule): Switzerland (OSM data of 2026-10-20), Andalusia
(2026-12-07), south Italy (2026-12-11), Brazil's Sudeste region,
Gauteng (2026-12-09) and the Philippines (2026-12-09). The counts
are the new `line_clean` and `line_unparsed` of `conflate.address:
street lookups`; the examples come from `conflated.parquet`. Found
addresses are unchanged.

### Results

| region | found | from a line | clean | share clean |
|---|---:|---:|---:|---:|
| Switzerland | 43,874 | 34,970 | 33,094 | 95% |
| south Italy | 11,670 | 11,549 | 10,399 | 90% |
| Andalusia | 5,312 | 5,245 | 4,589 | 87% |
| Brazil Sudeste | 10,529 | 9,198 | 5,842 | 64% |
| Gauteng | 6,730 | 6,340 | 2,366 | 37% |
| Philippines | 967 | 967 | 278 | 29% |

What is left, from the most common:

- **Postcodes and places without tags of their own.** Most spiders
  that give `addr:full` give no `addr:city` or `addr:postcode`:
  `8200 Schaffhausen` in `Weiherweg 1, 8200 Schaffhausen,
  Switzerland`, `Bedworth Park, Vereeniging, Gauteng, 1939` in
  Gauteng, `SP 12710-080` and `Centro` in Brazil, `Ermita` and
  `Brgy. 4` in the Philippines. This is most of the unparsed parts
  in Gauteng and the Philippines.
- **Units.** `Shop 22`, `Shop L48` (Gauteng, 31% of lines), `LOJA 01`,
  `SALA 07` (Brazil, 11%), `Local 3`, `Bajo` (Andalusia), `Ground
  Floor` (Philippines). OSM would put these in `addr:unit` or
  `addr:floor`. Units now go to `addr:unit`; see "Units" below.
- **Names of buildings and malls**, before or after the street:
  `Evaton Mall`, `Eastgate Shopping Centre`, `Edif. Nadal`.
- **Notes.** `[CLOSED, ATM available]` in the Philippines, `ENI
  Station pv.55051` and `Stazione ESSO` in Italy.
- **Poste Italiane box numbers**, which the `S/N` rule drops:
  `Snc 1` in `Via Gela Snc 1` (378 in south Italy). These now count
  as understood (#1201).
- **A cross street's type that OSM doesn't have.** `Cnr Voortrekker
  St & Merriman St` leaves `St` if OSM calls the cross street
  `Merriman Avenue`, which the lookup found as `Merriman` with
  another type.

### Not yet handled

- Postcodes now go to `addr:postcode`, and names of places around the
  feature, including its country in any language that OSM knows,
  count as understood; see "Postcodes and places" below. Filling
  `addr:city` is left to #1188.
- Floors now go to `addr:floor`, and units to `addr:unit`; see
  "Floors" and "Units" below.

## Units

### The format

Shops in malls, offices and units on industrial estates give their
unit before or after the street: `Shop 22, Evaton Mall`, `Shop L48`,
`Unit 7`, `123 Main St Ste 100`, `LOJA 01`, `SALA 07`, `Local 3`,
`ul. Długa 12 lok. U1`. In the planet lines of release 2026-12-09, a
regex for `shop`, `unit`, `suite` or `ste` followed by a number
matches 131,009 lines, most in the US, Great Britain, South Africa
and Australia; `loja`, `sala`, `lj` and `box` match 6,755 (2,897 in
Brazil), and Spanish `local` 3,062
([#1197](https://github.com/brawer/osmdiffs/issues/1197)). OSM tags
the unit as
[`addr:unit`](https://wiki.openstreetmap.org/wiki/Key:addr:unit).

### The rule

`src/matchers/address/unit.rs` looks for a unit word followed by a
unit number, outside the street and house number that the line was
split into. The words are `Shop`, `Shops`, `Unit`, `Units`, `Suite`,
`Ste`, `Space`, `Spc`, `Flat`, `Room`, `Apartment`, `Loja`, `Lojas`,
`Lj`, `Sala`, `Salas`, `Local`, `Locales`, `Lok` and `Lokal`, in any
letter case, with or without a dot, and optionally with `No.`, `nº`
or `#` before the number. A unit number has a digit (`22`, `L48`,
`100-B`, `L47-L47A`, `0.13A`, `217/219`) or is one capital letter
(`Unit B`); ordinals such as `2nd` are floors. Several numbers joined
by `&`, `+`, `/`, `and`, `e`, `y` or `i` are several units (`Shop
No. 7 & 8`, `LOJA 2013 E 2014`). The number may also be glued to the word
(`LJ14`, `Loja3`, `lok.10U`, `Unit#004`).

`addr:unit` is the unit with its word, in one spelling per word and
language: `Shop 22`, `Shop L48`, `Suite 100` for `Ste 100` or `Suite#
100`, `Loja 01` for `LOJA 01` or `Lj.01`, `Sala 07`, `Local 3`,
`lok. U1` for `lokal U1`, and `bureau 8` in Québec
([#1294](https://github.com/brawer/osmdiffs/issues/1294) for the US
and Canada, [#1301](https://github.com/brawer/osmdiffs/issues/1301)
elsewhere). With only the number, a data user can't tell a shop from
a suite or a room, and can format the address only as `#22`; the
[`addr:unit`](https://wiki.openstreetmap.org/wiki/Key:addr:unit) wiki
page allows the value as written locally. Each spelling is the most
common one in taginfo's `addr:unit` (2026-12-28): `Loja` 1,525 against
`loja` 35, `Sala` 262 against 16, `Local` 583 against 108 (and `LOCAL`
26), `Flat` 368 against 22, `Shop` 1,454 against 17. Polish and
Québec units are rare in OSM (`lokal` 12 against `lok.` 4, `Bureau` 6
against `bureau` 4), so they follow the local convention, as the lines
of AllThePlaces write them: `lok.`, and `bureau` in lowercase as French
writes `rue`. A bare unit, such as `#100` or `401 Main St 200` in the
US, keeps only its number.

Several units go into one value, separated by `;`, as OSM separates
values, each with its word: `Shop No. 7 & 8` gives `Shop 7;Shop 8`,
`LOJA 2013 E 2014` gives `Loja 2013;Loja 2014`, and `Locales 3 y 4`
gives `Local 3;Local 4`. Repeats are dropped, compared on the number,
and the form with the word wins: `Ste 100, #100` gives `Suite 100`. A
`/` inside a number stays, as in `Shop 217/219`, since it may be one
unit or two. The unit counts as understood for `address.unparsed`. If
the feature has `addr:unit` of its own, that one is kept, and the
line's unit counts as understood only if all its numbers are in ATP's
`addr:unit` (`4` or `Shop 4`, `7;8`, in any letter case). Otherwise it
stays unparsed, so that the mismatch shows, and `unit_atp_other` in
`conflate.address: street lookups` counts it.

ATP's own `addr:unit` gets its word in the same spelling, both in the
`address` column (which then carries it also when ATP's address came
pre-split, without a line) and in the OSM-ready tags of
`conflated.pmtiles`: `Ste. 100` gives `Suite 100`, `Shop No. 7 & 8`
gives `Shop 7;Shop 8`, and `#5 & 6` gives `5;6`
([#1207](https://github.com/brawer/osmdiffs/issues/1207),
[#1301](https://github.com/brawer/osmdiffs/issues/1301)). A
value with more than its units, such as `Level 2, Shop 5` or `Suite
100 Westfield`, is kept as written, so that a floor or a building's
name isn't dropped; so is one without a unit word (`100`, `L48`). A
value that is neither unit numbers nor units with their word gets the
warning `unparsed_unit` in the tiles' `warnings`.

Most of OSM's own `addr:unit` values are bare numbers (taginfo counts
about 78,613 `A` against 2,273 `Suite A`, `Unit A` or `Apartment A`).
When `addr:unit` edits are suggested, `22` in OSM and our `Shop 22`
should therefore count as the same unit, compared on the number, not
as a difference; nothing compares them yet.

In `conflated-20261209-f8054c87.parquet`, only 938 features of 19
spiders have an `addr:unit` of their own (spiders mostly leave the
unit in the line). 709 are unit numbers already (`ptv_fi` in Finland
gives 788 of all, mostly a staircase letter: `A`, `B`), 76 lost their
word or `#` until #1301 (`Suite 100`, `Unit A`, `#5 & 6`, mostly
`city_electric_supply` in Canada and `bambu` and `keke` in the US),
and 153 get the warning: 131 from `ptv_fi` (`rak. 3 B-porras`,
building and staircase, `A 2`, `A-ovi`), and a few such as `Floor 23`,
`Bay 120`, `Building 2 Suite 300`, `ste b` (a lowercase letter, which
a line's unit doesn't take either) and `Suites A9 A10`.

Left out on purpose, although `split.rs` skips them when splitting:
floors and levels (`Level 2`, `Piso 1`), which would be `addr:floor`;
blocks and lots (`Manzana 054`, `Quadra 07`, `Lot 5`), which are parts
of the address of their own; `Box`, mostly a post box; `Store 1234`,
the number of a store in its chain; `SH 7`, a state highway; `RM`,
both a Texas ranch-to-market road (`2101 RM 1431`) and a British
postcode area (`RM13 9BH`); and `Apt`, both an airport (`Madrid Apt
T1`) and a Turkish apartment building (`Özçakır Apt. A`).

The split wins over the unit: in `SHOP 50 HOOF STREET`, if the split
took `50` for the house number, there is no unit. In Australia's
`Unit 1/89 Norseman Approach`, the unit is `1` and the house number
`89`.

### How we measured

Without a regional run: the rule was run on all 1,552,492 lines of
the planet's ATP release 2026-12-09 that the splitting leaves
unsplit, as a check of what it takes for a unit. It finds a unit in
50,208 of them (20,505 in Great Britain, 12,323 in South Africa,
4,455 in Australia, 4,402 in India). Of 100 drawn at random, 99 were
right; the wrong one, `Via La Sala 123/b` in Italy, is a street named
after a hall, and lines like it stay unsplit, since `split.rs`
doesn't take a number after `Sala` for a house number. The change in
`line_clean` on the regional runs is still to be measured.

## Floors

### The format

Shops in malls and offices give their floor before or after the
street: `Hauptstrasse 5, 2. OG`, `Ground Floor, Yas Mall`, `Shop 264,
Level 2 Westfield Liverpool`, `G/F SM City Clark`, `1er étage`,
`Calle Uria 13 Bajo`, `Av. Paulista, 1000, 2º andar`, `Kat: 2`
([#1196](https://github.com/brawer/osmdiffs/issues/1196)). Most are
English and in India: `Ground Floor` alone starts about 18,000 of the
planet's unsplit lines there.

### Which tag

OSM has two keys for a floor.
[`addr:floor`](https://wiki.openstreetmap.org/wiki/Key:addr:floor) is
"the floor where an address feature is located, using locally used
method of indicating specific floor", when the floor is part of the
address. [`level`](https://wiki.openstreetmap.org/wiki/Key:level) is
the floor in the building's indoor model, counted from `0` for the
ground floor, whatever the building writes; `level:ref` then gives
the floor as written in the building, which, says the wiki, "will
usually have the same value as addr:floor".

We use `addr:floor`, because what we parse is an address, as the
source wrote it, and not a floor plan. Turning `2nd Floor` into a
`level` would need each country's way of counting floors: it is
`level=1` in New York, Tokyo or Moscow, where the ground floor is the
first, but `level=2` in London or Sydney, and Indonesia and Vietnam
count both ways. A wrong guess would invent data. The AllThePlaces
spiders that give a floor agree: the Finnish ones (`apteekki_fi`,
`kirkanta_fi`, `ptv_fi`, `helsinki_servicemap_fi`) write the number
as written to `addr:floor`, with comments that it is "never OSM
level", since Finland counts the ground floor as the first; `oporto_au`
and `chicken_treat_au` copy the source's floor to `addr:floor` too.
A code search found no spider that sets `level` for a floor.

On taginfo (2026-12-12), `addr:floor` is on 4.7 million features,
but 4.3 million of them are from Taiwan's address import
(`addr:TW:dataset`); `level` is on 2.5 million, more often with
`shop` (358k against 53k) and `amenity` (484k against 58k). The
`level` values of shops are mostly in indoor-mapped malls and
stations, which a one-line address can't give. For ground floors,
`addr:floor=0` (26,907) is more common than `G` (15,598) or `EG`
(569), so a ground floor is `0`; basements are `-1` (1,552), as
`B1` (24,422, mostly Korea and Japan) would need the local form.

### The rule

`src/matchers/address/floor.rs` looks for a floor outside the street,
house number and units that the line was split into. It knows:

- a number before a floor word: `2nd Floor`, `1st Flr`, `3rd Level`,
  `Second Floor`, `2. OG`, `3.OG`, `2. Stock`, `1er étage`, `2ème
  étage`, `2º andar`, `2do piso`, `Segundo Piso`, `1° piano`, `Primo
  Piano`, `1.Kat`, `2. UG`;
- a floor word before a number: `Floor 3`, `Level 2`, `Lvl. 3`,
  `Planta 2`, `Planta -1`, `Piso 3`, `Kat: 2`, `Kat:2`, `Sótano 2`;
- ground floors: `Ground Floor`, `Gr Floor`, `Grd. Flr`, `Ground
  Level`, `Level G`, `G/F`, `EG`, `Erdgeschoss`, `RDC`,
  `Rez-de-chaussée`, `Planta Baja`, `Bajo` after a house number or
  `S/N`, `Térreo`, `Piso Térreo`, `Piano Terra`, `Zemin Kat`;
- basements: `Basement`, `Lower Ground Floor`, `UG`,
  `Untergeschoss`, `Sótano`, `Subsolo`, `Sous-sol`, `Bodrum Kat`,
  `B1F`;
- the floors of Hong Kong, China and Japan in Latin letters: `2/F`,
  `4F`, `B2F`;
- several floors, joined by `&`, `and`, `y`, `e` or `et`: `Ground &
  1st Floor` gives `0;1`.

`addr:floor` is the number as written: `2nd Floor` is `2` in every
country. Ground floors are `0` and basements `-1` (or `-2` for `2.
UG` and `B2F`). Floors of several parts of a line go into one value,
separated by `;`, without repeats. The floor counts as understood
for `address.unparsed`. If the feature has `addr:floor` of its own,
that one is kept, and the line's floor counts as understood only if
ATP's names all its numbers (`2`, `2;3`, or `2nd Floor` for `2. OG`).
Otherwise it stays unparsed, and `floor_atp_other` in
`conflate.address: street lookups` counts it. `floor` counts the
addresses with a floor in their line.

Left out on purpose: `Upper Ground Floor` in India, which lies above
a `Lower Ground Floor` but is numbered in different ways;
`Mezzanine`; a bare `UG`, `OG` or `PB` (`Units UG 32`, Punjab's `PB`,
post boxes `PB NO.13`); a number before a floor word without an
ordinal ending, as `Unit 5 Floor`; and `4F` right after `No:`, `#` or
a `/`, which in Turkey is a house number (`No:55F`, `No:4/54F`).

### How we measured

As for units, without a regional run: the rule was run on all
1,552,492 lines of the planet's ATP release 2026-12-09 that the
splitting leaves unsplit. It finds a floor in 31,353 distinct lines
(16,008 in India, 7,753 in Japan, 2,049 in China, 669 in Malaysia, 640
in the Philippines, 503 in Great Britain, 498 in Turkey, 440 in Hong
Kong). Of 100 drawn at random, 99 were right. The wrong one, `Ground
First & First Floor` in India, is garbled in the source, and gave
`1` without the ground floor. A first sample showed `No:55F`, Turkish
house numbers, taken for floors, which the rule now skips. The change
in `line_clean` on the regional runs is still to be measured.

### Not yet handled

- Floors in Chinese, Japanese and Korean script: `4楼`, `1樓`, `2階`,
  `地下1階`, `5층`. These are about 16,700 unsplit lines, but the
  splitting doesn't find their streets yet, so the floor would not
  show.
- Spanish floor and door together, as in `Calle Mayor 5, 2º Izda.`
  (door on the left of the second floor), which would also need
  `addr:door`; and `entresuelo` and `principal`, the floors that some
  Spanish buildings have between the ground floor and the first.
- Finnish `2. krs` and Swedish `vån`; the Finnish spiders already set
  `addr:floor` themselves.
- `level`, for features that have none in OSM: this would need a
  table of how each country counts floors.

## Postcodes and places

### The format

Most of what `address.unparsed` held in release 2026-12-09 was
postcodes, cities, districts and states that the spider gives only
inside the line, mostly in `addr:full`, without tags of their own
([#1198](https://github.com/brawer/osmdiffs/issues/1198)). Of its
571,680 unparsed parts, the most common were `London` (14,271), `ТІЛЬКИ
ДЛЯ МЕШКАНЦІВ` (9,899, "residents only" at Ukrainian parcel lockers),
`Москва` (4,105), `під'їзд №1` (an entrance), `Санкт-Петербург`,
`Birmingham`, `г Москва`, `33000 Bordeaux`, `Washington`, `Greater
London` and `Московская область`. Other examples: `8200 Schaffhausen` in `Weiherweg 1, 8200
Schaffhausen, Switzerland`; `Bedworth Park, Vereeniging, Gauteng,
1939` in Gauteng, a suburb, a town, a province and a postcode;
`Presidente Prudente, SP 19013-380` and `Rio de Janeiro - RJ,
20765-000` in Brazil, a city, a state code and a postcode (CEP);
`Ermita, Manila` and `Brgy. 4` in the Philippines.

### Postcodes

`src/matchers/address/postcode.rs` knows the postcode formats of 84
countries, adapted from the `zip` patterns of Google's address
metadata (libaddressinput): four digits in Switzerland, South Africa,
Austria or Australia, five in Germany, Spain or Italy, `NNNNN-NNN` in
Brazil, `NN-NNN` in Poland, `NNN NN` in Czechia and Sweden, `NNNN AA` in
the Netherlands, `A9A 9A9` in Canada, the six shapes of British
postcodes, and so on. A line is searched only for the formats of the
country that the feature lies in, so `1234` is a postcode in Zürich
but not in Berlin. The postcode has to be a whole token, outside the
street and house number: no letter or digit may touch it, so `8001`
isn't found in `18001` or `8001a`. A country prefix (`CH-8001`,
`D-10115`, `B-9150`) is part of the postcode's text, but not of its
value, and so is the dot of a Brazilian CEP written `04.559-000`. A number after a word that marks a post box, a plot or a house
number is skipped: `PF 1403` and `Postfach` (Switzerland), `P.O. Box`,
`BP`, `Case postale`, `Apartado`, `Erf 5219` (a plot in South Africa),
`Lot`, `Stand`, `No.`, `Nr.`.

The postcode goes to `addr:postcode`, in the country's canonical form
(`20765-000` for `20765000` in Brazil, `1234 AB` for `1234ab` in the
Netherlands, `SW1A 1AA` for `sw1a1aa`), and counts as understood. If
the feature has an `addr:postcode` of its own, that one stays, and
the line's counts as understood only if it is the same; otherwise it
stays unparsed, as for units and floors, and `postcode_atp_other` in
`conflate.address: street lookups` counts it. A line with two
different postcodes, such as `Nos. 3087 & 3088` (two units in Manila),
gets neither. The OSM-ready tags of `conflated.pmtiles` take
`addr:postcode` from the `address` column if ATP has none, like
`addr:unit` and `addr:floor`.

### Places

A part of the line, or some of its words, counts as understood if it
is the name of a place around the feature. `conflate` looks in three
places, only for lines that have something left after the street,
units, floors, postcodes and the feature's own tags:

- **The admin-unit table** (`docs/notes/2026-12-12-admin-units.md`):
  every area that contains the feature, boundaries and `place` areas
  alike, with all of its names: `name`, `name:<lang>`,
  `official_name`, `alt_name`, `short_name`, `old_name` and so on, and
  for states and provinces their `ref` or `ISO3166-2` code (`SP`,
  `RJ`, `NSW`). This gives the municipality, district, state and
  country. Since a country is a unit too (`admin_level=2`), its name in
  every language that OSM has counts, so the short list of country
  names in `unparsed.rs` is only a fallback.
- **A new place-name index**, `osm-places.table`, of OSM's place
  nodes. Many cities and towns are only nodes in OSM, with no area:
  `Pretoria`, `Johannesburg`, `Sandton`, `Randburg` and `Germiston` in
  Gauteng are all `place=city` or `place=town` nodes, and their
  municipalities have other names (`City of Tshwane`). `prune` collects
  the named `place=city`, `town`, `village`, `hamlet`, `suburb`,
  `quarter`, `neighbourhood` and `borough` nodes while it reads the
  nodes anyway, and `import_osm.streets` writes them as a
  `StreetTable`, with the [match keys](2026-12-12-admin-units.md#names)
  of all their names, one row per distinct key. Cities and towns are
  kept in S2 cells of level 9, about 18 km across, and the rest in
  cells of level 12, about 2 km. A lookup takes the feature's cell and
  the eight around it at both levels, so cities and towns are found
  within at least 18 km, and villages and suburbs within 2 km.
- **The neighbourhood-name index**, within about 1 km:
  `place=neighbourhood`, `quarter` and `suburb` nodes, and the
  `addr:neighbourhood` of OSM's features.

Words are compared by their match keys, so case and accents don't
matter (`PRETORIA`, `Sao Paulo`). The longest run of words that names
a place is taken first, up to six words: `Rio de Janeiro RJ` is `Rio
de Janeiro` and `RJ`, and `Mooca - São Paulo/SP` is `Mooca`, `São
Paulo` and `SP` (a `/` splits words, except in `S/N`). Two small
rules help: an abbreviated `обл` or `р-н` after a name stands for
`область` or `район` (`Московская обл`), `Jd.`, `Pq.`, `Vl.`, `Res.`
and `Conj.` before a name stand for `Jardim`, `Parque`, `Vila`,
`Residencial` and `Conjunto`, as Brazilian neighbourhoods (*bairros*)
are often written, and a trailing `City` may be left out (`Makati
City` for OSM's `Makati`). `Brgy.` and `Barangay`,
before the name of a barangay in the Philippines, and `CEP` and `C.P.`,
before a postcode, are syntax words. As for the feature's own tags,
places only count as whole words: `Evaton Mall` and `Rosebank Mall`
stay unparsed, although Evaton and Rosebank are places.

`line_place` in `conflate.address: street lookups` counts the lines
in which at least one place was recognised.

### How we measured

The four regional runs of #1194 again, with the ATP run of
2026-12-05 and the extracts of Switzerland (OSM data of 2026-10-20),
Brazil's Sudeste region (2026-11-05), Gauteng (2026-12-09; ATP's
features of all South Africa, of which only those in Gauteng find a
street) and the Philippines (2026-12-15). Each was run on `main`
(commit `06aea1b`), with postcodes and the admin-unit table only, and
with this change in full. Found addresses are the same in all three.

### Results

Lines of found addresses that are clean, that is, have no unparsed
parts:

| region | from a line | before | postcodes and admin units | also place nodes |
|---|---:|---:|---:|---:|
| Switzerland | 35,969 | 33,794 (94.0%) | 35,391 (98.4%) | 35,492 (98.7%) |
| Brazil Sudeste | 13,379 | 10,017 (74.9%) | 11,435 (85.5%) | 11,613 (86.8%) |
| Gauteng | 6,841 | 2,676 (39.1%) | 3,070 (44.9%) | 3,483 (50.9%) |
| Philippines | 991 | 286 (28.9%) | 460 (46.4%) | 520 (52.5%) |

The last column also has the smaller rules above (`/`, `City`,
`Brgy.`, `Jd.`, country prefixes and post boxes). `addr:postcode` was
filled from the line for 1,527 addresses in Switzerland, 767 in Brazil, 636
in Gauteng and 18 in the Philippines; only 26 lines in all had a
postcode that differed from ATP's own.

Where the matched OSM feature has an `addr:postcode`, it is the same
as ours for 135 of 142 in Switzerland, 71 of 97 in Brazil and 32 of
65 in Gauteng. In the samples we looked at, the line's postcode was
read right, and it was the data that differed: in Brazil, 5 of the 25
are the same code formatted otherwise in OSM (`25975550`, `22051`),
and most others a neighbouring CEP (`32689-898` against `32689-895`);
South Africa has separate codes for street addresses and post boxes,
and the line and OSM often disagree on which one a place has.

We looked at a random sample of 25 parts that became understood, in
each region. They were postcodes (`8200`, `SP 09972-260`, `0081`),
municipalities (`Lausanne`, `Contagem - MG`), suburbs and towns that
OSM maps as nodes (`Sandton`, `Soweto`, `Blue Hills`, `Arcadia`),
barangays (`Brgy. Gulod Malaya`, `Poblacion Ilawod`), states
(`Gauteng`, `Metro Manila`) and countries. The only wrong ones we
found, there and among the lines whose unparsed parts changed, were
numbers after `PF` (Postfach) and `Erf` taken as postcodes, which the
list of words above now prevents. A few lines (45 in Switzerland, 22
in Gauteng, 17 in Brazil and 4 in the Philippines) have a different
unparsed part than before, in every case because the postcode was cut
out of it and the rest wasn't recognised: `6460 Altdorf` became
`Altdorf`, and `Brakpan 1552 Johannesburg` became `Johannesburg`,
whose city node is more than 18 km from Brakpan.

For the planet, taginfo counts about 4.5 million place nodes of these
kinds (2.0 million hamlets, 1.7 million villages, 470,000
neighbourhoods, 155,000 quarters, 143,000 suburbs, 103,000 towns and
12,000 cities). The extracts took 47 to 54 bytes per node (Philippines:
58,627 nodes in 80,405 rows and 2.9 MB), so the planet's
`osm-places.table` should be about 230 MB, and its temporary
`osm-prune.place-nodes` a little larger. `build` logs it as `built
place-name index`.

### Compared with libpostal

[libpostal](https://github.com/openvenues/libpostal) parses an address
line into labelled parts with a statistical model trained on OSM and
OpenAddresses: `road`, `house_number`, `postcode`, `suburb`, `city`,
`state`, `country`, `house` (the name of a building or venue) and so
on. It doesn't know what is around the feature: it labels words by
their position and form in the line. We built it from its latest
commit (of 2025-12-06) with its 1.9 GB of model data, and ran its
parser, with the country set, on the 57,180 lines of the four regional
runs above whose address was found.

**Postcodes.** Where both find one, they agree on 1,519 of 1,522
lines in Switzerland, 654 of 656 in Brazil, 600 of 608 in Gauteng and
all 14 in the Philippines. The differences are libpostal's mistakes:
it keeps the prefix of `CH-3001`, and takes South African farm
numbers such as `Leeuwpoort 113-Ir` or the block `Qda.02` for
postcodes. libpostal finds a postcode where we don't, and the feature
has no `addr:postcode` of its own, on 9 lines in Switzerland, 16 in
Brazil, 49 in Gauteng and 1 in the Philippines. Many of these are
wrong: house numbers on Brazilian highways (`ROD.PRESIDENTE DUTRA KM
17.5, 17869`), `20Uhr` in an opening time, `Brgy.161`. Most of the 49
in Gauteng are from spiders that pad the postcode with a zero (`02499`
for 2499), which we leave unparsed. We find a postcode where libpostal
doesn't on 5 lines in Switzerland, 111 in Brazil (mostly CEPs without
a hyphen, `18683430 LENCOIS PAULISTA`), 28 in Gauteng and 4 in the
Philippines. So for postcodes, the country formats do at least as well
as libpostal, with fewer false ones.

**What is left.** Of the parts that stay unparsed with this change,
libpostal labels most as `house` or `road`: venue names (`Eastgate
Shopping Centre`) and the street types of corners that OSM spells
otherwise. It labels a place (`city`, `suburb`, `state` or `country`)
on 82 of 499 parts in Switzerland, 610 of 1,978 in Brazil, 730 of
4,310 in Gauteng and 91 of 666 in the Philippines. In samples of 20,
about two thirds of these in Brazil and a third in Gauteng are real
places that our lookup didn't find: Brazilian *bairros* (`Cidade
Centenário`, `Parque Paulistano`, `Jacarepaguá`) and South African
suburbs (`New Doornfontein`, `Soshanguve`), which OSM doesn't have
near the feature, or has with another name. The rest are malls and
business parks taken for suburbs (`Rynfield Business Park`, `Hatfield
Plaza`, `Soshanguve BB Mall`), unit words taken for cities (`LOJA`),
notes (`Sa./So. ab 18Uhr`) and farm names. So libpostal would mark
more lines clean, but also many wrongly, which `address.unparsed` is
meant to show. Because it labels by position, it also can't say how
OSM spells the place, which filling `addr:city` will need (#1188).

**House numbers**, as a side note: where both split a house number,
libpostal's is the same as ours on 35,539 of 35,635 lines in
Switzerland, 3,634 of 3,733 in Gauteng, 377 of 389 in the Philippines
and 11,151 of 12,469 in Brazil.

libpostal could still help where OSM has no data, for example to tell
a venue name from a place among what is left. But its model needs
about 2 GB of data, a large addition to the container for that.

### Not yet handled

- **Names of malls and buildings**: `Eastgate Shopping Centre`,
  `Rosebank Mall`, `Migros Einkaufszentrum`. These are now most of what
  is left in Gauteng. They could be matched against the names of OSM
  features nearby.
- **A cross street's type that OSM doesn't have**, as before:
  `Street`, `Road` and `St` are the most common leftovers in Gauteng
  (`Cnr Voortrekker St & Merriman St` for OSM's `Merriman Avenue`).
- **Notes** such as `CLOSED`, `OPEN` and `ATM available` in the
  Philippines, `See B`, `Seiteneingang` or `Sa./So. ab 18Uhr` in
  Switzerland.
- **Places farther away**, such as a city more than 18 km from the
  feature, or written otherwise than OSM writes any of its names. A
  bilingual name such as `Biel/Bienne` could get a match key for each
  of its parts.
- **Filling `addr:city`, `addr:suburb` or `addr:state`** from the
  places found. That needs a per-country choice of which kind of
  place goes into which tag, which #1188 and #1185 work out from the
  logs of the admin-unit table.

## Post office boxes

Many lines carry a post office box: `P.O. Box 26`, `BP 82`, `CS
60169`, `Postfach 115`, `Private Bag X5890`, `Apartado 366`, `Caixa
Postal 15`, `Postboks 118`
([#1365](https://github.com/brawer/osmdiffs/issues/1365)). OSM tags
the box of a feature as
[`contact:pobox`](https://wiki.openstreetmap.org/wiki/Key:contact:pobox),
with the bare number; on taginfo of 2026-12-27 it has 830 uses,
against 932 for the deprecated `addr:postbox` and 191 for
`addr:pobox`.

For now, `conflate` only counts the boxes, in the `conflate.address:
post office boxes` log line: lines with a box (`lines`), of which
none has a number (`without_number`), boxes by kind (`kinds`), lines
by the outcome of their lookup (`outcomes`), and the top countries
and spiders. Words that only look like a box are counted apart
(`look_alikes`): `CP 41500` is the postcode in Mexico and Spain and
`č.p.` the house number in Czechia (`cp_postcode`), `BOX 09` a shop
stall in Brazil, Portugal, Italy and Poland (`box_stall`), and
`Puthoor P.O` the post office of an Indian locality (`post_office`).
`BP` needs a number that starts with a digit, unlike the brand's `BP
A15`, and `CS` five digits. `Pob.` alone is *Población* in the
Philippines, and `PO` without dots the Italian province of Prato.

On the 1.55 million unsplit lines of release v0.9.8, the recognizer
finds boxes in 1,846 lines: 961 `po_box`, 184 `box`, 160 `bp`, 68
`private_bag`, 53 `postfach`, 18 `postboks`, 12 `cs`, and a few
`apartado`, `case_postale` and `caixa_postal`. It also counts 296
`cp_postcode`, 58 `post_office` and 16 `box_stall`. Lines that split
and keep a box in `address.unparsed` aren't in these numbers; the
weekly run will count them too.

The v0.10.1 run of 2026-12-27 counted 6,018 lines with a box on the
planet, about a quarter of them from `worldcat`. Since then, a box
counts as understood and stays out of `address.unparsed`, and
`make_edits` suggests `contact:pobox` on matched (`same`) features:

- The bare number, as the wiki asks, and only digits (`26`), a
  letter glued to digits (`X5890`), or a code of up to three capitals
  and digits (`AN 5256`). Not `10-1045` or `175R`.
- Two kinds keep more than the number, since the bare number would
  be another box. A box with a two-digit zone before `BP`, in Côte
  d'Ivoire, Benin, Burkina Faso and Togo, keeps its zone: `01 BP 232`
  for `01 BP 232 Abidjan 01`, as the zone names the post office that
  holds the box ([UPU, Benin](https://www.upu.int/UPU/media/upu/PostalEntitiesFiles/addressingUnit/benEn.pdf)).
  The recognizer counts the zone as part of the box, so it stays out
  of `address.unparsed` too. Elsewhere, two digits before `BP` may be
  a house number, so such a box is left out, except in France. And
  France's `CS` (*course spéciale*), a box-like service of La Poste
  for firms, keeps its prefix, `CS 60169`, as all nine uses on
  taginfo of 2026-12-30 write it; only in France and its overseas
  departments and collectivities.
- Not `PMB` in the US, its territories or Canada, which the
  recognizer counts as `private_mailbox` rather than `private_bag`:
  a private mailbox rented at a shipping store, which the US Postal
  Service writes as a unit of the store's street address
  ([Publication 28](https://pe.usps.com/text/pub28/28c2_040.htm)),
  not a post office box. OSM has no `PMB` in `contact:pobox` there;
  its `PMB` values are Ghana's *Private Mail Bags*, which we suggest.
  Since the street address of such a line is the store's, not the
  place's, address suggestions in the US will need to skip lines
  with a private mailbox, once the US gets them.
- Not where OSM has a box in `contact:pobox`, the deprecated
  `addr:postbox` or `addr:pobox`, or one of their misspellings; these
  are never rewritten.
- Also a box that one spider gives to more than two of its matched
  features, such as the head office's. Unlike a shared phone number,
  which says nothing about one place, a head office's box is still how
  one reaches the branch by post, so it belongs in the branch's
  `contact:pobox`. An earlier draft left such boxes out. Instead, the
  edit carries the warning `shared_po_box`, so that a mapper checks
  that the branch has no box or other contact of its own. The boxes
  are counted per spider on disk, next to the shared contact values.
- Every source with a box must give the same one.
- Never pre-approved, for now, so a mapper decides.

### The box's postcode and city

The wiki asks for `contact:postcode` where the box's postcode differs
from the place's `addr:postcode`
([#1414](https://github.com/brawer/osmdiffs/issues/1414)). In
AllThePlaces, the postcode and city of a line with a box are mostly
in `addr:postcode` and `addr:city`, apart from the line. In the run of
2026-12-26, about half of the French boxes of `e_leclerc` (145 of 252
lines) and `axa_fr` (177 of 310) came with a CEDEX city, such as
`15004` and `AURILLAC CEDEX`, while Aurillac's own postcode is 15000.
`renault`'s Swiss `Postfach` lines came with the street's postcode.

CEDEX (*Courrier d'Entreprise à Distribution Exceptionnelle*) is a
service of La Poste for organisations with much mail: a postcode of
its own, which names a sorting office or the organisation rather
than an area, and the word CEDEX after the town, maybe with a number,
as in `75342 PARIS CEDEX 07`. So such a postcode is never the
place's, and it goes with the box. On taginfo of 2026-12-30, 33
`contact:city` values end in Cedex, as `Metz Cedex 1`, and 75
`addr:city` values do, which is a mistake there.

With a suggested `contact:pobox`, `make_edits` also suggests:

- `contact:postcode` from a CEDEX address, in AllThePlaces' tags or
  in the line, unless the place's postcode (OSM's `addr:postcode`,
  else that of the OSM addresses around) is the same. Only in France,
  Monaco and the overseas departments and collectivities.
- `contact:postcode` from a postcode that the line writes right after
  the box, as `Postfach 115, 8021 Zürich`, if the place's postcode is
  known and differs. In `Erlenstrasse 4, Postfach 115, 8001 Zürich`,
  8001 is the street's postcode too.
- `contact:city` only for CEDEX: `Aurillac Cedex`, `Perpignan Cedex
  9`. The town is spelled as OSM's `addr:city` or the OSM addresses
  around spell it, if they name the same town, else as AllThePlaces
  writes it, unless that is in capitals (`PERPIGNAN`), when it is left
  out. Outside CEDEX, the box's city is the place's.
- Neither where OSM has `contact:postcode` or `contact:city`
  already, and neither where the sources disagree. Unapproved, like
  the box.

An `addr:postcode` of AllThePlaces that differs from the place's
without CEDEX, as `78702` for a box in Conflans-Sainte-Honorine
(78700), may be the box's or a mistake, so it is only counted
(`postcode_tag_differs`), to decide later.

The `make_edits: post office boxes` log line counts the features that
got a suggestion (`suggested`), and those that didn't because OSM has
a box (`osm_has_box`) or the sources disagree (`disagree`), and of
the suggestions, those with `shared_po_box` (`shared`). Of the
suggestions, it also counts those with `contact:postcode`
(`postcode`) and `contact:city` (`city`), and those without because
the postcode is the place's (`postcode_same`), the place's postcode
is unknown (`postcode_place_unknown`), only AllThePlaces' tag differs
(`postcode_tag_differs`), or OSM has `contact:postcode`
(`osm_has_postcode`).

## United States

### The format

US addresses put the house number first, then the street with an
optional direction before or after it and a street type, and then
the unit: `16820 Smokey Point Blvd., #101`, `1101 2nd St S #102`,
`123 Main St Ste 100`. The general rules split most of them. Four
forms need more:

- **Utah and Idaho grids.** Streets are numbered by their distance
  from the meridian: `288 S 100 E` is number 288 on South 100 East,
  and `1375 North 400 West`. OSM names these streets `name=800
  South`, with `name:prefix=West` and `name:full=West 800 South`
  (downtown Salt Lake City, checked on 2026-12-19; `Main Street` has
  `name:full=South Main Street` there, too). OSM's own addresses
  there use the full name, as the lines do.
- **Wisconsin and Upper Michigan grids.** The house number starts
  with a direction: `N64W24678 Main St`, `W12742 COUNTY ROAD M`,
  `E21815 GRAND MARAIS AVE`. OSM writes these as `addr:housenumber`
  without spaces (`W1714`, `N4050`).
- **Units without a word.** `#100` and `# B` after the street are
  the most common form of unit in the US: `121 Cheshire Ln #100`.
- **Hyphenated house numbers** are house numbers: `39-07 57th St` in
  Queens, `94-1308 Kahuanui St` in Hawaii. So are ranges, `1826-30
  Chestnut St`. This is unlike Canada, below.

Street names in OSM mostly spell out the direction and the type, as
the TIGER import left them (`West Main Street`), while addresses
abbreviate them (`W Main St`). `street.rs` already matches these
abbreviations. Some places have their own conventions. Tulsa writes
the street's side after the type (`South Lewis Avenue East`, `East
41st Street South`), which addresses leave out. Many highways have
only a `ref` (`US 70`), while addresses write a name (`Highway 70 S`,
`State Route 54`, `FM 802`).

### The rule

- `#` and a unit number right after the address, or right before
  the house number at the start of the line, go to `addr:unit`
  (`unit.rs`, [#1266](https://github.com/brawer/osmdiffs/pull/1266)).
  Only where the feature lies in the US or Canada, since `Calle 5 #
  10-20` in Colombia is a house number. A `#` elsewhere in the line,
  as in `615 Wilton Rd, Wal-Mart #1866`, is a store number and stays
  unparsed.
- A house number may be followed by a grid street, a direction, a
  number and a direction (`S 100 E`), although that has no word of
  two letters (`split.rs`).
- A grid house number starts with `N`, `S`, `E` or `W` and has at
  least three digits, once or twice (`N64W24678`, `W12742`), so that
  a British postcode such as `N1` or `E14` isn't taken for one.
- The street index files a street under its `name:full` too, with
  the full name as the name (`streets.rs`), so that `W 800 S` finds
  `West 800 South` and `conflate` writes that.
- An English ordinal matches its number: `5th` is `5`, and `1st` is
  `first`.

### How we measured

`conflated-20261209-7b3cda9c.parquet`, from the planet run of release
v0.9.10 (2026-12-17): its 1,471,041 rows with `addr:country=US`.
The splitter and `same_street` of the branch ran on the 372,392 US
and Canadian lines that got no `address`, before and after the
change. Where the matched OSM feature (`relation=same`) has its own
`addr:street` and `addr:housenumber`, a split agrees if `same_street`
takes the two streets for one and the house numbers are equal. This
doesn't count the street lookup, so it leaves out the effect of
`name:full`, which needs a planet run. The scripts are in the project
files, under `address-usca/`.

### Results

Before these changes, 1,143,149 US lines had a street found, and 3.4%
of them had something unparsed. About 298,000 lines got no address,
around 20% of the lines. Some states were much worse: Utah 79%,
Oklahoma 41%, Mississippi 40%, Alabama 34%.

What was left in `address.unparsed`, in parts:

| leftover | parts | examples |
|---|---:|---|
| mall, plaza, airport or gas station | 10,809 | `Alderwood Plaza`, `Wal-Mart #1866` |
| host store before the street | ~7,500 | `Ross Dress for Less, 3719 116th St NE` (`amazon_locker_us`) |
| `#` unit, now `addr:unit` | 7,675 | `#100`, `# B` |
| bare number or letter after a comma | 2,161 | `9450 Fairway Drive, 100` (mostly `starbucks_us`) |
| building or tower | 1,875 | `Bldg B`, `Building 2`, `Tower U` |
| unit words that the unit rule misses | 1,332 | `Suite# 105`, `Ste D&E`, `Lot #2`, `P.O. Box 526` |
| floor names | 115 | `Lower Level`, `Mezzanine Level`, `Main Floor` |

Lines without an address that split and agree with OSM's street and
house number went from 52,270 to 55,002, and none that agreed before
stopped agreeing. 6,109 US lines split now and didn't before.
Most changed lines are in Utah (3,875) and Wisconsin (1,390).

### Streets from OSM's own addresses (#1268)

In 21,727 US lines and 376 Canadian lines without an address, the
split street was the matched OSM feature's own `addr:street` by
`same_street`, but no street of that name was found near the feature:
`Highway 70 S`, `FM 802`, `Route 42`, `State Route 54`. The street
index has only the names and refs of ways, and many US roads have no
`name`, only `ref=US 70`, while addresses, OSM's own too, use the
postal name.

#### The rule

- `import_osm` also builds an address-street index,
  `osm-addr-streets.table`, from the `addr:street` of OSM's nodes and
  ways (a way at its first node), by the same cells of about 1 km as
  the street index.
- A name goes into a cell only if at least 2 of OSM's addresses there
  have it, so that a single typo doesn't become a street. Names that
  the street index already has in that cell are left out.
- `conflate` asks the address-street index only when the street index
  has no street of that name nearby. When the street index finds one,
  or finds several, nothing changes. As in the street index, just one
  name nearby may fit, so two spellings of OSM's addresses
  (`Peachtree Pkwy` and `Peachtree Parkway`) make the lookup
  ambiguous. The run log counts the finds as `addr_street`.

#### How we measured

We ran the pipeline before and after the change on New York
(`download.openstreetmap.fr`, 19 December 2026) with the ATP features
in New York's bounding box (run 2026-12-05, 144,778 features), and
compared the `address` column by feature. Scripts are in the project
files under `addr-street-index-1268/`.

#### Results

| | before | after |
|---|---:|---:|
| found | 57,513 | 60,888 (+3,375, +5.9%) |
| no street nearby | 74,866 | 71,428 |
| ambiguous | 528 | 591 |
| same street and number as the matched OSM feature | 15,700 | 16,344 |
| other street than the matched OSM feature | 1,103 | 1,407 |

No address that was found before was lost or changed. Most new finds
are numbered roads: `State Route 281`, `Route 25A`, `NYS Route 9N`,
`Route 62`. Of the 3,375 new ones, 686 match an OSM feature with its
own `addr:street`. 471 of these agree exactly. Most of the other 215
name the same road another way (`Route 3` and `State Route 3`, `Route
52` and `NY-52`, `Crossbay Boulevard` and `Cross Bay Boulevard`,
`Lenox Avenue` and `Malcolm X Boulevard`). A few are real misses,
such as `Frederick Douglas Boulevard`, a typo that at least 2 of OSM's
addresses there share.

With 1 address per cell instead of 2, 348 more addresses were found,
but 136 that 2 finds were lost: a lone other spelling nearby, as
`Route 59 E` next to `East Route 59`, made the lookup ambiguous. So
the index takes 2.

New York's address-street index has 72,438 rows (1.8 MB), next to
519,784 rows (11 MB) in its street index.

### Highway names (#1270)

8,412 US lines and 340 Canadian lines without an address named a
highway differently from the matched OSM feature's `addr:street`:
`US HWY 27 S` for `US 27 South`, `Highway 11W` for `US 11W`, `SR-33
S` for `Highway 33 South`, `VT 253` for `Vermont Route 253`, `W FM
487` for `FM 487`, `Cty Rd 43` for `County Road 43`, and in Canada
`NB-10` for `Route 10`.

#### The rule

`highway` in `matchers/address/highway.rs` reads a numbered highway
from a street name: its class, its number with any letters joined to
it (`9W`, `25A`), and a `Business`, `Bypass`, `Alternate`, `Spur`,
`Truck` or `Loop`, which make a road of their own. Directions before
or after it are the side of the road and don't count, as doesn't a
`Road` after the number (`Fm 1960 Rd W`). The classes:

| class | written |
|---|---|
| Interstate | `I-95`, `Interstate 95` |
| US | `US 27`, `US Hwy 27`, `U.S. Route 27`, `United States Highway 27` |
| state | `SR 33`, `State Route 33`, `State Hwy 33`, `St Rt 33`, `NYS Route 33`, `NY 33`, `NY-33`, `NY Route 33`, `Vermont Route 33`, `New York State Route 33`; in Canada `ON-401`, `NB-10` |
| US or state | `Route 33`, `Rte 33`, `Highway 33`, `Hwy 33` |
| farm to market | `FM 487`, `FM Road 487`, `Farm to Market Road 487`, `Farm Road 487` |
| ranch to market | `RM 12`, `Ranch to Market Road 12`, `Ranch Road 12` |
| county | `CR 43`, `County Road 43`, `County Route 43`, `Cty Rd 43`, `Co Rd 43` |

Two highways are the same if their numbers and qualifiers are, and
their classes are, where a bare `Route` or `Highway` may be a US or a
state highway. A named road with a prefix, such as `Yellowhead Hwy
16`, isn't read as a highway.

When neither the street index nor the address-street index has a
street of the split name nearby, and the feature is in the US or
Canada, `conflate` looks for the one highway nearby that is the same:
first among OSM's addresses, as they spell it, then among the roads,
by their name or `ref`. A road with a name and a `ref` gives its
name: `842 Route 25A` becomes `addr:street=Fort Salonga Road`, the
name of the road with `ref=NY 25A`. A US and a state highway with
the same number nearby, for a bare `Highway 13`, make the lookup
ambiguous. The run log counts the finds as `highway`.

#### Results

On New York, as for #1268:

| | before | after |
|---|---:|---:|
| found | 60,888 | 61,818 (+930) |
| no street nearby | 71,428 | 70,350 |
| ambiguous | 591 | 739 |
| same street and number as the matched OSM feature | 16,344 | 16,481 |
| other street than the matched OSM feature | 1,407 | 1,483 |

No address that was found before was lost or changed. Of the 930 new
ones, 176 match an OSM feature with its own `addr:street`: 113 agree
exactly, such as `Rte 211` for `State Route 211 East` and `County Rd
66` for `County Route 66`. Most of the other 63 name the same road in
yet another way (`NY 12` for our `State Route 12`, `US-6`, `U.S. 11`),
or the matched feature has the road's local name (`Lake George Road`
for `Route 9`). The 148 more ambiguous lookups found nothing before.

### A direction after the street type (#1271)

Tulsa names its streets with the side of town after the type: `South
Lewis Avenue East`, `East 41st Street South`. Addresses leave the
suffix out: `1919 South Wheeling Ave`, `10207 E 41st St`. This isn't
only Tulsa: Calgary and Edmonton put the quadrant there (`Lake
Bonavista Drive SE`, `137 Avenue NW`), as do many towns in Alberta
(`Caxton Street West`, `Railway Avenue North`), and addresses often
leave it out too (`4250 137 Ave.`). Sometimes it is the other way
round: the address has a side that OSM's street doesn't (`Green Acres
Road W` for `Green Acres Road`).

#### The rule

When neither index nor the highway rule finds a street of the split
name nearby, and the feature is in the US or Canada, `conflate`
looks for the one street nearby whose name is the split name with a
direction added at its end, or without the one at its end
(`same_but_trailing_direction` in `street.rs`): first among the
roads, then among OSM's addresses. A direction is `N`, `S`, `E`, `W`,
the four quadrants, or these written out. If two streets fit, as
`Main Street North` and `Main Street South` near the line between
them, the lookup is ambiguous. A direction in front, as in `Lewis
Ave` for `South Lewis Avenue`, is matched by a later rule; see
"Missing types and directions (#1269)" below. The run log counts the
finds as `without_side`.

#### Results

The mirrors had no extract of Oklahoma, so we measured on Alberta
(`download.openstreetmap.fr`, 19 December 2026, the 183,594 ATP
features in its bounding box) and on New York, as for #1268.

| | Alberta before | after | New York before | after |
|---|---:|---:|---:|---:|
| found | 8,014 | 8,873 (+859) | 61,818 | 61,923 (+105) |
| no street nearby | 3,351 | 2,420 | 70,350 | 70,224 |
| ambiguous | 83 | 155 | 739 | 760 |
| same street and number as the matched OSM feature | 2,051 | 2,214 | 16,481 | 16,506 |
| other street than the matched OSM feature | 297 | 330 | 1,483 | 1,494 |

In Alberta, 859 more lines have an address, and 20 corner addresses
have their cross street now (`153 Avenue NW` and `127 Street NW`).
Most new finds are Edmonton's and Calgary's numbered streets (`4845
167 Avenue` for `167 Avenue NW`). Of the new ones whose matched OSM
feature has `addr:street`, 153 agree exactly. Most of the other 29
are the same street spelled another way in OSM (`50 St Nw`, `177
Street North-west`), but at least 2 are on the wrong side: `2836 Memorial
Drive, SE` became `Memorial Drive NE`, because the split street lost
the `SE` after the comma, and only the `NE` part was within reach;
`Main Street` gave `Main Street S` where OSM has `Main Street SE`.
`1ST & MAIN STREET` now gives `1 Street West` instead of `1 Avenue`
for its first street, both guesses. In New York, none of the lines
found before changed.

#### Warnings for reviewers

A wrong side can't always be avoided, since the address doesn't say
it, so `conflate` warns reviewers in the new `warnings` column of
`conflated.parquet` (see [its docs](../outputs/CONFLATED_PARQUET.md#warnings)),
when the street it found ends in a side that the address doesn't
give:

- `side_conflict` if the address names another direction that went
  into no tag (`2836 Memorial Drive, SE` for `Memorial Drive NE`,
  param `SE`), or a direction in its street part that the found street
  doesn't have (`401 MAIN STREET N.E.` for `Main Street North`).
  Directions inside other leftover parts don't count, since they are
  mostly in names, as in `West Edmonton Mall`.
- `side_nearby` if a street of the same name with another side, or
  with none, is within the 5 × 5 street cells around the feature,
  about 2 km each way (`2700 Main Street` for `Main Street S`, with
  `Main Street SE` nearby). The params are those streets' OSM
  elements, nearest first, so that a reviewer can look at them; for
  this, each row of the street-name index now records the way, or the
  relation of a square, that it comes from.

In Alberta, 4 rows get `side_conflict`, among them both wrong sides
above, and 30 get `side_nearby`; in New York, 2 and 13. The warnings
also go into the tiles and into `edits.parquet`, where they come with
the address changes.

### Missing types and directions (#1269)

Among the 37,517 US lines without an address whose split street
differed from the matched OSM feature's `addr:street`, a street type
was missing or other (8,681, `S Walnut` for `South Walnut Street`), a
direction was missing or extra (8,441, `W Division St` for `Division
Street`), or on the other side (1,140, `N 12TH ST` for `12th Street
North`).

#### The rule

When no other rule finds the street of a street and house number,
and the feature is in the US or Canada, `conflate` compares the
streets nearby by their name alone (`loose_key` in `loose.rs`): a
direction in front, and a type and directions at the end, in either
order, are taken off, ordinals become numbers (`12th` and `Twelfth`
are `12`), and a leading `St` is `Saint`. Two names may be the same
street if the rest is the same; their types are the same, or one has
none; and their directions are the same, or one has none. Since `Main
Street` and `West Main Street` can both exist, the lookup takes a
street only if just one fits: first one with the same directions (`N
12TH ST` for `12th Street North`); else one where a side lacks the
directions, as long as no other street of the name nearby has other
directions (`E Main St` is no street when both `Main Street` and
`West Main Street` are nearby). This is only for a street with a
house number, not for corners, whose cross street may lie on either
side of the line between `East` and `West`. The run log counts the
finds as `loose`.

#### Results

Measured as for #1271, with Montréal as for #1273:

| | New York before | after | Alberta before | after | Montréal before | after |
|---|---:|---:|---:|---:|---:|---:|
| found | 61,923 | 62,619 (+696) | 8,888 | 8,930 (+42) | 2,215 | 2,218 (+3) |
| ambiguous | 760 | 821 | 155 | 208 | 64 | 65 |
| same street and number as the matched OSM feature | 16,506 | 16,730 | 2,215 | 2,225 | 601 | 601 |
| other street than the matched OSM feature | 1,494 | 1,542 | 330 | 334 | 84 | 84 |

None of the addresses found before changed. In New York, of the new
ones whose matched OSM feature has `addr:street`, 97 agree exactly.
Most of the other 21 are the same street spelled otherwise in OSM
(`Madison` for `Madison Avenue`, `West 45th`, `Boices Lane`), and at
least 3 are wrong: `594 N. Troy Road` gave `Troy Road`, where the
matched feature is on `North Greenbush Road`, `600 Franklin St.`
gave `North Franklin Street`, where it is on `Franklin Avenue`, and
`2160 South Merrick Mall` gave `Merrick Mall`.
`1105 Broadway Ave` gives `Broadway`, which has no type.

#### Warning for reviewers

All the wrong finds above lack a direction on one side, so a street
found this way whose directions differ from the address's gets the
warning `direction_differs` in the `warnings` column of
`conflated.parquet`, with the address's directions as its params
(`N` for `594 N. Troy Road`; none for `600 Franklin St.`). A
direction moved to the other end, as in `N 12TH ST` for `12th Street
North`, gets none. A possessive `s`, as in `Boice's Lane`, is no
direction.

In New York, 162 of the 696 new finds get the warning, and in
Alberta 13 of 42. Of the flagged New York finds whose matched OSM
feature has `addr:street`, 23 agree and 4 don't, among them all 3
wrong ones: `594 N. Troy Road`, `600 Franklin St.` and `2160 South
Merrick Mall` (`Merrick Mall`, where the feature is on `Johnston
Place`). Of the unflagged ones, 74 agree, and the 17 that don't are
OSM's own spellings (`Madison`, `West 45th`, `Ridge Road West`).

### Hosts before the street (#1274)

Many spiders write the store, mall or building that a business is in
before the street: `amazon_locker_us` for the 8,801 of its 14,013
lockers that it gives no `located_in` for (`Staples, 1129 Riverdale
St`, `Fastrac 288, 4200 W HENRIETTA RD`), and mall tenants such as
`spencers_ca_us`, `shoe_show_mega_us` and `talbots_ca_us` (`Oakdale
Mall, 601-635 Harry L Drive, Suite 74`). In AllThePlaces' run of
2026-12-26, about 8,700 lines of `amazon_locker_us` and 300 of
`amazon_locker_ca` start this way, and about 4,000 lines of other
spiders.

#### The rule

- A line in the US or Canada names a host before the street if its
  first comma part is followed by a part that starts with a house
  number and a word (`89 Union St`, `6-1440 Bank St`), and the first
  part has a letter, doesn't start with a digit or `#`, and is no
  unit, building, floor or post office box (`Unit 5, 1140 Richmond
  Ave` is none) (`host_before_street` in `host.rs`). That part counts
  as understood for `address.unparsed`.
- If AllThePlaces gives no `located_in` or `located_in:wikidata`, and
  the feature has no other host, the conflation looks for that host
  in OSM as it does for `located_in`, within 300 m, under the new rule
  `address_host` (`address_host` in `located_in.rs`). A store number
  at the end is left out (`Fastrac 288`, `Family Dollar - 22398`).
  The host must be a store or mall of a category that `located_in`
  takes by name, and its `name` or `brand` must be the same as the
  line's, but for a trailing `Market`, `Supermarket`, `Store` or
  `Mall` on either side (`Whole Foods` is `Whole Foods Market`,
  `Queens Center Mall` is `Queens Center`). Unlike `located_in`, no
  other words may follow: a tax office in `Tops Plaza` is not in the
  Tops supermarket, and an ice cream shop in `Great Neck` is not in
  the `Great Neck Value Store`. A name that is the feature's own name
  or brand, as in `Walgreens, 123 Main St` for a Walgreens, names no
  host.

#### Results

We ran the pipeline before and after on New York (as for #1268) and
Québec (both `download.openstreetmap.fr`, 30 December 2026), with the
ATP features of run 2026-12-26 in their bounding boxes:

| | New York before | after | Québec before | after |
|---|---:|---:|---:|---:|
| `located_in` | 6,908 | 6,988 | 1,295 | 1,298 |
| `missing_in_osm` | 120,005 | 119,925 | 18,828 | 18,825 |
| `same` | 28,174 | 28,174 | 9,625 | 9,625 |
| lines with something unparsed | 1,546 | 922 | 386 | 272 |

In New York, 80 features that were `missing_in_osm` are now
`located_in` their host, most of them Amazon lockers in Staples,
Family Dollar, Fastrac and Cumberland Farms stores, and mall tenants
in their mall; 16 features that the `mall` rule had put in the mall
around them have the same host by `address_host` now. We checked all
96 by hand, and each host is the one the line names. No `same` match
changed. An earlier version that compared names as `located_in` does
gave 10 more, which were wrong: `Tops Plaza` in `Tops`, `Price
Chopper Plaza` in `Price Chopper`, `Great Neck` in `Great Neck Value
Store`.

Most of the New York lines that are now clean have a host that OSM
doesn't have nearby, or a host that is no store: universities, public
housing (`NYCHA, 3547 NOSTRAND AVENUE`), libraries (`worldcat`), and
shopping centres that OSM doesn't map as `shop=mall`.

### Units without a unit word, buildings and floor names (#1272)

After `#100` became a unit (#1266), the most common unit-like
leftovers in the US and Canada were a bare number or letter after a
comma, buildings, unit words that the unit rule missed, and floor
names (table above).

#### The rules

- **A bare number or letter as a comma part of its own**, right after
  the street (`1501 50 Ave, 105`, `1330 Wayzata Blvd, B`) or before the
  house number (`202, 2960 Dunmore Road SE`), becomes `addr:unit` in
  the US and Canada, if the line names no other unit (`bare_units` in
  `unit.rs`). At most four characters, so that a ZIP code isn't taken;
  not `0`, nor `N`, `S`, `E` or `W`, which are mostly directions
  (`1880 Winton Road, S.`); and not a number as long as the house
  number and within 20 of it, which is more likely the end of a range
  (`3165 Broadway, 3167`). Nothing says that it is a unit, so the row
  gets the warning `unit_guessed`, with the part as its param, in the
  `warnings` column of `conflated.parquet`. `#105` is a unit for sure
  and gets no warning.
- **Buildings and towers**, `Bldg B`, `Building #3`, `Bldg. E305`,
  `Tower U`, become `addr:building` without the word: `B`, `3`,
  `E305`, `U` (`buildings` in `unit.rs`), anywhere, unless AllThePlaces
  gives `addr:building` itself. A suite in the same line stays in
  `addr:unit`: `6702 Golden West Ave Bldg B, Unit 204` gives
  `addr:building=B` and `addr:unit=204`. The word needs a number, or a
  single capital letter, after it, so that `Tower Road` and `Trump
  Tower` have none. OSM has two ways to tag this: US mappers mostly
  write it into `addr:unit` with its word (`Bldg A` 77 times, `Bldg 1`
  40 times, and hundreds of other values, on
  [taginfo](https://taginfo.openstreetmap.org/keys/addr:unit),
  2026-12-19), and `addr:building`, with 726 uses and no wiki page,
  holds the building alone (`A`, `B`, `Building 3`). We chose
  `addr:building`, since it keeps the building apart from the suite.
- **More unit words**: `Suite# 105` and `Unit# 140` (a `#` glued to
  the word), `Un. 113` (with its dot, since `un` is a word in French
  and Spanish), Québec's `bureau 8`, and letters joined by `&` or `+`
  (`Ste D&E` gives `D;E`). `Lot #2` stays unparsed, as lots are parts
  of the address of their own.
- **Floor names** without a number, `Lower Level`, `Mezzanine Level`,
  `Concourse Level`, `Lobby Level`, `Main Floor`, `Upper Floor`, and
  `Mezzanine` alone, become `addr:floor` as written, as OSM's mappers
  write them (`Lower Level` 13 times, `Mezzanine Level` twice), when
  neither the line nor AllThePlaces names a floor by number
  (`named_floors` in `floor.rs`). The name must be capitalized, so
  that `take the stairs to the lower level` has none.

#### Results

Measured as for #1271, on Alberta and New York:

| | Alberta before | after | New York before | after |
|---|---:|---:|---:|---:|
| lines with something unparsed | 515 | 386 | 2,236 | 2,137 |
| with `addr:unit` | 1,554 | 1,686 | 2,196 | 2,259 |
| ... with `unit_guessed` | | 107 | | 62 |
| with `addr:building` | | 18 | | 40 |
| with a named `addr:floor` | | | | 11 |

Of the guessed units whose matched OSM feature has an `addr:unit`, 23
are the same, 2 more are the same unit written otherwise (`#110`, `553
London Towne Square`), and 3 differ (`1A` for OSM's `1`, `300` for
`9`, `9B` for `Rt 9`). In Alberta, `6455 Macleod Trail SW, 30F` now
gives unit `30F` instead of floor 30, which is likelier in a mall. No
street or house number changed.

## Canada

### The format

Canada writes the unit first, joined to the house number by a dash:
`250-1765 Sprucewood Ave` is unit 250 at number 1765, as Canada
Post's addressing guidelines write it.
`#2, 1140 Richmond Ave` and `Unit 5` occur too. A range such as
`469-471 Main St` is a range, as elsewhere.

Calgary, Edmonton, Surrey and other prairie and BC cities number most
streets: `11808 69 St NW`, `2203 110 STREET`, also with a dash
between the house number and the street, `9123 - 100 Street` or
`5520-46th St`. OSM writes the number without an ordinal: `4 Street
SW`, `37 Street SW` (central Calgary, checked on 2026-12-19), where
addresses often write `37TH ST SW`.

Québec puts the type first and often a comma after the house number
(`6905, RUE SHERBROOKE OUEST`, `1400, Lemire Blvd.`), and some
spiders write French names in English order (`Lemire Blvd.` for
`Boulevard Lemire`, `Saint-Denis Street` for `Rue Saint-Denis`).
`td_bank` still writes the province as `PQ`, its old code.

### The rule

- In Canada, `250-1765` gives `addr:housenumber=1765` and
  `addr:unit=250` (`canadian_unit_civic` in `unit.rs`,
  [#1266](https://github.com/brawer/osmdiffs/pull/1266)), unless ATP
  gives `addr:unit`. Two numbers with as many digits, the same parity
  and at most 100 apart are a range, and stay as they are.
- A house number may be followed by a numbered street, a number and a
  street type that ends the street, but for directions, a unit or a
  comma: `69 St NW`, `110 STREET`, `100 Avenue North West`
  (`split.rs`). So `86-1225 St Marys Rd`, where `St` is a saint, and
  `82-491 Avenue 42` are still a unit and a number, and `2813 325
  HWY`, where `325` may be the highway, stays unsplit.
- A house number, a dash and such a numbered street, with or without
  an ordinal, split there: `9123 - 100 Street` gives `9123` and `100
  Street`, where it gave `9123-100` and `Street` before.
- `#` units and ordinals as in the US.

### How we measured

As for the United States, on the 114,710 rows with
`addr:country=CA`. To check the unit rule, we looked at the 632 found
lines with a dash in the house number whose matched OSM feature has
a number.

### Results

Before these changes, 58,744 Canadian lines had a street found, and
7.2% of them had something unparsed; 2,388 of them had the unit in
`addr:housenumber`. About 24,000 lines got no address, most of them
in Alberta (7,000), Ontario (5,500) and Québec (4,500). In Alberta,
half of all lines got none.

Of the 632 checked lines that the rule reads as a unit and a
number, OSM's number was the second part for 567, the whole value for
15 (where OSM has the same mistake), the first part for 5, and
another number for 45. Of the 60 that the rule reads as a range,
OSM had the second part for 37 and the first for 12, so some of these
are units, too.

Lines without an address that split and agree with OSM's street and
house number went from 1,271 to 2,645, and none that agreed before
stopped agreeing. Most of the changed lines are in Alberta (3,484),
BC (892) and Saskatchewan (251).

What was left in `address.unparsed`: mall names (976, `Place
Versailles`, `Garden City Shopping Centre`), `#` units (716, now
`addr:unit`), bare numbers after a comma (396), unit words the unit
rule misses (300, `Box 300`, `Un. 8`, `bureau 8`), buildings (164),
and `PQ` (84).

### Québec's word order (#1273)

Some spiders write Québec's French street names in English order, or
with English types: `Lemire Blvd.` for `Boulevard Lemire`, `Saint-Denis
Street` for `Rue Saint-Denis`, `Sherbrooke St. W` and `SHERBROOKE EST`
for `Rue Sherbrooke Ouest` and `Est`.

#### The rule

When no other rule finds the street, and the feature is in Canada,
`conflate` reads the split street and the names of the streets nearby
in either order (`same_french_street` in `quebec.rs`): a type at the
front (`Rue`, `Boulevard`, `Boul`, `Avenue`, `Chemin`, `Place`,
`Côte`, `Montée`, `Route`, `Croissant`) or at the end (`Street`, `St`,
`Blvd`, `Ave`, `Road`, `Rd`, `Crescent`), each standing for its French
type (`Street` is `rue`, `Road` is `chemin`), and a direction at the
end, in French or English (`E`, `East`, `Est`; `W`, `O`, `West`,
`Ouest`). `St` and `Ste` in the name are `Saint` and `Sainte`, and
articles in front of the name (`de la`, `des`, `du`) are left out, so
that `Côte-Vertu Blvd` is `Boulevard de la Côte-Vertu`. The address may
leave out the type (`SHERBROOKE EST`, `5330 DECARIE`), but OSM's name
must have one, and the direction must be the same. As for the other
rules, just one street nearby may fit, first among the roads, then
among OSM's addresses. The run log counts the finds as
`french_order`.

#### Results

We measured on Montréal (`download.openstreetmap.fr`, 19 December
2026, the 32,263 ATP features in a box around the island; streets
off the island are not in the extract):

| | before | after |
|---|---:|---:|
| found | 1,707 | 2,215 (+508) |
| no street nearby | 1,942 | 1,423 |
| ambiguous | 53 | 64 |
| same street and number as the matched OSM feature | 427 | 601 |
| other street than the matched OSM feature | 63 | 84 |

None of the addresses found before changed. Of the new ones whose
matched OSM feature has `addr:street`, 150 agree exactly. Of the 22
others, most are OSM's own spellings (`Rue Saint-Jacques` for the
`Rue Saint-Jacques Ouest` we found, `Mont-royal est`, `Rue Du
Collège`), and 3 are the wrong street: `757 Mont Royal`, without type
or direction, gave `Boulevard du Mont-Royal`, the only street of that
name nearby without a direction, where OSM has `Avenue du Mont-Royal
Est`; `400 St Catherine St E` gave a way that OSM calls `Rue
Saint-Catherine Est`, a misspelling; and `5005 Jean Talon Est` is
`Boulevard Viau` in OSM, a corner. In Alberta, 15 more addresses were
found, as `Buffalo Run` for `Buffalo Run Boulevard` and `St Albert
Road` for `St. Albert Trail`, whose `name:fr` is `Chemin St. Albert`.

### Old province codes (#1274)

`td_bank` writes Québec's old code `PQ` in 123 lines (`130 AV
PRINCIPALE, ROUYN NORANDA, PQ, J9X4P5`), and `gong_cha` writes `OT`
for Ontario in 36 (`1918 Queen street E, Toronto, M4L1H5, Toronto, OT
M4L1H5, Canada`). In Canada, `PQ`, `NF` (Newfoundland's code before
2001) and `OT` now count as understood if the province around the
feature has the code of today (`QC`, `NL`, `ON`) as its `ref`, or if
AllThePlaces gives that code in `addr:state` or `addr:province`. On
Québec, the `td_bank` lines with `PQ` that have something unparsed
went from 109 to 23; what is left are city names that OSM writes
otherwise (`STE-FOY`, `ST HUBERT`). Three `td_bank` branches in
Gatineau, Aylmer and Buckingham give `addr:state=ON`, but are in
Québec.

### Not yet handled

- **Post boxes** (`Box 300`, `P.O. Box 26`), which aren't for OSM but
  could count as understood ([#1274](https://github.com/brawer/osmdiffs/issues/1274)).
- Streets that only OSM's own `addr:street` names are now found, as
  in the US ([#1268](https://github.com/brawer/osmdiffs/issues/1268)),
  but we didn't measure this in Canada. Missing types and directions
  are matched as in the US (#1269, above).

## Hungary

### The format

A Hungarian house number is an ordinal, and is written with a
trailing dot: `Körmendi út 89.`, `Örs vezér tere 25/a.`, `Bécsi út
248-250.`. OSM tags it without the dot (`addr:housenumber=89`). The
street type follows the name, often abbreviated: `u.` for `utca`,
`krt.` for `körút`, `stny.` for `sétány`, `sgt.` for `sugárút`.
libpostal's dictionaries have these, so `street.rs` already matched
`SZÉCHENYI U.` and `Széchenyi utca`, but the splitter left the lines
with a dot unsplit
([#1293](https://github.com/brawer/osmdiffs/issues/1293)). Less
common forms:

- The house number joined to the type: `Csengery u.82/A`, `Határ
  út30`.
- A building, staircase, floor or door after the house number:
  `Bethlen u. 6-8. D épület`, `Ferenc krt. 38. fszt. 4.`
- A Budapest district, `01` to `23`, before the street, sometimes
  after its Roman numeral: `02 Fő utca 49.`, `XV, 15 Késmárk utca
  10.`
- A cadastral parcel number (*helyrajzi szám*, `hrsz.`) instead of a
  house number: `Rákóczi út hrsz 483.`, `5734/4 hrsz.`; see "Parcel
  numbers" below.
- Streets named after a date, which end in an ordinal too: `Március
  15.`, `Május 1. utca`.

### The rule

In `split.rs`:

- A dot after a house number that ends the line, or that is followed
  only by a building, floor or door (`épület`, `fszt.`, `em.`,
  `ajtó`, single letters and numbers), ends the house number. The
  house number comes without the dot, and what follows is left
  unparsed.
- If a line has such a dot, the number at its end is taken before
  one at its start, and a district number of two digits, `01` to
  `23`, before the street is dropped.
- A house number may be joined to the last word after a dot (`u.82/A`,
  also `Hauptstr.5` elsewhere) or after a Hungarian street type
  (`út30`).
- `hrsz` and `helyrajzi` make the number next to them no house
  number, but a parcel number (see "Parcel numbers" below).
- With a dot, a Hungarian month before the number makes it a date
  (`Március 15.`), not a house number.

This isn't limited to Hungary, since `split_street_address` doesn't
know the country, but a dot after a house number at the end of a line
is rare elsewhere.

### How we measured

The ATP run `2026-12-19-13-33-01`, the 12,874 lines with
`addr:country=HU` of its eleven spiders with the most Hungarian
addresses (`repont_hu`, `foxpost_hu`, `mbh_bank_hu`, `erste_bank_hu`,
`mol`, `total_energies`, `renault`, `penny`, `unicredit_bank_hu`,
`tesco_eu`, `aldi_sud_hu`). We split each line before and after the
change, and compared the house number with the one in ATP's own
`addr:housenumber`, which libpostal parsed for most of them (#1290).

### Results

| | before | after |
|---|---:|---:|
| split into street and house number | 2,414 | 11,719 |
| unsplit | 10,447 | 1,149 |
| same house number as ATP | 1,686 | 10,937 |
| different house number from ATP | 246 | 27 |

Of the 44 lines that split before and don't now, all have a parcel
number (`hrsz`). Of the 27 splits whose house number differs from
ATP's, 15 have a Budapest district before a house number without a
dot (`08 Rozgonyi utca 2/B`), which still gives the district as the
house number, and the rest are lines that libpostal parsed wrongly
(`Kossuth u.12-16.` as `16`) or roads with a kilometre.

### Parcel numbers

OSM Hungary tags a cadastral parcel number (*helyrajzi szám*,
`hrsz.`) given instead of a house number as
[`addr:conscriptionnumber`](https://wiki.openstreetmap.org/wiki/Hungary/Jel%C3%B6l%C3%A9si_p%C3%A9ld%C3%A1k),
with the leading zero kept, since `051/2` (outskirts) and `51/2` (in
town) are different parcels. If the place has a house number too,
the parcel number is left out. A parcel number is unique within its
town, so an address may have it without a street. `addr:parcel` (6
uses on taginfo, 2026-12-22) and `addr:hrsz` (none) aren't used.

`parcel.rs` finds the word `hrsz` (also `HRSZ.`, `hrsz:`, `hrsz-ú`,
joined as in `Hrsz034/22` or `3437/87hrsz.`) or `helyrajzi`, and the
parcel number beside it, after (`Rákóczi út hrsz 483.`) or before
(`Dózsa György út 3010/9 hrsz.`). The street is the part of the line
before both, without a Budapest district; `Külterület` and
`Belterület` (outskirts, inner area) are no street. A house number at
the end of that part wins: `Promontor utca 95. 222633 hrsz.` gives
`95`. In `conflate`, only where the feature is in Hungary (by
`addr:country`, or else by its location), the address gets
`addr:conscriptionnumber` and, if the line names one that OSM has
nearby, `addr:street`. Elsewhere, as in Czechia and Slovakia,
`addr:conscriptionnumber` means something else.

Of the 193 lines that mention `hrsz` among the 12,874 above, 185 now
give a parcel number, 149 of them with a street and 36 without. Six
give a house number instead. Two stay unsplit, with a range or a
building in the parcel number (`1225/7-16`, `15785/5/A/4`).

### Streets, towns and districts

Splitting a line isn't finding its street. In a pipeline run of
`main` (d0d994e) on Hungary, a third of the one-line addresses still
got no address, and the street of those that did was often not OSM's.
What failed, from the most common:

- **The postcode and town before the street**, as OTP Bank, Real,
  Packeta and the fire brigades write their lines: `8000
  Székesfehérvár, Farkasvermi köz 1.`, `Budapest 1114, Bartók Béla út
  47`, `Budapest, 1204 Tátra tér 16`, `6000 Kecskemét Trombita utca
  2.`. `8000 Székesfehérvár` splits as a street and a house number,
  and the lookup stopped there.
- **`utca`, `út` and `útja` for one another**: `Szent Imre utca` for
  OSM's `Szent Imre út`, `Dózsa György utca` for `Dózsa György út`,
  `Martirok ut.` for `Mártírok útja`. All three are a street or road,
  and spiders and OSM mix them up. The type may also be missing:
  `Áchim András 4`, `Bajcsy Zsilinszky 11`.
- **First names shortened or left out.** Many streets are named after
  people, family name first, and either side may shorten or leave out
  the first name: `Kossuth u.` and `Kossuth L. u.` for `Kossuth Lajos
  utca`, `Arany J. u.` for `Arany János utca`, `Mátyás kir. U.` for
  `Mátyás király utca`, `Bajcsy Zs. tér` for `Bajcsy-Zsilinszky tér`;
  and `Kandó Kálmán u.`, `Garay János utca` for OSM's `Kandó utca`,
  `Garay utca`.
- **`u.` taken for `út`.** The street-type dictionary expands `u.` to
  `út` as well as `utca`, so `Petőfi u.` found OSM's `Petőfi út`, or
  both, where it is `Petőfi utca`.
- **The trailing dot** in ATP's own `addr:housenumber`, as dm and
  others give it (`19.`), was kept.
- **A Budapest district before the street** in Roman numerals: `XIII.
  Váci út 201.`, `XXI, 21 Széchenyi István utca 92/B`, a part of town
  in brackets (`(Kispest) Attila utca 36-38.`), and Magyar Posta's
  `kiállási hely Árpád utca 4. (10:00)*, felvétel a címhelyen is**`
  (*where the van stands*, its time, and that letters are also picked
  up at the address).

### The rules

In `hungarian.rs` and `conflate`, only where the feature is in Hungary
(by `addr:country`, or else by its location):

- If the line finds no street, it is tried again without the text
  before the street, from the longest rest: without a Budapest
  district (`I.` to `XXIII.`, with or without its number), a part of
  town in brackets or `kiállási hely` (and then without the notes in
  brackets after its street); without its first part, then its first
  two, cut at commas; and without a postcode of four digits at the
  start of the line or of one of these, or a postcode and the word
  after it. A rest counts only if its street is found. Since the
  whole line is tried first, `II. Rákóczi Ferenc utca` stays a street.
- If the usual matching finds no street, a street is the one nearby
  whose name has the same words, each the same or shortened (with a
  dot, or a single letter: `L.`, `Zs.`, `kir.`), with a type of the
  same kind (`utca`, `u.`, `út` and `útja` are one kind; `tér` and
  `tere` another; `körút` and `krt.` another, and so on) or none. A
  name with all the words of the other comes first; then one may have
  up to two more words after those of the other, as first names are
  left out. At least one word must be the same and not shortened, and
  just one street nearby may fit. Only if the house number comes
  after the name, as Hungarian addresses write it: in `6782
  Mórahalom`, a postcode and town, `Mórahalom` would otherwise pass
  for OSM's `Mórahalom északi elkerülő`.
- If the usual matching finds several streets, or one with another
  type than the line's, the street with the line's words and its very
  type wins, where `u.` is `utca` and `krt.` is `körút`.
- A trailing dot after a house number is dropped, also in ATP's
  `addr:housenumber`.

### How we measured the lookups

Pipeline runs of `main` (d0d994e) and of the change on Geofabrik's
extract of Hungary of 30 December 2026 and the AllThePlaces features
of run 2026-12-26-13-32-33 in a box around Hungary. As for Czechia
and Slovakia, a sample of 4,000 AllThePlaces features in Hungary with
a one-line address (no spider more than 400), each paired with the
nearest OSM address within 60 m whose house number appears in the
line, and which has `addr:street` or `addr:place`. That OSM address is
the reference. Scripts: `address-hungary/` in the project files.

| | main | change |
|---|---:|---:|
| street as the reference's | 68.2% | 91.5% |
| house number as the reference's | 61.5% | 86.4% |
| both (*right*) | 60.6% | 84.5% |
| another street | 1.4% | 2.4% |
| no address | 30.5% | 6.2% |

None of the 4,000 features was right on `main` and isn't with the
change; 686 are right now that weren't. Of the 688 that got a street
only with the change, 665 have the reference's. Most of the other 23
give the street that the line names, where the nearest OSM address is
on another (`Rákóczi u. 115.` gives `Rákóczi utca` where the reference
is on `Rákóczi út`); a few are wrong, such as `Dózsakert Vadász u. 34`
(a part of town before the street), which gives OSM's `Dózsakert
utca`, and a misspelled `Mátyás kiráy út`, which gives `Mátyás utca`.

Over all 16,411 one-line addresses in Hungary, 13,678 have an address
with the change, against 10,199 on `main`. Of the features that had an
address on `main`, 440 lost the dot of their house number and one got
another street (`Füredi u.37.` gives `Füredi utca` instead of `Füredi
út`); no other address changed, and no feature outside Hungary.

A letter after the dot of the house number (`SOPRONI UT 66.H`, `Váci
út 119./C`, `Király utca 1.a.`, 34 lines) gives `66/H`, `119/C` and
`1/a`, as OSM Hungary writes them ([#1426](https://github.com/brawer/osmdiffs/issues/1426)). Outside Hungary, such a
number splits as written.

A line that names a street but no house number (`Kossuth Lajos utca`,
`2045 Törökbálint, Tópark u.`, about 1,260 of the 2,733 lines that
gave no address) gives the street alone, as `addr:street`. The street
must end with a Hungarian street type, and neither it nor what follows
it in the line may have a digit, which might be a house number that
the rules didn't read. It is looked up as the streets with a number
are, with `utca` and `út` for one another and first names shortened,
and counted as `hungarian_street_only`
([#1426](https://github.com/brawer/osmdiffs/issues/1426)). Not yet
measured on an extract.

Roads and kilometres (`11-es út 17. km`, `M1 autópálya 93. kmsz`,
`M6 autópálya 166.km hrsz: 120/118, bal`, about 225 lines) give
`addr:street` and `addr:milestone`, as elsewhere in Europe
([Roads and kilometres](#roads-and-kilometres)). Hungarian lines put
the number before `km` or `kmsz` (*kilométerszelvény*), which the
general rule doesn't read, so `split_hungarian_milestone` takes a
number before either word, after a road that ends with `út`, `főút`,
`autópálya`, `autóút`, `körgyűrű` or `elkerülő`, or that is a
motorway's number (`M0`). A main road's number with its suffix or
ordinal dot (`11-es`, `8-as`, `26. sz.`) is matched against OSM's
`ref`, which is a bare number in Hungary (`ref=11`); a motorway's
(`M1`) already was. `bal` and `jobb`, the side of the road, count as
understood. Whether OSM Hungary's own addresses along roads use
`addr:milestone` is not yet checked
([#1426](https://github.com/brawer/osmdiffs/issues/1426)).

### Not yet handled

- Numbered main roads without a kilometre (`4.sz. fkl. út`, `26. sz.
  főút`, `8-as főút`), which have no house number. These could give
  `addr:street` from the road's `ref`, as the kilometres below do.
- The carriageway before a kilometre (`I.` in `M7 autópálya I. 83 km`)
  and a parcel after it (`hrsz: 120/118`) stay unparsed.
- English lines with the number first, from shopping centres (`Duna
  Pláza, 178 Váci St.`, `Corvin, 47-53 Futó St.`), and a mangled `ú`
  (`Kvassay Jenöüt 3`, `Halasiüt 1`).
- Misspellings (`Kosuth`, `Hunyady`, `Tersztyánszky`) and streets
  that OSM names otherwise (`Budapesti út` for `Budapest út`,
  `Október 23 St.` for `Október huszonharmadika utca`).
- A town without a postcode before the street and without a comma
  (`Debrecen Füredi út 106.`).
- Ranges and letters that OSM doesn't have: `Palotai út 1-3.` where
  OSM's address is `1`, `Váci út 119/C` where it is `119`. These are
  most of the house numbers that differ from the reference's, and no
  parser can fix them.

## Germany, Austria and Switzerland

### How well the rules did

In the published `conflated.parquet` of 2026-12-09 (ATP run of
2026-11-28 with the planet of 2026-12-07), we took the 578,030 ATP
features that lie in Germany, Austria, Switzerland or Liechtenstein,
by their location. Of their one-line addresses, the share whose
address was found, and the share of those with a part left unparsed:

| country | lines | found | unparsed parts, of found |
|---|---:|---:|---:|
| Germany | 215,503 | 86.4% | 2.0% |
| Austria | 26,985 | 65.8% | 3.9% |
| Switzerland | 44,128 | 81.8% | 1.4% |

So the parts left unparsed are not the problem in these countries:
they are mostly brand or operator names before the street (`Netto`,
`Gewobag 77506 - …`, `Shell Tankstelle`), notes (`Wir freuen uns
auf Sie`, `am HOFER Parkplatz`, `Seiteneingang`) and Vienna's
district ordinals (`10.`, `22.`). The lines that aren't found are.

We then ran `conflate`, built from `main` (commit `674ee35`), on
three regions with the ATP run `2026-12-19-13-33-01`: Switzerland
and Austria (OSM data of 2026-12-13 and 2026-12-20, from
openstreetmap.fr) and North Rhine-Westphalia (2026-12-19), a dense
German state, counting each feature's lookup outcome. For North
Rhine-Westphalia only the features inside it count.

| region | addresses | found | no street | unsplit | ambiguous |
|---|---:|---:|---:|---:|---:|
| Switzerland | 20,484 | 85.1% | 7.8% | 5.8% | 1.4% |
| Austria | 40,361 | 79.8% | 15.3% | 2.7% | 2.2% |
| North Rhine-Westphalia | 55,406 | 94.5% | 2.6% | 2.7% | 0.2% |

What wasn't found, from the most common:

- **Villages without streets.** Many villages in Austria, and some in
  Germany and Switzerland, number their houses without streets, and
  OSM tags these addresses with `addr:place`: `Rametzhofen 6`, `Poigen
  11`, `Egglfing, Obere Inntalstr. 46`. Österreichische Post gives
  3,388 of the 6,192 lines without a street in Austria, almost all of
  this kind.
- **Lines without a house number**, mostly Deutsche Post's post boxes
  (`Kantstr.`, `Neuengeseker Str. (Bushaltestelle)`), and motorway
  service areas (`A 7`, `BAB-Raststätte West`). Three quarters of the
  unsplit lines have no digit at all. There is nothing to suggest for
  them.
- **One street spelled several ways in OSM.** Nearly all the
  ambiguous lookups in Austria are one road whose segments, or whose
  towns, spell it differently: `Wiener Straße` and `Wienerstraße`,
  `Sankt Veiter Straße` and `St. Veiter Straße`, `Preßburger
  Reichsstraße` and `Pressburger Reichsstraße`; in Germany
  `Königstraße` and `Königstr`, in Switzerland `Zürcher Strasse` and
  `Zürcherstrasse`.
- **House numbers glued to the street**: `Kirchstr.4`, `KÖNIGSTRASSE46`,
  `Pragerstr.145, Wien, 1210` (73 lines in Switzerland, 152 in
  Austria, 194 in North Rhine-Westphalia).
- **Text after the house number** without a comma: `Wiener Straße 3
  Top 16A`, `Wittener Straße 301 Rockers Bikeshop`, `BADENERSTRASSE
  330 POSTFACH`, `Schadowstrasse 84 40212 Duesseldorf` (about 140
  lines each in Switzerland and Austria, 290 in North
  Rhine-Westphalia).
- **Compound names written apart**, or the other way round:
  `Kaiserebersdorferstrasse` for `Kaiser-Ebersdorfer Straße`,
  `Weblingergürtel` for `Weblinger Gürtel`, `Humboldt Ring` for
  `Humboldtring`.
- **Two streets in `addr:street`**, with `addr:housenumber` apart, as
  Deutsche Post gives them: `Thywissenstr./Ridderstr.` and `1`.

### The rules

- **Villages.** In Germany, Austria, Switzerland and Liechtenstein, a
  street and house number whose street OSM doesn't have nearby is
  looked up as a village (`find_numbered_village` in
  `src/pipeline/conflate/address/german.rs`): first among the `addr:place` of
  OSM's addresses nearby (the neighbourhood-name index), then among
  place nodes, then among the areas of the admin-unit table that
  contain the feature, but only by their `name`. In Austria, these
  areas include cadastral communities, `Katastralgemeinde Hart` with
  the `short_name` `Hart`, and the first version of this rule wrote
  that name into 63 addresses, where OSM's addresses say `Hart`. The
  address gets `addr:place`, spelled as OSM spells it. Not for a name
  that says it is a street (`Fabrikstrasse`, `Rue du Lac`), which some
  of OSM's addresses put into `addr:place`, and not for a number
  before the name, which is a postcode (`9500 Villach`). These
  lookups are counted as `village` in `conflate.address: street
  lookups`.
- **Spellings.** When several names nearby fit a street, and they are
  all the same words (`same_words`), they are taken for one street
  (`find_in`). If just one of them is also among the `addr:street` of
  OSM's addresses nearby, that one wins, so that the address is spelled
  as its neighbours; otherwise the one in most of the nine cells around
  the feature. If two are in as many cells, the lookup stays
  ambiguous. This applies everywhere, not only in these countries.
- **Glued numbers.** If a line splits no other way, a house number
  right after a German street type (`str.`, `straße`, `strasse`,
  `gasse`, `weg`, `platz`, `allee`, `ring`, `damm`, `ufer`,
  `chaussee`) is cut off (`split_glued` in
  `src/matchers/address/split.rs`), so that road numbers (`A6`) and
  parcels (`C89`) stay whole.

### Results

The same three regions:

| region | found before | found after | of which villages |
|---|---:|---:|---:|
| Switzerland | 85.1% | 87.2% | 195 |
| Austria | 79.8% | 92.2% | 4,140 |
| North Rhine-Westphalia | 94.5% | 94.9% | 52 |

Villages: where the matched OSM feature has an `addr:place`, the
address agrees with it on 280 of 283 in Austria and 30 of 31 in
Switzerland (`Fladnitz` for `Fladnitz/Teichalm`, `Hart` for `Hart bei
Gleisdorf`, `Kemmeriboden` for `Kemmeribodenbad`). Where it has
`addr:street` instead (34 in Austria, 12 in Switzerland), that is
mostly the village's name too (`addr:street=Witzelsdorf`), which some
mappers use.

Spellings: in Austria, 271 of the newly found addresses are matched
to an OSM feature with `addr:street`; 209 of them have exactly its
spelling, 46 differ only in spaces, hyphens or `ß`, and 16 name
another street. In Switzerland, 60, 6 and 12 of 78. The differences
are mostly OSM disagreeing with itself: the matched building says
`St. Veiter Straße`, the road `Sankt Veiter Straße`.

Glued numbers added 17 addresses in Switzerland, 61 in Austria and 100
in North Rhine-Westphalia, with no new disagreement with OSM.

### Compared with libpostal

As in the sections above, we parsed the same lines with libpostal (its
latest commit, with the country set), and compared both with the
address of the matched OSM feature, where it has `addr:street` and
`addr:housenumber`: right means the same house number, and the same
street after folding case, accents, `ß`, `Str.` and `Sankt`.
libpostal's street is as written in the line; ours must also be found
in OSM.

| region | lines | ours | libpostal | only ours | only libpostal |
|---|---:|---:|---:|---:|---:|
| Switzerland | 6,515 | 83.9% | 83.6% | 149 | 128 |
| Austria | 9,121 | 81.3% | 80.0% | 245 | 122 |
| North Rhine-Westphalia | 14,653 | 85.9% | 85.0% | 204 | 79 |

Where only libpostal is right, it mostly cut off text after the house
number (`Route Principale 9 GARAGE&CARROSSERIE`, `Wiener Straße 3 Top
16A`), which our rules leave unsplit, or the street is written apart
where OSM writes it together, which our lookup doesn't match
(`Kaiserebersdorferstrasse`). Where only ours is right, libpostal
mostly kept a brand or a place in the street, or the street is a
village (`addr:place`), which libpostal can't know. So libpostal would
not do better here either.

### Text after the number, compound names, and two streets

Three more rules, from
[brawer/osmdiffs#1306](https://github.com/brawer/osmdiffs/issues/1306),
all only in Germany, Austria, Switzerland and Liechtenstein:

- **Text after the house number.** If a line isn't found otherwise, a
  street ending in a German street type and a house number at the
  start of its first part are looked up, and what follows stays
  unparsed (`street_number_head` in
  `src/matchers/address/german.rs`): `Wiener Straße` and `3` for
  `Wiener Straße 3 Top 16A`, `Schadowstrasse` and `84` for
  `Schadowstrasse 84 40212 Duesseldorf`. A street with a digit is
  left alone, so that `Straße des 17. Juni` and numbered roads stay
  whole. Counted as `german_head`.
- **Doors in Austria.** `Top 16A`, `(TOP 12)`, `3/Top 4` and `Top4`
  give `addr:door` with the number only (`austrian_doors`), and so
  does ATP's own `addr:unit` if it is nothing but such a door (`Top
  3`). OSM Austria keeps `addr:unit` for the *Stiege* or *Haus* and
  `addr:door` for the *Top*, as
  [DE:Adressen in Österreich](https://wiki.openstreetmap.org/wiki/DE:Adressen_in_%C3%96sterreich)
  says (`17a/5/3` is `addr:housenumber=17a`, `addr:unit=5`,
  `addr:door=3`); the Austria extract of 2026-12-27 had 140,590
  `addr:unit`, mostly bare numbers on buildings, and 2,050
  `addr:door`, mostly bare numbers too, and only 68 values of either
  with the word `Top`. Of ATP's features in Austria
  (`2026-12-19-13-33-01`), 246 name a `Top` with a number; none names
  a *Stiege*. Counted as `door`.
- **Compound names.** Once nothing else fits, a street is compared
  with the names nearby without spaces, hyphens and dots, after the
  usual folding, with a final `str` read as `strasse`
  (`compound_key`): `Kaiser-Ebersdorfer Straße` for
  `Kaiserebersdorferstrasse`, `Weblinger Gürtel` for
  `Weblingergürtel`, `Humboldtring` for `Humboldt Ring`. Counted as
  `compound`.
- **Two streets in `addr:street`.** If ATP's `addr:street` isn't
  found and joins two streets (`Thywissenstr./Ridderstr.`, as
  Deutsche Post gives them), with `addr:housenumber` apart, it is
  looked up as a corner. The number goes with the second street, and
  the first becomes `addr:street:corner`: of the 139 such lines in
  North Rhine-Westphalia, OSM had an address with that number within
  500 m on the second street only for 62, on the first only for 25,
  on both for 43, and on neither for 9. Counted as
  `street_tag_corner`.

Results, with `conflate` built from `main` (commit `3b57906`) and
with these rules, on four regions with the ATP run
`2026-12-19-13-33-01` (only its features within a bounding box around
each region) and OSM data of 2026-12-27 from openstreetmap.fr. Bavaria
was cut out of Germany with `osmium extract` by its bounding box.

| region | found before | found after | `german_head` | `compound` | `street_tag_corner` |
|---|---:|---:|---:|---:|---:|
| Switzerland | 20,365 | 20,484 | 78 | 41 | 1 |
| Austria | 38,609 | 38,857 | 122 | 126 | 3 |
| North Rhine-Westphalia | 54,429 | 54,772 | 100 | 100 | 144 |
| Bavaria | 67,669 | 68,142 | 129 | 168 | 176 |

In Bavaria, the village rule above finds 2,060 addresses without a
street (`addr:place`), against 52 in North Rhine-Westphalia, as
expected where villages number their houses without streets.

Most of the corners are Deutsche Post's post boxes, which have no OSM
feature with an address to compare with. Of the newly found addresses
whose matched OSM feature has `addr:street`, 224 of 326 agree with it
on street and house number, 81 on the street only, and 21 name another
street. The other house numbers are mostly ranges on one side
(`12-18` for `12`), Bavaria's fractions (`47` for `47 1/4`) and the
building next door; the other streets are mostly a feature matched
across a corner.

### Not yet handled

- **Germany beyond North Rhine-Westphalia and Bavaria** wasn't run.
- **Mojibake from one spider**: `hyundai_at` writes `Hauptstrau00DFe`
  for `Hauptstraße`, reported to AllThePlaces as
  [alltheplaces#23152](https://github.com/alltheplaces/alltheplaces/issues/23152).

## Czechia and Slovakia

### The format

A building in Czechia or Slovakia has a *číslo popisné* (Slovak
*súpisné číslo*), unique within a part of a town, and on a street
often also a *číslo orientační* (*orientačné číslo*), counted along
the street. Addresses write them together, in that order:
`Nepomucká 122/10`. OSM tags the first as `addr:conscriptionnumber`,
the second as `addr:streetnumber`, and both as
`addr:housenumber=122/10`
([Cs:Adresy](https://wiki.openstreetmap.org/wiki/Cs:Adresy),
[Sk:Adresy](https://wiki.openstreetmap.org/wiki/Sk:Adresy)). A
village without streets numbers its houses by the *číslo popisné*
alone, and OSM tags them with `addr:place`, the village or part of a
town: `Stankovany 133` is `addr:place=Stankovany`,
`addr:conscriptionnumber=133`, `addr:housenumber=133`. In the
openstreetmap.fr extracts of 22 December 2026, 53% of OSM's Slovak
addresses and 37% of its Czech ones are of this kind; most Czech
street addresses also carry `addr:place`, from the RÚIAN import.

AllThePlaces writes them in a few ways:

- `Nepomucká 122/10`, or with a single number, which may be either
  of the two (`Hlavná 695`, `Pltníky 2`).
- `Stankovany 133`, and Packeta's `Dolní Rožínka, Dolní Rožínka 58`.
- Slovenská pošta's post boxes: `85, 04417 Slanská Huta`.
- With a marker: `Nová Ves č.p. 213`, `Veleslavínova č. p. 293`,
  `NOVA HOSPODA CP. 17`.
- Packeta puts the town and its district first: `Praha 10, Záběhlice,
  Jesenická 3328/46`, `Brno, Řečkovice, Renčova 2106/17b`.
- Slovak lines often say `ulica` or `ul.`, which OSM leaves out
  (`Kostolná ulica 2/1` for `Kostolná`), and give first names as
  initials (`A. Bernoláka 55` for `Antona Bernoláka`, `Námestie
  M.R.Štefánika` for `Námestie gen. M. R. Štefánika`).

### The rule

In `czech.rs` and `conflate`, only where the feature is in Czechia or
Slovakia (by `addr:country`, or else by its location):

- `122/10` gives `addr:conscriptionnumber=122` and
  `addr:streetnumber=10` besides `addr:housenumber`. The second
  number may have a letter (`3209/5f`); a first number with a letter,
  a leading zero or a third part (`2056/48/A`) gives
  `addr:housenumber` alone.
- A single number on a street gives `addr:housenumber` alone, since
  it may be either number. After `č.p.`, `čp.`, `CP.` or `s. č.`, it
  is the *číslo popisné*, and gives `addr:conscriptionnumber` too;
  the marker counts as understood.
- But OSM's addresses on that street nearby may tell which number it
  is, and the other one; see "House numbers from OSM" below.
- If no street of the line's name is nearby, but OSM's addresses
  nearby give that name as `addr:place` (from the
  neighbourhood-name index), the address is `addr:place`, as OSM
  spells it there, with the number as `addr:conscriptionnumber` and
  `addr:housenumber`. Not from admin units or place nodes: a town
  with streets has its addresses on the streets in OSM. Not if the
  number comes first, as in `25301 Hostivice`, a postcode.
- `85, 04417 Slanská Huta` (a number, maybe a postcode, and a name)
  is a village address in the same way.
- If no street is found, the line is tried again without its first
  part, then without its first two (`Záběhlice, Jesenická 3328/46`,
  `Jesenická 3328/46`), so that `Praha 10` doesn't pass for a street.
- If the usual matching finds no street, `ul.`, `ulica`, `ulice` and
  `trieda` at the start or end, and titles (`gen.`, `Dr.`, `Ing.`,
  `prof.`, ...) may be missing on either side, and an initial
  matches a word it starts (`A.` for `Antona`). So does a word that
  either side cuts short, with a dot after at least three letters, as
  OSM's `Osvoboz. pol. vězňů` for `Osvobozených politických vězňů` and
  `Vít. Nezvala` for `Vítězslava Nezvala`. At least one word that
  isn't an initial must be the same, and just one street nearby may
  fit.
- `čsl.` and `čs.` stand for the Czech `československé` and
  `československých`, which libpostal's dictionaries lack; they have
  `čsl.` only for the Slovak `československej`.

In `unparsed.rs`, everywhere: a number of one or two digits after a
place (`Praha 12`, `Brno 2`, `Vyškov 1`, district and post office
numbers) and a Czech post office's `u` (*near*) with up to four
words after it (`Hrádek u Rokycan`, `Ovčáry u Kostelce nad Labem`) at
the end of a part count as understood. So do they after a value of
the feature's own tags, such as `addr:city` or `addr:state`: Packeta
gives `addr:state=Praha` for its points in Prague, and `Praha 12`
then is `Praha`, known from that tag, and `12`.

### How we measured

Pipeline runs of `main` (674ee35) and of the change, on the
openstreetmap.fr extracts of Czechia and Slovakia of 22 December 2026
and the AllThePlaces features of run 2026-12-19-13-33-01 in a box
around both countries. For each country, a sample of 3,000
AllThePlaces features with a one-line address (no spider more than
300), each paired with the nearest OSM address within 60 m whose
`addr:housenumber`, `addr:conscriptionnumber` or `addr:streetnumber`
appears in the line, and which has `addr:street` or `addr:place`.
That OSM address is the reference. The same features go through
libpostal 1.1 (`parse_address`, with the country, and with ATP's
postcode and city appended to an `addr:street_address`). libpostal
gets the benefit of the doubt for its street: it counts as right if
it equals the reference after folding case and accents, as a lookup
in OSM would make it. Scripts: `address-czsk/` in the project files.

- *name right*: `addr:street` (or, for a reference without a street,
  `addr:place`) is the reference's. For libpostal, `road`, or for a
  reference without a street, no `road` and a `city`, `suburb` or
  `house` that is the reference's place.
- *number found*: `addr:housenumber` is one of the reference's
  numbers.
- *number as OSM*: `addr:housenumber` is the reference's.
- *right*: name right and number as OSM.
- *other name*: a street or place that isn't the reference's.

### Results

| | CZ main | CZ change | CZ libpostal | SK main | SK change | SK libpostal |
|---|---:|---:|---:|---:|---:|---:|
| references with a street | 2,621 | | | 2,397 | | |
| references with only a place | 379 | | | 603 | | |
| name right | 73.6% | 87.0% | 75.3% | 65.4% | 81.4% | 66.4% |
| number found | 73.8% | 87.7% | 90.7% | 68.1% | 84.9% | 91.7% |
| number as OSM | 63.7% | 77.1% | 79.6% | 27.4% | 41.8% | 44.5% |
| right | 60.6% | 73.1% | 60.4% | 22.4% | 36.5% | 26.1% |
| right, street references | 69.4% | 72.3% | 69.1% | 28.0% | 29.2% | 25.7% |
| right, place references | 0% | 78.1% | 0.3% | 0% | 65.5% | 28.0% |
| other name | 5.3% | 6.4% | 23.8% | 7.6% | 8.7% | 33.1% |
| no address | 21.1% | 6.5% | 0.6% | 27.0% | 9.9% | 0.4% |
| conscription and street numbers as OSM | 0% | 34.5% | – | 0% | 33.2% | – |

None of the 6,000 features was right on `main` and isn't with the
change. Over all features of the two runs, not just the samples:

| | CZ main | CZ change | SK main | SK change |
|---|---:|---:|---:|---:|
| one-line addresses | 21,964 | 21,964 | 13,167 | 13,167 |
| with an address and house number | 15,426 | 19,157 | 8,619 | 11,873 |
| ... with `addr:place` | 0 | 2,569 | 0 | 2,930 |
| ... with `addr:streetnumber` | 0 | 5,452 | 0 | 3,296 |

- **libpostal is no better.** It finds a number more often, since it
  always returns something, but its street is wrong four to five
  times as often (24% and 33% *other name*, against 6% and 9%), and it
  puts a village into `road` (`Stankovany 133`) or `city`, so it
  can't tell a village address from a street. Slovakia's 28% right
  place references are mostly lines with a postcode
  (`85, 04417 Slanská Huta`), where it gives the village as `city`.
- **Village addresses are most of the gain.** Of the 744 `addr:place`
  addresses in the two samples, 691 have the reference's place and
  number. 42 more have a reference with a street, in villages where
  OSM's addresses have both; 36 of them have the right
  `addr:conscriptionnumber`. 11 have another place than the
  reference.
- **Slovakia stays low because of single numbers.** Of the 2,046
  Slovak addresses whose street is right, 49% give one number that
  is OSM's `addr:streetnumber` (`Kláštorná ulica 5` for `18/5`), and
  10% OSM's `addr:conscriptionnumber`. No parser can add the other
  number; only OSM can (see below). In Czechia, these are 8% and 5%
  of 2,311.

### Not yet handled

- **Single numbers.** `Hlavná 8` where OSM has `2/8`. Handled since
  [#1307](https://github.com/brawer/osmdiffs/issues/1307) where OSM's
  addresses nearby have both numbers; see "House numbers from OSM".
  Where they don't, such an address shouldn't be suggested if the
  building already has one.
- **`Praha 12` as a place.** In these runs, `Praha 12` stayed
  unparsed in 615 Packeta lines. `Praha` is a place around them, but
  Packeta also gives `addr:state=Praha`, so the line's `Praha` counted
  as that tag's value and left `12` on its own. Since
  [#1307](https://github.com/brawer/osmdiffs/issues/1307), a district
  number after a tag's value counts as understood, as after a place.
- **Swapped numbers.** `Krnovská 218/669` and `Branišovská 43/233`
  where OSM has `669/218` and `233/43`. Handled since #1307 where
  OSM's addresses nearby have them; see "House numbers from OSM".
- **Abbreviations in OSM.** `Osvoboz. pol. vězňů`, `Vít. Nezvala`
  and `Čsl. armády` are OSM's names; ATP writes them out. Handled
  since [#1307](https://github.com/brawer/osmdiffs/issues/1307), see
  above. In the runs on the extracts of 22 December, 37 more Czech
  and 26 more Slovak addresses find their street. Where OSM's road
  and its addresses spell a street differently, as `Československé
  armády` and `Čsl. armády` in Tábor, the road's name now wins for
  an ATP line that writes it either way.
- **Evidence numbers.** `č. ev.` (`addr:provisionalnumber`, 10% of
  OSM's Czech addresses) is rare in ATP and not handled.
- Shops, malls and hosts in brackets (`(Kaufland)`, `OC Futurum`)
  stay unparsed, as elsewhere.

### House numbers from OSM

Since [#1307](https://github.com/brawer/osmdiffs/issues/1307),
`import_osm` builds a house-number index (`osm-house-numbers.table`)
of the OSM nodes and ways that have an `addr:street`, an
`addr:conscriptionnumber` of digits and an `addr:streetnumber` of
digits with at most one letter, and no `addr:housenumber` other than
the two together. Only Czech and Slovak addresses are tagged so. Like
the address-street index, it files each address in its S2 cell of
about 1 km, a way at its first node, and `conflate` looks at the cell
of the feature and the eight around it. For an address on a street in
Czechia or Slovakia:

- A single number that just one of OSM's addresses on that street
  nearby has as its `addr:streetnumber`, or just one as its
  `addr:conscriptionnumber`, gives both: `Kláštorná ulica 5` gives
  `18/5` and `Kláštorná ulica 18` does too. If one address has it as
  its street number and another as its conscription number, or two
  addresses as the same one, it stays alone. After `č.p.` only the
  conscription number counts.
- Two numbers that OSM's addresses there only have the other way
  round are swapped: `Krnovská 218/669` gives `669/218`.

In the openstreetmap.fr extracts of 22 December 2026, the index has
540,506 rows for Czechia (16.2 MB) and 733,714 for Slovakia (22.5 MB).
On the planet, it should be about 40 MB, since few addresses
elsewhere have both numbers.

Run on these extracts with AllThePlaces of 19 December, against the
run without the index. The reference is OSM's nearest address within
60 m of the feature, if it is on the same street; it often is a
neighbouring house, so *neither* is not always wrong. *Was right*
is mostly a feature whose nearest OSM address has the single number
alone, inside or beside a building that has both.

| | CZ single | CZ swapped | SK single | SK swapped |
|---|---:|---:|---:|---:|
| changed | 1,928 | 100 | 3,830 | 51 |
| ... now as the reference | 1,205 | 69 | 2,113 | 30 |
| ... as the reference before | 145 | 2 | 144 | 0 |
| ... neither | 286 | 17 | 862 | 15 |
| ... no reference on the street | 292 | 12 | 711 | 6 |

69 Czech and 345 Slovak single numbers stayed alone because OSM's
addresses nearby have them as both kinds of number.

## France

### How well the rules did

In the published `conflated.parquet` of 2026-12-09, we took the
723,566 ATP features in metropolitan France (by location, and with
`addr:country=FR` or none). 461,718 have a one-line address, and 59.4%
of these were found. Of the found ones, 3.3% have a part left unparsed,
and these parts are not the problem: they are mostly shopping centres
and the zones that French addresses name after the street
(`Centre Commercial Carrefour`, `C. Cial Leclerc`, `ZAC Bonne Source`,
`ZI Sud`), notes (`Dans la station Total`), post boxes (`BP 13`, `CS
41037`) and the shop names that `amazon_locker_fr` puts first
(`Intermarché Bidart, 143 Avenue de Bayonne`, 2,762 lines). The lines
that aren't found are. 60% of them have no digit at all, mostly La
Poste's post boxes (`PLACE DE L EGLISE`), schools, libraries and
defibrillators (`Le Bourg`), and Renault's dealers, whose
`addr:street_address` lacks the street type (`de la resistance`).
There is nothing to suggest for them.

We then ran `conflate`, built from `main` (commit `7ce2b0c`), on
three regions, with the ATP run `2026-12-19-13-33-01` and the
openstreetmap.fr extracts of 22 December 2026: Île-de-France, dense
and urban, Brittany, with many lieux-dits, and Provence-Alpes-Côte
d'Azur. Only the features inside each region count.

| region | addresses | found | unsplit | no street | ambiguous |
|---|---:|---:|---:|---:|---:|
| Île-de-France | 45,230 | 73.3% | 13.9% | 12.6% | 0.2% |
| Brittany | 17,659 | 57.3% | 27.8% | 14.8% | 0.1% |
| Provence-Alpes-Côte d'Azur | 24,483 | 54.8% | 27.1% | 18.0% | 0.1% |

Nearly all unsplit lines have no house number. Of the lines whose
street wasn't found, we compared the street, folded, with the
`addr:street` of OSM's addresses within about 500 m. In Île-de-France,
of 5,695:

- **Articles and prepositions** (667): `Boulevard Magenta` for
  `Boulevard de Magenta`, `rue Miromesnil` for `Rue de Miromesnil`,
  `AVENUE GENERAL LECLERC` for `Avenue du Général Leclerc`, and the
  other way round, `RUE DE LA BOETIE` for `Rue La Boétie`.
- **What follows the street without a comma** (361): the postcode and
  town after a dash (`1 Rue Jean Mermoz - 92500 Rueil-Malmaison
  (Hauts-de-Seine)`, as `audika_fr` and `burger_king_fr` write them), or
  without one (`5 boulevard Beaumarchais Paris 75004`, `Rue Vivienne
  75002 Paris`), a zone (`rue du Perray - ZAC de Coquerive`), a post
  box (`RUE DES BALLETIERES BP 8229`).
- **`bis` and `ter` as a letter before the street** (131): banks and
  La Poste write `52 B AVENUE DU MARECHAL FOCH` and `22 T RUE LEGENDRE`,
  where OSM has `52 bis` and `22 ter`. Other spiders write a letter
  there (`2 A Rue du Méjou`, OSM `2 A`).
- **Abbreviations libpostal lacks** (29): `PDT` (`président`), `Cr`
  (`cours`), `Chem.` (`chemin`), `Chau.` (`chaussée`), `FBG`
  (`faubourg`), and `1er` for OSM's `Ier` (`rue François 1er`).
- **Text before the house number** without a comma, which the
  general rules don't split: `McDonald's 116 Boulevard Victor Bordier`,
  `C Cial My Place Auchan 200 avenue de la Division Leclerc`,
  `Galeries Lafayette Haussmann 40, boulevard Haussmann`.
- **Lieux-dits**, in Brittany mostly: `3 LE HAUT BOIS`, `50 Lieu-dit
  Trélidan`, `6 LIEU DIT LES HAUTES BERGERIES`, which OSM's addresses
  give as `addr:place`. Fewer than we expected: 161 of Brittany's 2,610
  lines without a street.
- **A year after a date** taken for the house number: `PLACE DU 19
  MARS 1962` gave the street `PLACE DU 19 MARS` and the number `1962`.

The rest is mostly a street that isn't within the lookup radius, or a
street OSM doesn't have.

### The rules

In `french.rs` and `conflate`, only where the feature is in France
(by `addr:country`, or else by its location), and each only if the
street isn't found as written:

- **Tails.** The street is tried again up to a dash between spaces, a
  five-digit postcode, `BP`, `CS` or `Cedex`, a building or floor
  (`Bât B`, `RDC`, `1er étage`), and without the town of `addr:city`
  at its end (`Rue de Sevres Boulogne-Billancourt`). What was cut off
  stays unparsed, unless it is the postcode or a place around the
  feature.
- **Letters.** A single letter before a street type (`rue`, `avenue`,
  `bd`, ...) goes to the house number: `B` as `bis`, `T` as `ter`, any
  other as written after a space (`2 A`).
- **Articles and prepositions.** `de`, `du`, `des`, `la`, `le`, `les`,
  and `d'` and `l'` (also without their apostrophe, as in `RUE D
  ISLY`), are left out of both names before they are compared
  (`find_without_particles`). Only if just one street nearby fits:
  `Rue de Lyon` and `Rue Lyon` side by side stay ambiguous.
- **Text before the number.** If a line gives no address otherwise, it
  is searched for a house number of up to four digits, maybe with `bis`
  or `ter`, followed by a street type (`number_and_street`). Not after
  a road's name (`RN 10 Route de Chartres`), a post box or building
  (`Boîte 1055`), or another number (`19 et 21 rue`, `22 24 AVENUE`,
  `6.8, rue`): of several numbers, the rules can't tell which OSM has.
- **Lieux-dits.** France joins the countries of the village rule of
  [Germany, Austria and Switzerland](#germany-austria-and-switzerland),
  with the number before the name (`3 LE HAUT BOIS`), if it has fewer
  than five digits, and without `Lieu-dit`, `Lieu dit` or `LD` before
  it. Only OSM's addresses nearby count, not place nodes or admin
  units: these are mostly villages and towns with streets, and `15
  PLOUGUERNEAU` is no address.

Everywhere: the abbreviations above are added to
`street_abbreviations_extra.txt`; a year after a day and month (`Place
du 19 Mars 1962`, `Rue du 1er Mai 1945`) is part of the street; and
`Francia` counts as a country name.

### Results

The same three regions:

| region | found before | found after | articles | tails | letters | text before | lieux-dits |
|---|---:|---:|---:|---:|---:|---:|---:|
| Île-de-France | 73.3% | 77.4% | 915 | 552 | 177 | 170 | 20 |
| Brittany | 57.3% | 62.3% | 529 | 212 | 80 | 50 | 30 |
| Provence-Alpes-Côte d'Azur | 54.8% | 59.9% | 685 | 375 | 86 | 99 | 5 |

(The counts are of all features in the box around each region, the
shares of those inside it.) Where the matched OSM feature has
`addr:street` and `addr:housenumber`, the newly found addresses in
Île-de-France agree with it on 220 of 284; 25 name another street,
mostly OSM disagreeing with itself (the road `Avenue du Maréchal
Foch`, the building `Avenue Maréchal Foch`, or `Boulevard de
Sébastopol` and `Boulevard Sébastopol`), and 39 another house number
(`104 bis` where the building is `104`, `43/45` for `47`).

The share of found lines with an unparsed part rises from 4.3% to
5.3% in Île-de-France, from 4.3% to 5.5% in Brittany and from 5.9% to
7.9% in Provence-Alpes-Côte d'Azur, since the newly found lines carry
the shop, zone or brand that kept them from being found
(`McDonald's`, `ZAC de Coquerive`).

### Compared with libpostal

As for Czechia and Slovakia, we took from each region a sample of
3,000 ATP features with a one-line address (no spider more than 300),
each paired with the nearest OSM address within 60 m whose
`addr:housenumber`'s digits appear in the line. That OSM address is
the reference. OSM France puts many addresses into `associatedStreet`
relations, without `addr:street` (in Île-de-France, 735,939 houses of
52,972 relations, against 524,758 addresses with `addr:street`); their
street is the relation's `name`. The same lines go through libpostal
1.1 (`parse_address`, with the country `fr`, and with ATP's postcode and
city appended to an `addr:street_address`). libpostal's street counts as
right if it equals the reference after folding case and accents, as a
lookup in OSM would make it; ours must be the reference's spelling.

- *right*: street as the reference's, and the house number as its
  `addr:housenumber`, without spaces and case.
- *other street*: a street that isn't the reference's, after folding.
- *no address*: neither street nor house number.

| | IDF main | IDF change | IDF libpostal | BZH main | BZH change | BZH libpostal | PACA main | PACA change | PACA libpostal |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| street right | 79.8% | 84.7% | 76.3% | 73.2% | 78.9% | 71.8% | 70.2% | 76.2% | 65.3% |
| number as OSM | 77.8% | 82.4% | 87.6% | 77.7% | 83.8% | 92.7% | 75.9% | 82.8% | 92.7% |
| right | 71.5% | 75.7% | 68.0% | 68.6% | 73.5% | 66.8% | 66.6% | 71.9% | 61.5% |
| other street | 6.2% | 6.6% | 23.3% | 7.9% | 9.2% | 27.7% | 8.2% | 9.8% | 34.5% |
| no address | 13.2% | 7.7% | 0.2% | 17.0% | 10.0% | 0.1% | 19.8% | 11.9% | 0.0% |

None of the 9,000 features was right on `main` and isn't with the
change. libpostal finds a number more often, since it always returns
something, but its street is wrong three to four times as often: it
keeps shop and centre names in `road` (`centre commercial marques
avenue a6`), cuts names at `Saint` or `des` (`boulevard saint` for
`Boulevard Saint-Michel`, `place des etats` for `Place des
États-Unis`), and takes the postcode for the house number when the
line has no comma (`16 RUE BARATTE CHOLET 94100 SAINT MAUR DES
FOSSEES`). Where only libpostal is right now, it is mostly OSM's
addresses spelling the street otherwise than its road (`Avenue
Maréchal Foch` and `Avenue du Maréchal Foch`, `Rue Saint-Ferreol` and
`Rue Saint-Ferréol`), which counts against us only because our
spelling is the road's; or a floor after the number (`17 rue Rastègue
2 étage`).

Scripts: `address-france/` in the project files.

### `associatedStreet` relations

OSM France keeps many of its addresses as the houses of
`type=associatedStreet` relations, without `addr:street`; the street
is the relation's `name`, or, in a few hundred relations in
Brittany, its `addr:street`. `import_osm` now gives such a house the
relation's name in the address-street index
([brawer/osmdiffs#1310](https://github.com/brawer/osmdiffs/issues/1310)).
With the openstreetmap.fr extracts of 22 December 2026 and the ATP
run `2026-12-19-13-33-01`, the addresses that go into the index grow
from 437,167 to 1,083,921 in Île-de-France and from 412,506 to
685,525 in Brittany. The planet has some 580,000 such relations with
8.5 million houses.

The effect on the lookups is small, because the index only holds the
names that no street nearby has, and most relations are named as
their street is. In Île-de-France, 48 of 51,798 features got another
address (35,178 found, then 35,196), and in Brittany 15 of 23,706
(11,021, then 11,032). We compared each changed street with the
nearest OSM address within 60 m whose house number is in the line,
taking the relation's name for a house without `addr:street`:

| region | better | worse | neither | no reference |
|---|---:|---:|---:|---:|
| Île-de-France | 31 | 4 | 5 | 8 |
| Brittany | 8 | 0 | 1 | 6 |

The better ones are streets now found (`Rue d'Égreville`, `Rue
Verollot`, `Rue Colbert`, `Route d'Illien Ar Gwenn`), and streets now
spelled as the houses there are where the road's name differs (`Rue
du 8 Mai 1945` for the road's `Rue du Huit Mai 1945`, `Rue
Saint-Denis` for `Rue de Saint-Denis`, `Rue Paul Vaillant-Couturier`
for `Rue Paul Vaillant Couturier`). The worse ones are where OSM
disagrees with itself: a relation `Place Stalingrad` points at the
road `Place de Stalingrad`, and along one `Rue Paul Vaillant
Couturier` some houses have the hyphen and others don't. Two lines
on `Place des Prés Hauts`, which OSM knows only from three addresses
and no road, aren't found any more; we haven't found out why.

### The rest of #1310

The other cases of
[#1310](https://github.com/brawer/osmdiffs/issues/1310), measured as
in [`associatedStreet` relations](#associatedstreet-relations), on
Île-de-France and Brittany, `main` (commit `c3504ea`) against the
change:

| region | found before | found after | ambiguous before | ambiguous after |
|---|---:|---:|---:|---:|
| Île-de-France | 35,196 | 38,669 | 104 | 48 |
| Brittany | 11,033 | 13,341 | 16 | 11 |

- **Lines without a house number** now give the street alone, as
  `addr:street` without `addr:housenumber`, if the line starts with a
  street type and has no digit before its first comma (`PLACE DE LA
  MAIRIE`, `RUE DU CHATEAU, CS 21037`): 2,275 in Île-de-France and
  1,767 in Brittany, mostly La Poste's post boxes and offices,
  libraries and schools. A line of one to five words without a type,
  digit or comma (`de la resistance`, `jean moulin`, as Renault's
  dealers write them) gives the one street nearby whose name is the
  same once its type and the articles and prepositions on both sides
  are left out: 1,056 and 528. Where the feature was matched to an
  OSM feature with an `addr:street`, the two agreed for 383 of the
  467 other lines and 159 of the 173 Renault lines. Many of the
  others name a shopping centre's own street, or the street of the
  centre's entrance (`Centre Commercial Créteil Soleil`, `Parvis de
  la Défense` and `Le Parvis`).
  We also tried lieux-dits without a number (`Le Bourg`, `LOCHRIST`)
  as `addr:place`: 101 lines, but only 3 of the 18 matched to an OSM
  feature with an address agreed with it, mostly because a shopping
  centre or a business park is taken for the place (`Centre
  Commercial Arcades`, `PARC LANN`). So these are left alone.
- **Two house numbers** joined with `et`, `à`, `au`, `&`, a comma or
  a space (`19 et 21 rue du Mont Valérien`, `7 à 9 Rue Amélie
  Evrard`, `20 22 avenue Roger Salengro`) give both numbers: 76 lines
  in Île-de-France and 8 in Brittany. The second number must be
  larger, by at most 20, and neither may have `bis` or `ter`. Of the
  nearest OSM addresses within 60 m, 51 of the 63 in Île-de-France
  are on the same street. `et`, `&` (*and*) and a comma name both
  numbers, and give a list, `19;21` and `33;35`, as the Portuguese
  `828 e 840` gives `828;840`. `à`, `au` (*to*) and a space give a
  range, `7-9` and `20-22`, as `19-21 rue …` already did. At first,
  all of them gave a range (#1399). In the ATP run of 26 December, we
  looked at OSM's addresses within 150 m on the same street for the
  French lines with two numbers, using OSM's address nodes in France. Where
  OSM has both numbers in one address, it has a range for 16 of the
  lines with a space and none of them a list; for `et`, 2 a range
  and 3 a list; for `&`, 2 a range; for a comma, 1 a list. Mostly,
  though, OSM has the two numbers apart: for 14 of the 39 `et` lines
  with an address nearby, and 32 of the 74 space lines. Across
  France, OSM writes two numbers in one address about as often with
  `;` as with `-`: 1,706 and 1,949 when they are two apart, 313 and
  586 when further. So OSM doesn't settle it, and the words do: `19
  et 21` is two numbers. When they are two apart, as for nearly all
  of these lines, a list and a range name the same houses. When
  further apart, as in `2 et 8`, OSM nearby had the numbers in
  between as addresses of their own for both such lines, which a
  range would have taken in. Nearly all comma lines are two apart.
- **A dot after the number** (`632. AVENUE DE PROVENCE`, `98. AVENUE
  DU 18 JUIN 1940`, as Caisse d'Épargne writes them) splits as the
  Greek `96. LAVRIOU Ave.` did, with a French street type after the
  dot. Six lines in Île-de-France.
- **`B` is not always `bis`**, but mostly: of the lines with a
  letter before the street (`17 B RUE DES TOURNEBALLETS`) whose
  number OSM has nearby with a letter or `bis`, OSM has `bis` for
  55 and `B` for 10 from banks, insurers and La Poste, and `bis` for
  17 and `B` for 8 from other spiders. So `B` stays `bis` for all.
- **Several streets with the same name nearby** were the ambiguous
  lines, we thought. But in a run, nearly all of Île-de-France's 104
  are spellings of one street that differ only in case, accents or
  punctuation (`Rue du Plat d'Etain` and `rue du plat d'etain`, `Rue
  Kléber` and `Rue Kleber`, `Rue des Lys` and `rue des Lys`), in as
  many cells around the feature. When such spellings tie, the only
  one with a capital letter wins, or else the only one with the most
  letters outside ASCII. This applies everywhere, not only in
  France. Of the 104, 48 stay ambiguous, as `Rue de l'Arc en Ciel`
  and `Rue de l'arc-en-ciel`, or `Avenue des Noës` and `Avenue des
  Noés`, and a few streets in two communes (`Avenue Gallieni` and
  `Avenue du Général Gallieni`), for which ATP's postcode or city
  could still decide.

Scripts: `address-france-1310/` in the project files.

### Not yet handled

- **Initials**: `Avenue P.V. Couturier`, `R P VAILLANT COUTURIER` and
  `Rue J.Macé` for `Paul Vaillant-Couturier` and `Jean Macé`, as in
  Slovakia. Handled since
  [#1310](https://github.com/brawer/osmdiffs/issues/1310), everywhere
  but in Czechia and Slovakia, which have a rule of their own: if no
  street fits otherwise and the line has an initial or a word cut
  short with a dot (`Parv.`), each such word may stand for a word of
  OSM's name that it starts, word by word. A street type that
  libpostal's dictionaries abbreviate may be so at the start or end
  (`R`, `AV`, `BD`), and at least one other word must be the same.
  In the run on Île-de-France of 22 December with AllThePlaces of 19
  December, 118 more addresses find their street (`R P VAILLANT
  COUTURIER` → `Rue Paul Vaillant-Couturier`, `AV F ET IRENE JOLIOT
  CURIE` → `Avenue Frédéric et Irène Joliot-Curie`, `Parv. de la
  Défense` → `Parvis de la Défense`), and none loses it.
- **Lieux-dits without a number** (`Le Bourg`), see above.
- **A street with two spellings that tie** otherwise than by case or
  accents, and streets of one name in neighbouring communes.

## Greece

### The format

A Greek address names the street, mostly in the genitive, then the
house number: `Ερμού 28`, `Σταδίου 38`, `Ηρώων Πολυτεχνείου 113–115`.
OSM Greece tags streets with their full `name`, which for avenues
often starts with `Λεωφόρος` (avenue), while many of its addresses
leave the type out (`Λεωφόρος Κηφισίας` on the road, `Κηφισίας` on
the buildings). In the published `conflated.parquet` of 2026-12-09,
only 2,918 of the one-line addresses of AllThePlaces features in
Greece had their street found. AllThePlaces writes them in a few ways:

- **In capitals**: `ΛΕΩΦ. ΚΗΦΙΣΙΑΣ 142`, `ΠΥΛΗΣ 4`. Lowercased letter
  by letter, `Σ` gives `σ`, but Greek writes `ς` at the end of a
  word, so no street ending in `ς` matched: 4% of the lines in
  capitals with a final `Σ` were found, against 50% of the others.
- **With or without `Λεωφόρος`**, often abbreviated as `Λεωφ.` or
  `Λ.`, on either side: `Λεωφ. Λαυρίου 67` where OSM's road is
  `Λαυρίου`, and `ΚΗΦΙΣΙΑΣ 205` where it is `Λεωφόρος Κηφισίας`. Also
  `Οδός` (street): `Εγνατία Οδός 152`.
- **In another case**: `Εγνατίας 156` for `Εγνατία`, `Ακτής Μιαούλη`
  for `Ακτή Μιαούλη`, `Αγνώστου Στρατιώτη` for `Αγνώστου Στρατιώτου`,
  `ΛΑΡΙΣΑΣ` for `Λαρίσης`.
- **With a first name as an initial, or without it**: `Μ. Καραολή`
  and `Καραολή` for `Μιχαήλ Καραολή`, `Ελ. Βενιζέλου`, `Βασ. Όλγας`,
  and in another order: `Ιακώβου Ράλλη` for `Ράλλη Ιάκωβου`. Long
  words are cut with a slash: `Κων/λεως` for `Κωνσταντινουπόλεως`,
  `Θεσ/νίκης`.
- **In Latin letters**, in many spellings: `OMIROU 69`,
  `Panepistimiou 9`, `ELEFTHERIOU VENIZELOY 85`, `Dhmokratias 11`,
  `Kifisias Ave`; BP writes the number first: `96. LAVRIOU Ave.`.
  Some Greek words have Latin letters that look Greek: `Mαντείων`,
  `ΛEΩΦΟPOΣ EIPHNHΣ`.
- **A Greek letter after the house number**: `Πειραιώς 76Α`, `Σώρου
  31β`. OSM keeps it Greek (3,053 of the 3,956 house numbers with a
  letter in the extract below).
- **At a corner**, with `&` or `και` (*and*), and a number on one
  street or both: `Ηρώων Πολυτεχνείου 59 & Γλάδστωνος 2`, `Σοφοκλέους
  & Βικέλα 1`, `Αιόλου 93 & Σοφοκλέους`. Some streets have `&` in
  their name: `Καραολή & Δημητρίου`.
- **A kilometre on a road**: `5ο χλμ ΕΟ Καρδίτσας - Αθηνών` (5th
  km of the national road), `2ο ΧΛΜ ΓΙΑΝΝΙΤΣΩΝ-ΘΕΣΣΑΛΟΝΙΚΗ`, `17o χλμ.
  Λεωφόρος Λαυρίου`, `Λεωφόρος Κ. Καραμανλή 4ο χλμ.`, `12 Xlm
  Eth.Odoy Thes/Nikis-Edessas`, `5th Km Nat.Road Karditsas-Athinon`,
  or the road in `addr:street` and `80ο χλμ` in `addr:housenumber`.
  The road is a pair of towns, in the genitive, often after `Ε.Ο.`
  (national road), `Π.Ε.Ο.` (old national road), `Ν.Ε.Ο.` (new
  national road) or `Επαρχ. Οδός` (provincial road). OSM names such
  roads by the towns of their section, in either order and often in
  the nominative (`Θεσσαλονίκη - Νέα Μουδανιά`, `Αθήνα - Θεσσαλονίκη -
  Εύζωνοι`), and puts the kilometre in many places: of the 333
  features in the Greece extract below with a kilometre in an `addr:*`
  tag, 105 have the whole line in `addr:street` (`8ο χλμ ΕΟ Κατερίνης
  Θεσσαλονίκης`), 84 in `addr:place`, 74 the road in `addr:street` and
  `4ο χλμ` in `addr:housenumber`, 24 the number in `addr:housenumber`
  and `χλμ` or `km` in `addr:unit`, and 32 have `addr:milestone`, 22 of
  them with the whole line in it.
- **A town after the house number**, without a comma: `ΛΕΡΟΥ 9
  ΠΕΡΙΣΤΕΡΙ`, `Μητροπόλεως 12 Θεσσαλονίκη 546 24`, mostly from
  `masoutis_gr`; or **before the street**, with a dash: `ΛΑΜΙΑ -
  ΛΕΩΝΙΔΟΥ 9`.
- **Notes in brackets**, often the street's other name: `28ης
  Οκτωβρίου (Πατησίων) 107`, `Λ ΑΘΗΝΩΝ (ΚΑΒΑΛΑΣ) 292`.
- **Cyprus** writes its addresses the same way, and OSM Cyprus names
  many streets in Latin letters: `Leoforos Spyrou Kyprianou` for
  `Σπύρου Κυπριανού 5`.

### The rules

- **Final sigma.** `ς` folds to `σ` (`fold` in
  `src/matchers/street.rs`, and `fold_tokens`), everywhere. This
  changes `match_key`, so `MATCH_KEY_VERSION` is 2 and the admin-unit
  table gets rebuilt.
- **Greek letters in house numbers.** `house_number_len` in
  `split.rs` takes a Greek letter after the digits as it takes a
  Latin one, but not `ο` or `η`, which make an ordinal (`10ο χλμ.`,
  `25η Μαρτίου`).
- **A number first, with a dot**, before a street with an English
  type: `96. LAVRIOU Ave.` gives `LAVRIOU Ave.` and `96`
  (`split_dotted_number_first`). The type must be there, so that
  dates (`1. Mai`) don't pass.
- **Greek names.** Only in Greece and Cyprus (by `addr:country`, or
  else by location), if no street of the name is found otherwise,
  `find_greek` in `src/pipeline/conflate/address/greek.rs` compares names
  word by word (`src/matchers/address/greek.rs`): each word in Latin
  letters, in one spelling for the many (`ου`, `ou` and `u` as `u`;
  `η`, `ι`, `υ`, `ει`, `οι` and `y` as `i`; `μπ` and `b` as `v`; `ντ`
  and `nt` as `d`; `χ`, `ch` and `h` as `h`; double letters once);
  without a final `s`, and with a final `i` for `u` or `a`
  (`Στρατιώτη`, `Στρατιώτου`; `Λαρίσης`, `Λαρίσας`), but not `a` for
  `u` (`Ελευθερίας` is not `Ελευθερίου`); without `Λεωφόρος`, `Λεωφ.`,
  `Λ.`, `Οδός`, `Ave`, `Str.` and the like; and with an abbreviation
  (a word with a dot, or of one or two letters) standing for any word
  it starts, or with a slash for any word it starts and ends. At least
  one word of four letters or more must be written out on both sides.
  First, names with as many words are tried (`Ακτής Μιαούλη` is
  `Ακτή Μιαούλη`, not `Μιαούλη`); then names with more words in OSM
  (`Τσιμισκή` for `Ιωάννη Τσιμισκή`), but not a number or `Πάροδος`
  (side street) or `Παράδρομος` (service road) that the line doesn't
  have, or with more words in the line, if these are abbreviations
  (`Πλ. Κοραή` for `Κοραή`). Each time first among the roads, then
  among OSM's addresses. Since this is loose, just one street nearby
  may fit, or several that fit each other with as many words, such as
  `Λεωφόρος Κηφισίας` and `Κηφισίας`; of these, the spelling of OSM's
  addresses nearby wins, as in "Germany, Austria and Switzerland".
  Counted as `greek` in `conflate.address: street lookups`.
- **Corners.** Only in Greece and Cyprus, if the street isn't found as a whole,
  `lookup_greek_corner` splits it at `&` or `και`. With a number on
  both streets, the address is on the first; with one number, on the
  street it follows: `Ηρώων Πολυτεχνείου 59 & Γλάδστωνος 2` gives
  `Ηρώων Πολυτεχνείου` and `59`, `Σοφοκλέους & Βικέλα 1` gives
  `Βικέλα` and `1`, in both cases with the other street as
  `addr:street:corner` if OSM has it nearby. Of the 263 such corners
  in the sample below, the nearest OSM address is on our
  `addr:street` for 177 and on our `addr:street:corner` for 41.
  Counted as `greek_corner`.

- **Kilometres** (#1311). In Greece and Cyprus, a number, maybe an
  ordinal (`5ο`, `17o`, `5th`), then `χλμ`, `χιλ`, `ΧΜ`, `Χιλιόμετρο`,
  `Xlm` or `km`, gives a road and kilometre (`split_greek_milestone` in
  `src/matchers/address/milestone.rs`): the road after it, up to a
  comma or bracket, or else the one before the number. `41, 5 KM`
  is 41.5, but `10, 2ND KM` is 2. A road with `&` or `και` is a
  corner, and goes to the rules above. With the road in `addr:street`,
  an `addr:housenumber` such as `80ο χλμ` or `5th km.` gives the same.
  The road is looked up as other roads with kilometres are (see
  "Roads and kilometres"), and then, if not found, by its towns
  (`find_greek_road`, `greek_road_key` in `greek.rs`): without road
  types and acronyms (`Ε.Ο.`, `Εθνικής Οδού`, `Επ. Οδ.`, `Λεωφ.`,
  `N.R.`, `Nat.Road`), each word in Latin letters as for "Greek
  names" and without its case ending (`Αθηνών` and `Αθήνα` give
  `athin`, `Ιωαννίνων` and `Ιωάννινα` `ioannin`), in any order. First
  the roads with the same towns, and both or neither old (`Π.Ε.Ο.`,
  `Παλαιά`, `Old`); then those with more towns (`Αθηνών -
  Θεσσαλονίκης` on `Αθήνα - Θεσσαλονίκη - Εύζωνοι`), old or not, since
  OSM rarely says which is the old road. The tags are the road in
  `addr:street` and the kilometre in `addr:milestone`, as elsewhere,
  since OSM Greece has no one way for them (see above). Counted as
  `greek_road`. The same lookup by towns also serves a street with a
  dash and a house number (`Ε.Ο. Τρικάλων - Ιωαννίνων 156`).
- **A town or a corner after the house number.** In Greece and
  Cyprus, a line that the general rules leave unsplit, with a street,
  a house number (`9`, `62Α`), and words without digits after it, maybe
  with a postcode (`546 24`), gives the street and the number
  (`split_greek_line` in `greek.rs`); the town is left out. If these
  words start with `&` or `και`, the line goes to the rules of
  corners: `Αγίου Γεωργίου 9 και Σπάρτης` gives `Αγίου Γεωργίου`, `9`,
  and `Σπάρτης` as `addr:street:corner`. A number glued to the street,
  as in `ΚΩΝ/ΝΟΥ ΚΑΡΑΜΑΝΛΗ146`, is split off too.
- **A town before the street, and notes in brackets.** In Greece and
  Cyprus, if a street isn't found, the lookup tries its part after a
  town and a dash (`ΛΕΩΝΙΔΟΥ` for `ΛΑΜΙΑ - ΛΕΩΝΙΔΟΥ`, but not for `Λ.
  ΑΘΗΝΩΝ - ΚΟΡΙΝΘΟΥ` or `Ε.Ο. Τρικάλων - Ιωαννίνων`, roads between
  towns), then the street without a note in brackets at its end, then
  the note (`28ης Οκτωβρίου` and `Πατησίων` for `28ης Οκτωβρίου
  (Πατησίων)`); see `greek_street_parts`. Counted as `greek_part`.
- **Cyprus.** All the Greek rules apply in Cyprus too.

### How we measured

Pipeline runs of `main` (7ce2b0c) and of the change, on the Greece
extract of geo2day.com with data up to 2026-12-21 and the AllThePlaces
run `2026-11-28-13-32-35` (the one of the published
`conflated.parquet`), in a box around Greece. Of the 11,001 one-line
addresses of features with `addr:country=GR` (8,157 with a digit), a
sample of 2,611, no spider more than 300, each paired with the
nearest OSM address within 60 m whose house number's digits appear
in the line. That OSM address is the reference. The same lines went
through libpostal (its latest commit, with the country `gr`, and
with ATP's postcode and city appended to an `addr:street_address`).
libpostal's street counts as right if it equals the reference after
folding case, accents and the final sigma, or if libpostal's own
expansions of the two meet, as a lookup in OSM with libpostal would
make it (`λεωφ. κηφισιασ` for `Λεωφόρος Κηφισίας`, `omirou` for
`Ομήρου`). Scripts: `address-greece/` in the project files.

### Results

| | `main` | change | libpostal |
|---|---:|---:|---:|
| right (street and house number as the reference) | 31.5% | 66.9% | 41.7% |
| right, with `Λεωφόρος` and `Οδός` left out on both sides | 32.1% | 67.9% | 48.0% |
| street as the reference | 33.7% | 71.7% | 45.3% |
| house number as the reference | 38.0% | 81.4% | 83.1% |
| another street | 7.1% | 16.6% | 51.4% |
| no address | 59.1% | 11.7% | 2.8% |

Over all 11,001 lines, the address was found for 2,699 on `main` and
5,659 with the change; `greek` found 2,794 streets and
`greek_corner` 301 corners in the whole run. None of the sampled lines
that `main` got right is wrong with the change, and of the 2,401
addresses that `main` found, one is lost (`ΣΕΒΑΣΤΕΙΑΣ 9`, where OSM
spells the street both `Σεβαστείας` and, with a wrong `σ`,
`Σεβαστειασ`, which now fold the same and are in as many cells).

Of the 433 sampled addresses whose street isn't the reference's, 188
are names of which one contains the other (`Λεωφόρος Ανδρέα Συγγρού`
on the road, `Ανδρέα Συγγρού` on the building; `Τσιμισκή` and
`Ιωάννη Τσιμισκή` both in OSM), 44 have the reference's street as
`addr:street:corner`, 25 differ only by `Λεωφόρος`, and 17 have a
reference spelled in Latin letters (`Aspasias`, `Dedalou`). Most of
the remaining 159 have their own street right, as the line says,
and the nearest OSM address with that number is on another street;
a few are wrong, mostly lines with a town or a mall before the
street. Where the matched OSM feature has `addr:street`, ours is the
same for 85.0% (565 of 665) on `main` and 81.8% (1,306 of 1,596) with
the change.

### Compared with libpostal

libpostal finds a house number in more lines, as it always returns
something, but its street is another than the reference's for half
of them: it keeps `Λεωφ.`, towns and malls in the street, lowercases
`ΚΗΦΙΣΙΑΣ` to `κηφισιασ` with the same wrong sigma, and can't know
that OSM calls `Κων/λεως` `Κωνσταντινουπόλεως` or `Τσιμισκή` `Ιωάννη
Τσιμισκή`. Of the sampled lines, 730 are right only with our rules,
73 only with libpostal's, and 1,017 with both. Where only libpostal is
right, the line mostly has a town after the house number without a
comma (`ΛΕΡΟΥ 9 ΠΕΡΙΣΤΕΡΙ`, `ΠΑΥΛΟΥ ΧΑΡΙΣΗ 13 ΚΟΖΑΝΗ`), a mall before
the street (`City Link Panepistimiou 9`), or OSM spells the street
two ways in as many cells, which leaves our lookup ambiguous.

### Kilometres, towns and Cyprus (#1311)

Pipeline runs of `main` (0.10.2) and of the change, on the Greece and
Cyprus extracts of geo2day.com with data up to 2026-12-29 and the
AllThePlaces run `2026-12-19-13-33-01`, in a box around both. The
sample is drawn as in "How we measured" above, with libpostal left
out; the reference is OSM's nearest address.

| | Greece `main` | Greece change | Cyprus `main` | Cyprus change |
|---|---:|---:|---:|---:|
| one-line addresses | 10,214 | 10,214 | 726 | 726 |
| with a street found | 5,833 | 6,351 | 177 | 398 |
| sampled | 2,483 | 2,483 | 131 | 131 |
| right (street and house number as the reference) | 67.9% | 69.0% | 22.1% | 46.6% |
| street as the reference | 73.0% | 74.5% | 23.7% | 48.9% |
| house number as the reference | 82.7% | 84.2% | 36.6% | 71.8% |
| another street | 15.9% | 16.4% | 14.5% | 26.7% |
| no address | 9.9% | 7.7% | 61.8% | 24.4% |

In both countries, no sampled line that `main` got right is wrong
with the change. Of the 1,111 Greek lines with a kilometre, `main`
found 54 and the change 449, with 395 gained and none lost; the 53
that `main` had found it took the kilometre for the house number
(`37 KM ATHINON-SOUNIOU AVE.` gave `37` on `Αθηνών - Σουνίου`), and
they now have it in `addr:milestone`. The sample counts these lines
as wrong, since the reference has a house number, but their street
is mostly the reference's. `greek_road` found 392 roads and
`greek_part` 12 streets in the whole Greek run.

In Cyprus, most of the gain is from the Greek names, since OSM
Cyprus names many streets in Latin letters (`Leoforos Spyrou
Kyprianou`, `Kantaras`) that the lines write in Greek, or the other
way round. Most lines with another street than the reference have
the same street in the other script, as OSM Cyprus has both spellings
in different places (`Θεσσαλονίκης` on the road, `Thessalonikis` on
the address nearby); a few are wrong, such as `101 Paphos Street`
on the motorway `Αυτοκινητόδρομος Λεμεσού - Πάφου`. Turkish lines in
the north (`Ecevit Street 55` for `Ecevit Caddesi`) also gain, as
`Street` and `Avenue` are dropped from both sides.

Scripts: `address-greece-1311/` in the project files.

### Not yet handled

- **Roads that OSM names by another section**: the national road 5
  is `Αντιρρίου - Ιωαννίνων` in OSM near Ioannina, where addresses
  call it `Ε.Ο. Ιωαννίνων - Αθηνών`. Matching by `ref` (`ΕΟ5`) would
  need a table of which towns each road joins. Of the 1,111 lines with
  a kilometre in the Greece extract, 662 are still not found, mostly
  for this reason or because the road has no name in OSM; some name
  the towns in English (`Old National Road Athens-Thiva`).
- **City blocks**: `28ης ΟΚΤΩΒΡΙΟΥ (ΟΤ.75)`, `Ο.Τ. 51`.
- **Malls before the street**: `City Link Panepistimiou 9`.
- Lines without a digit (village names, `ΛΙΜΕΝΑΣ ΧΕΡΣΟΝΗΣΟΥ`) have
  nothing to suggest.

## Finland and Estonia

### The format

In the production run of 21 December 2026 (`conflated-20261221`),
AllThePlaces gave 22,778 one-line addresses in Finland and 2,104 in
Estonia. 8.0% of the Finnish ones and 30.0% of the Estonian ones
split into no address at all, and 3.1% and 3.9% only partly. Sorted
by why:

- **A staircase and apartment after the house number.** Finnish
  addresses write the staircase (*porras*) as a letter, then the
  apartment (*asunto*), or `as` and the apartment: `Pengerkatu 11 A
  2`, `Asematie 6 as 4`, `Kauppakatu 4-6 as 1`. Swedish ones write
  `bst` (*bostad*), shops `LH` (*liikehuoneisto*). The general rules
  took `Pengerkatu 11 A` for the street and `2` for the house number.
  670 lines, nearly all `posti_fi`.
- **`tn` in Estonian street names.** The state's address register
  (ADS) adds `tn` (*tänav*, street) to street names, and Omniva,
  Venipak, uDrop and others copy it: `Pikk tn 18a, Toila alevik,
  Toila vald, Ida-Viru maakond`. OSM Estonia names these streets
  without it, as `Pikk`, but keeps `mnt` (*maantee*), `pst`
  (*puiestee*), `tee` and `põik`; of the 69,700 named highways in the
  Estonian extract, 21,400 have a name of one word. 372 lines.
- **A street without a house number**, as Rinki's recycling points,
  Suomi.fi's service points (`ptv_fi`) and others give them:
  `Aittatie`, `Lapinlahden puistikko`, `Rakvere mnt`. About 500
  Finnish lines have no digit at all; some of those are names of
  shops, malls or stations (`Asematunneli`, `Mall of Tripla`).
- **A dash at the end**, as Toyota writes its Finnish dealers:
  `Jamatie 1 -`. 138 lines.
- **Two streets**, joined by `/`, mostly Rinki: `Utintie 88 /
  Lennostontie 2`, `Tuottajantie / Yrittäjäntie 1`. Bilingual towns
  give the Swedish and the Finnish name of one street: `Vasavägen 1 -
  Vaasantie 1`, `Museigatan 8/Museokatu 8`.
- **Floors** as `2. krs` (*kerros*), `2.krs`, `2 krs.`, and `3. ja 4.
  krs`, left unparsed after an address that was found.
- **The county and municipality** after the address, as ADS writes
  them: `Tallinn, Harju maakond` with uDrop's `addr:state=Harju`,
  `Tartu linn, Tartu maakond`.

OSM Finland tags the apartment, if at all, mostly in `addr:unit`,
with the staircase letter: of the 295 matched OSM features in Finland
with `addr:unit`, most have `addr:housenumber=1` and `addr:unit=A` or
`B 1`; 13 put all of it in `addr:housenumber` (`41 A 4`). The
[Fi:Key:addr](https://wiki.openstreetmap.org/wiki/Fi:Key:addr) page
describes `addr:unit` for an apartment or office, and `addr:door`
for its door.

### The rule

In `finnish.rs` and `conflate`:

- In Finland (by `addr:country`, or else by location; Åland
  counts too), a line whose first part ends with a house number, a
  staircase letter or `as`, `bst` or `LH`, and an apartment number
  gives the street and house number, and `addr:unit` with the rest as
  written: `Pengerkatu 11 A 2` is `addr:street=Pengerkatu`,
  `addr:housenumber=11` and `addr:unit=A 2`; `Asematie 6 as 4` has
  `addr:unit=as 4`. ATP's own `addr:unit` wins, as for other units.
- In Estonia, a street that isn't found as written is tried without
  `tn`, `tn.` or `tänav` at its end: `Pikk tn` is OSM's `Pikk`.
- In Finland and Estonia, a line that splits into nothing and has no
  digit up to its first comma is a street, if it has one to four
  words there, the last of which ends like a Finnish or Swedish street
  name (`-tie`, `-katu`, `-kuja`, `-polku`, `-tori`, `-vägen`,
  `-gatan`, ...) or is an Estonian street word (`tee`, `mnt`, `pst`,
  `põik`, ...), and OSM has that street nearby. The address then has
  `addr:street` alone.
- In Finland and Estonia, a line that isn't found and joins two parts
  with `/` (not between two digits, as in `13/15`) or ` - ` is tried
  half by half: the first half that is found gives the address. If
  the other half names another street that OSM has nearby, that is
  `addr:street:corner`; if it names the same street, as the Swedish
  and Finnish names do, it is understood too. A house number on the
  other street stays unparsed, since OSM has no tag for it.

Everywhere:

- In `split.rs`, a `-` or `–` at the end of a line, after a space, is
  dropped.
- In `floor.rs`, `krs`, `kerros` (Finnish), `korrus` (Estonian),
  `vån` and `våning` (Swedish) are floor words, and `ja` and `och`
  join floors, as `and` does. A plain number before `krs` or `kerros`
  counts as an ordinal, as in `2 krs.`.
- In `unparsed.rs`, the Estonian words for a county, municipality,
  town, district of a town, small town and village (`maakond`,
  `vald`, `linn`, `linnaosa`, `alev`, `alevik`, `küla`) after a
  known place, or a value of the feature's tags, count as understood:
  `Harju maakond` with `addr:state=Harju`.

### How we measured

Pipeline runs of `main` (aad9d85) and of the change, on the
openstreetmap.fr extract of Finland of 27 December 2026 and the
geo2day extract of Estonia of the same day, and the AllThePlaces
features of run 2026-12-12-13-32-53 in boxes around each country
(without the address and tree spiders `fi_ryhti_addresses`,
`no_kartverket_addresses` and `city_of_helsinki_trees_fi`, whose
features have no one-line address). Rows count for a country by
their `addr:country`, or else by `address.context`. Each row whose
address changed was compared with the OSM feature it matched, where
that feature has an `addr:street`. Scripts: `address-fi-ee/` in the
project files.

### Results

| | FI main | FI change | EE main | EE change |
|---|---:|---:|---:|---:|
| one-line addresses | 22,411 | 22,411 | 1,763 | 1,763 |
| parsed fully | 88.9% | 93.8% | 61.9% | 84.7% |
| parsed partly | 3.2% | 3.3% | 4.8% | 2.6% |
| not parsed | 7.9% | 2.9% | 33.3% | 12.7% |

No address that was found on `main` is lost. Of the addresses that
are new with the change, where the matched OSM feature has an
`addr:street`:

| | street as OSM | number as OSM |
|---|---:|---:|
| FI, with an apartment (`addr:unit`) | 48 of 50 | 36 of 50 |
| FI, street without number | 48 of 50 | – |
| FI, other (dash at the end, two streets) | 44 of 53 | 41 of 53 |
| EE, without `tn` | 27 of 27 | 26 of 27 |
| EE, two streets | 0 of 4 | 0 of 4 |

- **Most new addresses have no OSM address to compare with**: 606
  of the 656 Finnish ones with an apartment, mostly `posti_fi`, which
  matched OSM features that have no address, or none at all.
- **Numbers that differ** for the apartments are mostly OSM features
  that put all of it in `addr:housenumber` (`2 A 98`, `3 A 37`).
- **Two streets with a number each are two addresses** of a corner
  building, and OSM has the one or the other. Over all such lines
  whose matched OSM feature has a street, OSM had the first 24 times
  and the second 5 times in Finland, and each 3 times in Estonia. We
  keep the first.
- 45 Finnish addresses that were found before now also have
  `addr:floor`.

### Not yet handled

- **Malls and stores after the address**: `Savarinkatu 9, Prisma`,
  `Leppävaarankatu 3-9, Kauppakeskus Sello` (*shopping centre*),
  `Ahtri 9, Nautica Keskus`. They stay unparsed, as elsewhere.
- **Staircases alone**: `Koskikatu 27, A-rappu`; and buildings,
  `Kalevantie 2 A-talo` (*building A*).
- **Post office boxes**: `PL 22` (*postilokero*), from
  `palokuntahaku_fi`.
- **Villages without a number** in Estonia: `Kaasiku küla, Saue
  vald, Harju maakond`, which name no street.
- **A house number range with a letter**: `Tehtaankatu 27-29 A`, 13
  lines, still doesn't split.

## Sweden and Norway

### The format

In AllThePlaces run 2026-12-26-13-32-33, 36,719 one-line addresses
lie in Sweden and 25,215 in Norway. On `main`, 23.6% of the Swedish
and 12.7% of the Norwegian ones split into no address at all. The
streets that weren't found were compared with the named highways and
`addr:street` values of OSM within 5 km. Sorted by why:

- **Another spelling of the street type.** Norwegian has two written
  standards, Bokmål and Nynorsk, and an older spelling, and
  Kartverket's official names, which OSM Norway follows, mix them:
  one street is `Industriveien`, `Industrivegen` or `Industrivei`,
  another `Torvgata`, `Torvgaten` or `Torvgate`. Spiders write
  whichever they like. Of the 1,812 Norwegian lines that split into a
  street and number that OSM didn't have, 892 had a street within
  1 km that differs only in this way, or in spaces, dots and the
  shortened types below; 134 more differ by `oe` and `aa` for `ø` and
  `å`, or a genitive `s`. In Sweden it is rarer (172 of 6,239).
- **Shortened types**: `Aslak Boltsgt.` for `Aslak Bolts gate`,
  `Skøyenv` and `Storetveitvn.58` for `-veien`, `Göteborgsv.` for
  `Göteborgsvägen`, `V Järnvägsg.2`, mostly from `maes_dkv`.
- **Spaces and joins**: `Lagergrensgatan` for `Lagergrens gata`,
  `MATTJOHANSSONS VAG` for `Mått Johanssons väg`, `CO Lunds gate` for
  `C.O. Lunds gate`.
- **The genitive `s`**, there or not: `Hässleholmvägen` for
  `Hässleholmsvägen`, `Kong Oscar Gate` for `Kong Oscars gate`.
- **A street without a house number**: `Tammerforsgatan`,
  `Folketshusvägen`, `Hemnevegen`, `Horsensgatan, 654 65 Karlstad`,
  as `maes_dkv`, `apcoa`, `ica_se` and others give them. About 2,400
  Swedish and 1,400 Norwegian lines didn't split; many of them are
  places, malls, stations or airports (`Frölunda Torg`, `Kista
  Galleria`, `Oslo Lufthavn`).
- **A house number joined to the street**: `Hjulhamnsg.6`,
  `Nybrogatan74`, 69 lines.
- **Villages instead of streets** in Sweden: of the 6,239 Swedish
  lines that split into a street OSM didn't have, 4,964 are
  PostNord's letter boxes (`postnord_letter_boxes_se`), whose
  addresses name a village or farm and a number (`GÄLLERSTA 312`,
  `OTTENBY FÅGELSTATION 401`), as Swedish rural addresses do. OSM has
  most of these places nowhere within 5 km.

### The rule

In `scandinavian.rs` and `conflate`, in Sweden and Norway (by
`addr:country`, or else by location):

- A street that isn't found otherwise is compared by a key that
  leaves out spaces and punctuation, writes `aa` and `oe` as one
  letter (as `å` and `ø` fold to), takes a genitive `s` off the name
  before the type, and takes the type as its kind: `gatan`, `gata`,
  `gaten`, `gate`, `gt` are one kind; `vägen`, `väg`, `veien`,
  `vegen`, `vei`, `veg`, `vn`, `v` another; and `plassen`, `plass`,
  `platsen`, `plats`, `pl`; `allé`, `allén`, `alléen`; `torg`,
  `torget`. `Industrivegen` and `Industriv.` are `Industriveien`,
  `Aslak Boltsgt.` is `Aslak Bolts gate`, `Kjoepmannsgata` is
  `Kjøpmannsgata`. Only the address may shorten the type; OSM's name
  must spell it out. A shortening to `g` needs a dot, since many
  places end in `g` (`Solberg`). The name before the type keeps at
  least three letters, four before a single-letter shortening. If
  several streets nearby fit, as `Ringveien` and `Ringvegen` may,
  none is taken.
- A line whose first part ends with a number joined to the street,
  after a letter or a dot (`Hjulhamnsg.6`, `Nybrogatan74`), splits
  there if the general rules leave it unsplit. Roads such as `Rv72`
  or `E4` don't, since the word before the number has fewer than
  three letters.
- As in Finland and Estonia, a line without a digit up to its first
  comma is a street without a house number if its last word ends as
  a Swedish or Norwegian street name does (`-gatan`, `-vägen`,
  `-väg`, `-gata`, `-gate`, `-veien`, `-vegen`, `-vei`, `-plass`,
  `-torg`, ...) and OSM has the street nearby; and a line that joins
  two streets with `/` or ` - ` is tried half by half.

### How we measured

Pipeline runs of `main` (d0d994e) and of the change, on Geofabrik's
extracts of Sweden and Norway of 30 December 2026, and the
AllThePlaces features of run 2026-12-26-13-32-33 in a box around each
country, keeping those whose `addr:country` is the country or empty
(without `no_kartverket_addresses`, whose 2.6 million features have
no one-line address). Rows count for a country by their
`addr:country`, or else by `address.context`. Each new address with
a house number was compared with OSM's house addresses within 500 m;
Norway has all of Kartverket's addresses in OSM, Sweden far fewer.
Scripts: `address-se-no/` in the project files.

### Results

| | SE main | SE change | NO main | NO change |
|---|---:|---:|---:|---:|
| one-line addresses | 36,719 | 36,719 | 25,215 | 25,215 |
| parsed fully | 75.3% | 77.9% | 85.3% | 90.5% |
| parsed partly | 1.2% | 1.3% | 2.1% | 2.3% |
| not parsed | 23.6% | 20.8% | 12.7% | 7.3% |

No address that was found on `main` is lost or changed. 929 Swedish
and 1,179 Norwegian addresses are new: 224 and 935 with a house
number, 705 and 244 a street alone. Of the new ones with a house
number, compared with OSM's house addresses within 500 m:

| | SE new | SE found on `main` | NO new | NO found on `main` |
|---|---:|---:|---:|---:|
| OSM has this street and number | 95 (42%) | 46.7% | 815 (87%) | 93.3% |
| OSM has the street, not the number | 71 | 27.0% | 96 | 5.8% |
| another street has the number within 100 m | 6 (2.7%) | 0.7% | 15 (1.6%) | 0.5% |
| OSM has no address with the street nearby | 52 | 25.5% | 9 | 0.4% |

- **Another street with the number** is mostly a street that OSM
  spells two ways: a road `Haakon VII's gate` among addresses on
  `Haakon VIIs gate`, a road `Trondheimsvegen` with addresses on
  `Trondheimsvegen - Jessheim`.
- Of the 153 new Swedish streets without a number whose matched OSM
  feature has an `addr:street`, 106 have that street. The others are
  mostly fuel stations that give the road they lie on, where OSM
  gives the side street of their address: `Lundavägen` for an OSM
  station on `Lindegårdsvägen 1`.
- The spelling rule found 259 streets in Sweden and 1,126 in Norway,
  the streets without a number 761 and 306, two streets 13 and 7.

### Not yet handled

- **PostNord's letter boxes**, 4,964 Swedish lines that name a village
  or farm with a number (`GÄLLERSTA 312`), which OSM mostly doesn't
  have as a street or a place nearby.
- **Malls and stores before or after the address**: `Kista Galleria,
  Danmarksgatan 13`, `Storgata 8, Lofotsenteret`. They stay unparsed,
  as elsewhere.
- **Floors** as `5tr`, `2 tr` (*trappor*), `1.etasje`, `2.etg`.
- **Oslo postcodes without their leading zero** (`Nydalsveien 17, 484
  Oslo` for `0484`), 80 lines, all from `apcoa`, a spider bug.
- **Initials and directions** before the name: `Fr. Nansensgt.` for
  `Fridtjof Nansens gate`, `V Järnvägsg.` for `Västra Järnvägsgatan`.
- **County roads** as `Fv60 330`, and a number written twice,
  `Lyngveien 34 34`.
## Denmark

### The format

In AllThePlaces run 2026-12-26-13-32-33, 14,619 one-line addresses
lie in Denmark. On `main`, 87.5% of them parsed fully, 4.4% partly
and 8.0% not at all. Of the 790 lines that split into a street and
number that OSM didn't have, the streets were compared with the
named highways and `addr:street` values of OSM within 5 km. Sorted
by why:

- **`ø`, `æ` and `å` spelt another way**: `Oestergade` for
  `Østergade`, `Industrivaenget` for `Industrivænget`, `Norrevanget`
  for `Nørrevænget`, mostly from `maes_dkv`; and the old `aa` for the
  `å` of today, either way round: `Fåborgvej` for OSM's
  `Faaborgvej`, `Alborgvej` for `Aalborgvej`, `Møllegårdsvej` for
  `Møllegaardsvej`. With spaces left out (`Kongenskvarter` for
  `Kongens Kvarter`) and the type's article added or dropped
  (`Hovedgaden` for `Hovedgade`), 191 lines.
- **The genitive `s`**, there or not (`Frederikssundvej` for
  `Frederikssundsvej`, `Gunnar Clausen Vej` for `Gunnar Clausens
  Vej`), and the **shortenings before the name**: `Gl.` for `Gammel`,
  `Nr.` for `Nørre`, `Sdr.` for `Søndre`, `Skt.` and `Sct.` for
  `Sankt`, `St.` for `Store` or `Sankt` (`Gl. Køgelandevej` for
  `Gammel Køge Landevej`, `St. Graabroedrestræde` for `Store
  Gråbrødrestræde`). 85 lines.
- **Misspellings**, 236 lines with a street within 1 km that is
  close but not the same (`Krieersvej` for `Kriegersvej`, `Berdgade`
  for `Bredgade`, `Tolbodvej` for `Toldbodvej`). These are left as
  they are.
- **Nothing like it within 5 km**, 213 lines: airports, malls and
  towns (`Lufthavnsvej`, `Fisketorvet Shopping`, `Randers`).
- **The floor and side after the house number**: `Kingosgade 17 st
  tv`, `Amagerbrogade 55 st. th.`, `Øster Farimagsgade 32st`, `Algade
  6, st. tv.`, `Bredgade 25, 1. sal`. `st.` (*stuen*) is the ground
  floor, `1. sal` the first floor, and `tv`, `th` and `mf` (*til
  venstre*, *til højre*, *midt for*) the door on the left, on the
  right or in the middle. 62 lines didn't split, and about 90 more
  kept the floor unparsed.
- **The postal district after the postcode**. Danish postcodes name a
  postal district, whose name is often not a place in OSM: a town
  with a letter for its part (`8000 Aarhus C`, `2450 København SV`,
  `5220 Odense SØ`, `7470 Karup J`, `4800 Nykøbing F`), or a village
  far from the address (`Kirkegade 59, Hjordkær, 6230 Rødekro`,
  mostly from `ok_dk`). These made most of the 648 partly parsed
  lines.

### The rule

In `danish.rs` and `conflate`, in Denmark (by `addr:country`, or else
by location):

- A street that isn't found otherwise is compared by a key that
  leaves out spaces and punctuation, writes `ae`, `oe` and `aa` as
  one letter each (as `æ`, `ø` and `å` fold to), writes out `Gl.`,
  `Gml.`, `Gamle`, `Nr.`, `Sdr.`, `Ndr.`, `Skt.`, `Sct.`, `Kgs.` and
  `Ll.` before a name, and `St.` as both `Store` and `Sankt`, and,
  if the name ends in a street type, takes a genitive `s` off the
  name before the type and takes the type as its kind: `vej` and
  `vejen`, `gade` and `gaden`, `allé` and `alléen`, `plads` and
  `pladsen`, `stræde` and `strædet`, `torv` and `torvet`, `vænge` and
  `vænget`, `boulevard` and `boulevarden`, and `kvarter`. Only the
  address may shorten the type (`Pl.`, `Str.`, `Kvt.`, `Blvd.`). The
  name before the type keeps at least three letters, a name without a
  type five. If several streets nearby fit, as `Skolevej` and
  `Skolevejen` may, none is taken.
- A line whose first part ends with a house number, a floor and maybe
  a side (`Kingosgade 17 st tv`, `Classensgade 11 A. St. Tv.`,
  `Øster Farimagsgade 32st`) splits before the floor if the general
  rules leave it unsplit.
- A floor right after the house number, or as the next part of the
  line, goes to `addr:floor`, as written: `st`, `st.`, `stuen` are
  `0`, `kld.` is `-1`, `1. sal`, `1.sal`, `2. etage` and a bare `1.`
  are their number. The side after it (`tv`, `th`, `mf`, also joined
  as in `st.tv.`) counts as understood, but gets no tag: OSM in
  Denmark has no `addr:door` on any feature with a house number
  (Denmark extract of 31 December 2026), and it would say which door
  of a building a shop has, not where the shop is. `St 1`, `St. 170
  Kronen` (shop numbers in malls) and `Tommerup St` (a station) are
  no floor, since more follows or precedes in their part.
- The name after a postcode of four digits, the rest of its part of
  at most four words, counts as understood: `Aarhus C`, `Rødekro`.
  It is masked where the line has it, so that `Gl Ejby` in
  `Nørregade 129, Gl Ejby, 5592 Ejby` is still looked up as a place
  of its own.

### How we measured

Pipeline runs of `main` (a48268f) and of the change, on the
openstreetmap.fr extract of Denmark of 31 December 2026, and the
AllThePlaces features of run 2026-12-26-13-32-33 in a box around
Denmark, keeping those whose `addr:country` is `DK` or empty. Rows
count for Denmark by their `addr:country`, or else by
`address.context`. Each new address with a house number was compared
with OSM's house addresses within 500 m; OSM Denmark has nearly all
of the national address register's (DAR) addresses. Scripts: `address-dk/` in the project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 14,619 | 14,619 |
| parsed fully | 87.5% | 92.3% |
| parsed partly | 4.4% | 1.8% |
| not parsed | 8.0% | 5.9% |

No address that was found on `main` is lost or changed, other than
by a new `addr:floor` (67 of them). 298 addresses are new, all with
a house number, and 44 of them have a floor; 390 lines that parsed
partly now parse fully. Of the new ones, compared with OSM's house
addresses within 500 m:

| | new | found on `main` |
|---|---:|---:|
| OSM has this street and number | 261 (87.6%) | 86.8% |
| OSM has the street, not the number | 34 | 12.4% |
| another street has the number within 100 m | 1 | 0.4% |
| neither | 2 | 0.4% |

- **The street, not the number** is mostly a range (`Faaborgvej
  108-118`, `Dronningmølle Strandvej 556-558`), which OSM gives
  number by number, as for the addresses found on `main`.
- **Another street with the number** is `Abenravej 118`, which is
  `Aabenraavej`, though OSM's addresses there give another road.
- The spelling rule found 272 streets, the floor rule 112 floors,
  and 1,403 lines have a postal district after their postcode.

A floor glued to the house number, which the general rules split off,
is a floor too: `Vesterbrogade 167st. tv` gives `167` and the ground
floor ([#1456](https://github.com/brawer/osmdiffs/issues/1456)).

### Not yet handled

- **Misspelt streets**, 236 lines with a close street nearby
  (`Krieersvej`, `Berdgade`, `Lyngby Storsenter`). An edit distance
  would find most, but also take `Nybovej` for `Nyborgvej`.
- **Malls and centres before or after the address**: `Tarupcentret,
  Rugvang 36`, `Skovvangen 42, Kolding Storcenter`, `Lyngby Storcenter
  1`. They stay unparsed, as elsewhere.
- **Shop numbers after the floor** in malls: `Frederiksborgvej 221,
  st. 11`, `Herlev Hovedgade 25, St 1`, `Merkurvej 1, A st, 14 Herning
  Centret`.
- **Districts after a postcode in another part**: `Vesterbrogade 2B,
  1620, Kbh V`, `Grønnegade 38 st. tv, 1107, København K`.
- **Motorway service areas**: `Sønderjyske Motorvej 685, Øst`.

## Iceland

### The format

In the production run of 30 December 2026 (`conflated-20261230`),
AllThePlaces gave 401 one-line addresses in Iceland by `addr:country`
or location, and 42.1% of them split into no address at all. Sorted
by why:

- **Streets in the dative case.** Icelandic declines street names,
  and an address often gives the street as in "at the street", in the
  dative: `Kringlunni 4-12` for OSM's `Kringlan`, `Bjarkargötu 4` for
  `Bjarkargata`, `Hagasmára 1` for `Hagasmári`, `Dalvegi 18` for
  `Dalvegur`, `Kauptúni 6` for `Kauptún`. OSM Iceland names streets in
  the nominative, as the national address register (Staðfangaskrá)
  does. Pósturinn (`posturinn_is`), Toyota, Nissan, H&M and others
  write the dative, also in ASCII: `Saevarhofda 2` for `Sævarhöfði`.
  About 70 lines.
- **The postcode after the town.** Icelandic postcodes have three
  digits, and some spiders put them last: `Hunabraut 2, Blonduos, 540`,
  `Hallgrímstorg 1, Reykjavík, 101`. The general rules took the town
  and the postcode for a street and its house number, as in `Via Roma,
  6`. 24 lines, 21 of them from InstaVolt (`insta_volt_gb`), which also
  gives `addr:country=GB` for its chargers in Iceland.
- **No address**: airports (`Keflavik International Airport`), malls
  (`Kringlan Mall`, `Glerártorg`), farms and sights (`Gullfoss`,
  `Skaftafell`, `Þingvellir`), mostly from car rentals and Pósturinn's
  letter boxes. About 60 lines.
- **Misspelt streets**: `Bankastreati 14`, `Vatsmyrarvegur 10`,
  `Bildhofda 6` for `Bíldshöfða` (dative of `Bíldshöfði`), `Eyrarvegur
  2` for `Eyravegur`.
- **Positions far from the street**: some of Pósturinn's letter boxes
  lie kilometres away from the street they name (`Iðndalur 2`,
  `Brákarbraut 13-15`, `Túnbraut 1-3`), and one at latitude 0.

### The rule

In `icelandic.rs` and `conflate`, for places in Iceland by
`addr:country` or by location, whatever their `addr:country` says:

- A street that isn't found as written is tried in the nominative: if
  its last word is the dative of the last word of a street nearby, by
  the ending of OSM's name, and the words before are the same, it is
  that street. `-gata` gives `-götu`, another `-a` gives `-u`, `-an`
  and `-in` (a feminine noun with its article) give `-unni` and
  `-inni`, `-i` gives `-a`, `-ur` gives the stem with or without
  `-i`, `-ar` and `-ir` give `-um` (`-vellir` gives `-völlum`), and
  another consonant gives `-i`. The names are compared as
  `match_key` folds them, so ASCII spellings count too. Only one
  street nearby may fit; first among the roads, then among OSM's
  addresses.
- A line of three or more comma-separated parts gives the street and
  house number of its first part that is a street and a house number,
  skipping parts of a postcode and a town (`101 Reykjavik`), so that
  `Hunabraut 2, Blonduos, 540` is `Hunabraut 2`. Doing this
  everywhere, in `split.rs`, would have helped 2,500 lines of malls and
  postcodes worldwide (`Złota 59, Warszawa, 00-120`, `Beijing Rd 1109,
  Fortune Center, 1`), but broken about 130 that name a shop with a
  number first (`ENI Station pv.9495, Via Borremans, 15`, `Gulliver
  VOGHERA 2, Via C.Emanuele, 28`), so it is left to Iceland for now.

### How we measured

Pipeline runs of `main` (d0d994e) and of the change, on the movisda.io
extract of Iceland of 30 December 2026 and the AllThePlaces features
of run 2026-12-26-13-32-33 in a box around Iceland, with
`posturinn_is` from run 2026-12-05-13-32-33, as production used it.
Rows count for Iceland by location, so InstaVolt's count too. Each row
whose address changed was compared with the OSM feature it matched,
where that feature has an `addr:street`. Scripts: `address-iceland/`
in the project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 418 | 418 |
| parsed fully | 54.3% | 71.5% |
| parsed partly | 0.7% | 1.7% |
| not parsed | 45.0% | 26.8% |

77 addresses are new; 13 of their matched OSM features have an
`addr:street`, and all 13 have the same street, 11 the same house
number (OSM has `Laugavegur 66` for ATP's `66-68`, and `Kringlan`
without a number). Two addresses that `main` found were wrong and
changed: `Kaupvangur 9-11, Egilsstadir, 700` was the street
`Egilsstaðir` and the house number `700`, and is `Kaupvangur 9-11`
now; `Myvatn, Hraunsvegur 8, Reykjahlid, 660` was `Reykjahlíð 660`, and
now gives nothing, since no `Hraunsvegur` is near InstaVolt's point.

### Not yet handled

- **Adjectives declined before the street**: `Breiðumörk 21` for
  `Breiðamörk`, where the first part of the compound declines too.
- **The house number twice**: `Dalshraun 13 13`, `Grófinni 14a 14a`.
  Worldwide, 686 lines that end so split into nothing, mostly Zeeman
  in the Netherlands and Spain.
- **Malls and places without a street**, such as `Kringlan Mall` or
  `Smáralind 2`, and the misspellings above.

## Brazil and Portugal

### The format

In the published `conflated.parquet` of 2026-12-21, 49,889 Brazilian
and 23,077 Portuguese features have a one-line address. In Brazil,
24,573 of these were parsed fully, 4,075 partly and 21,241 not at all;
in Portugal, 5,926, 1,948 and 15,203. The causes we found by reading
the lines, in both `address_line.unparsed` and among those not found:

- **Prepositions left out.** The Portuguese post office (`ctt_pt`,
  7,199 lines not found) writes `R IGREJA, 5` for `Rua da Igreja`, and
  `LG N SRA GRAÇA` for `Largo de Nossa Senhora da Graça`. In Brazil
  too, `da`, `do` and `de` come and go.
- **No house number**: `Rua Capitão Afonso Pala`, from Portugal's
  bicycle-sharing systems and others.
- **Text after the number without a comma**: `Avenida Presidente
  Kennedy, 3010 Campo da Aviacao`, or with a dash, `AV.MORAES SALES,
  668-CENTRO`. In Brazil it is mostly the neighbourhood.
- **The type twice**: `Rua R BELO HORIZONTE`, `Avenida AV PAULISTA`,
  from Brazilian spiders such as `cacau_show` and `banco_do_brasil`
  that put a type in front of a street that has one.
- **No type**: `MARIZA DE SOUZA MENDES 31`, from `petrobras_br`.
- **Titles and old spellings**: `REGIS BITENCOURT` for `Régis
  Bittencourt`, `Luiz` for `Luís`, `Dr.` left out or added.
- **Number signs**: `nº65`, `n.º 3`, `n14`, `N. 71`; and a dot for the
  thousands in Brazil, `1.690`.
- **Roads**: `ESTR REGIONAL 222, 151`, where 222 is the road and 151
  the house, which gave `Estrada Regional` and the house number 222;
  and `RODOVIA BR 101 KM 116, N. 3200`.
- **Parts of buildings** left unparsed: `BOX 04`, `LUC 113` (*loja de
  uso comercial*), `Quiosque 209`, `SL 9`, `CJ 12`, `Fracção A`,
  `BLOCO B`, `Torre 2`, `4 ANDAR`, `R/C` (*rés-do-chão*).

### The rule

In `portuguese.rs` and `conflate`, only in Brazil and Portugal (by
`addr:country`, or else by location):

- A street that isn't found as written is compared again by its type,
  spelled out, and its name, in three steps: with saints and `N SRA`
  spelled out; then also without `da`, `do`, `de`, `das`, `dos` and
  `e`, and with the abbreviations of the dictionaries; then also
  without titles, and with the letters that spelling reforms changed
  made alike (`ph` and `f`, `th` and `t`, `y` and `i`, `z` and `s`,
  double letters). The type must be the same: `R IGREJA` is never
  `Travessa da Igreja`. As everywhere, only one street nearby may fit.
  A title isn't dropped if it leaves just one word (`Rua Doutor
  Silva`).
- In Brazil, a street with two types counts with the second.
- A line that gives nothing is split again: the street goes up to the
  first comma, dash, bracket, number sign, house number or word such as
  `Lote`, and the house number may follow right after that. Without a
  number, the address has `addr:street` alone.
- In Brazil, such a line may lack the type, if it has a house number or
  `S/N`, and all streets nearby with that name are one: `AMAZONAS 336`
  isn't found where there are a `Rua Amazonas` and an `Avenida
  Amazonas`.
- In Portugal, the number of an `Estrada Nacional`, `Regional` or
  `Municipal` isn't a house number if another number follows.
- A number after a kilometre is a house number with a sign, or after a
  comma with three digits or more.
- `3.370` is `addr:housenumber=3370`.
- `Box`, `LUC`, `SUC`, `Quiosque`, `SL`, `CJ` and `Fração` go to
  `addr:unit`, and `Bloco` and `Torre` to `addr:building`, without the
  word, as `Bldg B` does elsewhere.
- `Centro` and `CTO` (Brazil), a place after an old postcode of four
  digits (`4460 Custóias`, Portugal), and a repeated house number
  (`RUA MANAUS 207, 207`, Brazil) count as understood.

Everywhere, `4 ANDAR`, `3 E 4 ANDARES`, `2 PAVIMENTO` and `R/C` are
floors, `Loja nº1` and `Loja N. 104` are units without the sign, and
`n.º` before a number counts as understood.

### How we measured

Pipeline runs of `main` (086cc5e) and of the change, on the
openstreetmap.fr extracts of Portugal and of southeast Brazil (São
Paulo, Rio de Janeiro, Minas Gerais, Espírito Santo) of 29 December
2026, and the AllThePlaces features of run 2026-12-12-13-32-53 around
them. Rows count for a country by `address.context`. The rest of
Brazil was not measured. Each new address was compared with the OSM
feature that the row matched, where that has an `addr:street`. Scripts:
`address-br-pt/` in the project files.

### Results

| | PT main | PT change | BR main | BR change |
|---|---:|---:|---:|---:|
| one-line addresses | 22,880 | 22,880 | 23,290 | 23,290 |
| parsed fully | 25.7% | 46.1% | 52.8% | 67.8% |
| parsed partly | 8.4% | 19.2% | 8.4% | 12.7% |
| not parsed | 65.9% | 34.7% | 38.7% | 19.4% |

The Brazilian columns count only the lines in the four states of the
extract. A first version of this table counted all 31,670 Brazilian
lines of the run, and so also 8,380 outside them, for which the test
had almost no OSM data; it gave 38.9% to 50.0% parsed fully, 6.2% to
9.4% partly, and 54.8% to 40.6% not at all
([#1394](https://github.com/brawer/osmdiffs/issues/1394)).

No address that was found on `main` is lost. 16 changed their street or
number, all for the better: 8 Portuguese ones, 7 of them road numbers
that were taken for house numbers, and 8 Brazilian ones, 7 of them with
a house number after the kilometre.

| | street as OSM | number as OSM |
|---|---:|---:|
| PT, found on `main` | 995 of 1,268 | 776 of 976 |
| PT, new | 827 of 1,008 | 273 of 378 |
| BR, found on `main` | 1,996 of 2,410 | 1,343 of 1,658 |
| BR, new | 505 of 647 | 272 of 356 |

- **Most new addresses have no OSM address to compare with**: 6,158 of
  7,166 in Portugal, 3,973 of 4,620 in Brazil.
- **Streets that differ** are often spelled otherwise in OSM's address
  (`Av. Padre Cruz`, `Rua Nove de Julho`, `Avenida República`), or
  belong to an OSM feature on another street around the corner.
- **Brazilian streets without a type** are as good as the others: of
  231 with an OSM street to compare, 179 have the same one, against 318
  of 402 for the new ones with a type.

### More rules (#1394)

After the rules above, 7,965 of Portugal's 22,981 one-line addresses
were not parsed and 4,393 only partly; in the four states of southeast
Brazil, 3,786 and 2,874 of 19,799
([#1394](https://github.com/brawer/osmdiffs/issues/1394)). These rules
take on some of them, in `portuguese.rs`, `floor.rs`, `pobox.rs` and
`conflate`:

- **Two house numbers**, in Brazil and Portugal, as the French rule
  does: `10 a 16` (*to*) and `849 851` give the range `10-16` and
  `849-851`, and `828 e 840` (*and*) both numbers, `828;840`. Where
  the matched OSM feature has a number, OSM writes the ones with `e`
  mostly as both (`101;102`, `95;103`, `12, 14`) and the others
  mostly as a range (`10-16`, `67-83`) or one of them. The second
  number must be larger, by at most 20, and without a word between,
  on the same side of the street: `AV GETULIO VARGAS, 5 20` stays as
  it was, and so does `RUA EZEQUIEL RAMOS, 8 35`, whose 35 may be a
  shop.
- **`1 AND` and `2 PAV`** are floors in Brazil only: `and` is English
  elsewhere, and `Pav.` a *pavilhão* in Portugal.
- **`AP.149`**, `AP. 426` and `Ap591` are *apartados*, post office
  boxes, in Portugal only; elsewhere `Ap` is an apartment. As other
  boxes, they are counted in the `conflate.address: post office boxes`
  log line, and stay in `address.unparsed` until
  [#1365](https://github.com/brawer/osmdiffs/issues/1365) gives boxes
  a tag.
- **A street whose name ends in a number** keeps it, in Brazil and
  Portugal, if another number follows and a street of that name is
  nearby: `Rua de Infantaria 16, 106` is house 106 on `Rua de
  Infantaria 16`, and `Avenida do Regimento de Infantaria 13 13 40`
  house 40. Before, the street's number was the house number.
- **A shop, mall or petrol station before the street**, in Portugal:
  if the line gives nothing, it is split again from each later street
  type on, as in `MAR SHOPPING MATOSINHOS, AV DR OSCAR LOPES LOJA 1034`
  and `Galp Av. da Índia, 12`. The text before stays unparsed. A
  *bairro* doesn't count as a street here, nor does a line that starts
  with a type (`Rua 12 do Bairro da Calçada dos Mestres`).
- **Road numbers**, in Portugal, which OSM writes in `ref` as `EN 125`,
  `ER 1`, `EM 1044` and `EN 246-1`: `N 249`, `E. N. 10`, `EST. NAC.
  250/2`, `Estrada Regional 101` and `EN 125 - 5` are read as such,
  with a house number after a comma or sign (`EN 18, 19, COXERRO`,
  `ESTRADA NACIONAL 124, N 77`). On a road and kilometre, `N125` and
  `Estrada Nacional 125` now find the road with `ref=EN 125`.

#### Measured

As before, pipeline runs of `main` (b294d77) and of the change on the
openstreetmap.fr extracts of Portugal and of southeast Brazil of 29
December 2026, and the AllThePlaces features of run 2026-12-12-13-32-53
inside a bounding box around each. Rows count for a country by
`address.context`, and in Brazil only those in the four states. The
counts differ a little from those above, which came from another cut
of the same ATP run.

| | PT main | PT change | BR main | BR change |
|---|---:|---:|---:|---:|
| one-line addresses | 22,981 | 22,981 | 19,799 | 19,799 |
| parsed fully | 46.2% | 47.1% | 66.4% | 66.9% |
| parsed partly | 19.1% | 20.7% | 14.5% | 14.0% |
| not parsed | 34.7% | 32.3% | 19.1% | 19.1% |

- **No address is lost.** In Portugal, 549 lines are found that
  weren't, and 73 changed their number or street: 66 to two numbers,
  5 to a street that ends in a number, and 2 to another name of the
  same road (`EN 324` for `Estrada Nacional 324`). In Brazil, 43
  changed to two numbers, and 64 gained a floor.
- **The new ones mostly come from the shops before the street** (397
  in the run log) **and the road numbers** (99). A street and house
  number before a road and kilometre (`Av Mario Brito Nr 5546, Estrada
  Nac 107 Km 8.1`) keep the house number, as on `main`, when the
  kilometre's road is that street. Of the 120 new
  Portuguese addresses whose matched OSM feature has an `addr:street`,
  89 have the same one. The others are mostly roads on a kilometre
  that OSM names otherwise where the feature lies (`Avenida 25 de
  Abril` for `E. N. 10 - Km 5, 9`), or OSM addresses that copy ATP's
  whole line (`EN 206 - R JOAQUIM RIBEIRO MOURA`).
- **Post boxes**: the run log counts 112 *apartados* in Portugal,
  against 41 on `main`.

#### The lines that look regular but aren't found

Of the lines that weren't parsed on `main`, 4,149 in Portugal and
3,303 in southeast Brazil start with a street type and have a number or
`S/N`. We took the street as the line up to its first comma, dash,
number or `S/N`, and looked for an OSM road (`highway=*` with `name`)
or OSM `addr:street` with the same type and name, without
prepositions, within 5 km of the feature:

| | Portugal | Brazil |
|---|---:|---:|
| no such name within 5 km | 2,604 | 1,979 |
| the same name 1 to 5 km away | 401 | 235 |
| the same name within 1 km, only in OSM's addresses | 264 | 124 |
| the same name within 1 km, as a road | 35 | 17 |
| the same name within 1 km, spelled in several ways | 15 | 7 |
| another type within 1 km (`Rua` for `Avenida`) | 228 | 409 |
| another type 1 to 5 km away | 160 | 60 |
| initials or a shorter name within 1 km (`AV ALCEBIADES SABINO` for `Avenida Alcebíades Sabino dos Santos`) | 134 | 345 |
| initials or a shorter name 1 to 5 km away | 18 | 19 |
| but for a title within 1 km (`R D ANA CAMÕES MACHADO`) | 76 | 27 |
| but for a title 1 to 5 km away | 31 | 30 |
| no name after the type (`ESTR REGIONAL, 8`) | 183 | 51 |

So most of them are missing from OSM nearby, or named there too
differently for so simple a comparison. A street of the same type and
name further than 1 km away is mostly the street of another village:
`ctt_pt` gives `R IGREJA, S/N` for the post offices of many. Of those
within 1 km, most are in OSM only as the `addr:street` of an address,
not as a road; the address-street index didn't find these since most
have just one such address (see "More rules (#1400)" below). Another type within 1 km is the largest group that a
rule could take, in Brazil especially, but only where no other street
nearby has the name. Script: `address-br-pt-1394/unfound.py` in the
project files.

### More rules (#1400)

What [#1397](https://github.com/brawer/osmdiffs/pull/1397) left
([#1400](https://github.com/brawer/osmdiffs/issues/1400)), and the
quadra and lote of
[#1394](https://github.com/brawer/osmdiffs/issues/1394). In
`portuguese.rs`, `unit.rs`, `osm/streets.rs` and `conflate`:

- **The address-street index missed streets** that OSM has only in its
  addresses, because a name goes into a cell of it only if two
  addresses there have it, so that a typo doesn't become a street. Of
  the lines above whose street is in OSM within 1 km only as the
  `addr:street` of an address, 244 of 264 in Portugal and 105 of 124 in
  Brazil had just one address of that name nearby. In Brazil and
  Portugal, such names now go into an index of their own, the
  single-address-street index (`osm-single-addr-streets.table`), with
  17,188 rows for the Portuguese extract and 10,981 for the Brazilian.
  It is asked only after the roads and the address-street index, and
  before the guesses below, and only for a line's street with a type,
  as `PortugueseName` compares them, of an OSM name of the same type.
  So a single address's spelling (`Avenida República`) never stands in
  for the road (`Avenida da República`), a town that one address gives
  as its street (`Almancil`) is no street, and nor is `Estrada
  Nacional` without its number. If two single addresses nearby fit, the
  line isn't found by them. A first version put them into the
  address-street index itself, and lost 49 addresses that `main` found,
  to spellings that then were ambiguous, and changed 417, mostly to
  worse spellings.
- **Another type**, if no other street nearby fits, and only with two
  words or more besides prepositions and titles: `Rua Agenor Caldas`
  for `Avenida Agenor Caldas`, but `LG IGREJA` is no `Rua da Igreja`.
- **Initials and shorter names**, if no other street nearby fits: `AV
  ALCEBIADES SABINO` for `Avenida Alcebíades Sabino dos Santos`, `R D
  ANA CAMÕES MACHADO` for `Rua Dona Ana Camões Machado`, `AV HUMBERTO
  ALENCAR C BRANCO` for `Avenida Humberto de Alencar Castelo Branco`.
  The words must come in the same order, with two of them in full, and
  titles must agree once spelled out (`Prof.` is `Professor`, but
  `Doutor` is no `Capitão`). Neither rule takes a street cut off before
  a preposition, as `R 5 DE JANEIRO DE` of `R 5 DE JANEIRO DE 1998, 33`.
- **Several house numbers after a comma**, on the same side of the
  street and each larger than the one before by at most 20, as for the
  numbers after a space: `Rua Francisco Sá, 211, 215` gives `211;215`,
  `Rua Mário Graça 13, 15, 17, 19` gives `13;15;17;19`, and `nº 3, 5 e
  7` gives `3;5;7`. A unit or floor after a comma mostly has a word
  (`LOJA 02`, `14 ANDAR`), and a bare apartment number is mostly further
  away (`211, 1203`). `AVENIDA ALUISIO DA SILVA GOMES Nº 800, 158`,
  with a smaller number, stays as it was.
- **Several shops** with only spaces between them: `LOJA 02 04`, `LOJA
  20 21 36 E 37`, `LJS 01 02 03 E 04` give `Loja 02;Loja 04` and so on.
  Each number must have as many digits as the one before it and be
  larger, so that `Loja 5 2750 Cascais`, with an old postcode, is shop
  5, and `LOJA 1 2 ANDAR` is shop 1 on floor 2.
- **Quadra and lote**, block and plot, go to `addr:block` and
  `addr:plot`, without the word: `QD 15 LT 9` gives `addr:block=15`
  and `addr:plot=9`, `Lote 10` gives `addr:plot=10`, and `Lotes 3 e 4`
  `3;4`. OSM uses `addr:block` 293,446 times and `addr:plot` 133,768
  times, for blocks and plots elsewhere (`addr:plot` has values such as
  `Lote 1` and `Lt. 5`), against 3 for `addr:quadra` and 2 for
  `addr:lote` (taginfo, 31 December 2026).

#### Measured

Pipeline runs of `main` (6cbd59e) and of the change on the
openstreetmap.fr extracts of Portugal and southeast Brazil, fetched on
30 December 2026, and the AllThePlaces features of run
2026-12-12-13-32-53 inside a bounding box around each, counted as
before. The counts of `main` differ a little from those of #1397,
which ran on the extracts of the day before.

| | PT main | PT change | BR main | BR change |
|---|---:|---:|---:|---:|
| one-line addresses | 22,981 | 22,981 | 19,799 | 19,799 |
| parsed fully | 47.3% | 50.6% | 66.9% | 70.7% |
| parsed partly | 20.4% | 20.3% | 14.0% | 14.2% |
| not parsed | 32.3% | 29.1% | 19.1% | 15.1% |

- **No address is lost.** In Portugal, 732 lines are found that
  weren't, 369 have less unparsed text, and 16 changed; in Brazil, 790,
  160 and 14. Of the 30 changed ones, 19 have more house numbers
  (`211;215`, `13;15;17;19`), 2 the full name of a street (`Avenida
  Humberto de Alencar Castelo Branco`, as OSM's address has it), and
  `R BUGIO, 334` gives `Rua do Bugio` instead of `Rego - Bugio`. Some
  are worse: 3 take the spelling of a single address or of a road
  that differs from that of `main` only in a preposition or an initial
  (`Estrada Padre Elias V. Gonçalves` for `Estrada Padre Elias Vieira
  Gonçalves`, `Rua de Dona Filipa de Vilhena`), and 2 lines that name
  two streets now give the other one (`Repsol E.S. ROTUNDA DA
  CAVALEIRA, Avenida Orlando Raposo` gives `Estrada da Cavaleira`, from
  the roundabout).
- **Plots and blocks**: 404 Portuguese lines have `addr:plot`; 98
  Brazilian ones `addr:block` and 120 `addr:plot`.
- **Against the matched OSM feature**, where that has an
  `addr:street`: of the new Portuguese addresses, 124 of 159 have the
  same street (78%), and 59 of 71 the same number; of the Brazilian
  ones, 99 of 153 (65%) and 70 of 96. Most of the others lie on a
  corner, or their OSM feature has the address of the mall or of the
  next building (`AV WASHINGTON LUIS, 870` matched to a shop on
  `Avenida Adolfo Pinheiro`). With another type, 7 of 11 Portuguese and
  52 of 73 Brazilian ones agree; OSM's own address there sometimes has
  the type of the line, for a road that OSM names otherwise (`Rua dos
  Combatentes da Grande Guerra` on `Avenida Combatentes da Grande
  Guerra`). With initials, 35 of 41 and 14 of 16 agree.
- **The lines that look regular but aren't found**, measured as above,
  went from 4,099 to 3,553 in Portugal and from 3,303 to 2,532 in
  Brazil. Those with the street within 1 km only as the `addr:street`
  of one OSM address went from 244 to 29 and from 105 to 7, another
  type within 1 km from 228 to 132 and from 409 to 93, and initials or
  a shorter name within 1 km from 134 to 56 and from 345 to 162. The
  rest are mostly streets that another street nearby also fits.

#### Compared with libpostal

libpostal, the same build as for Turkey (commit `25099c5` with its
v1.0.0 model), with the country set to `pt` or `br`, on the same lines.
We took its first `road` and `house_number` and compared them, and
ours, with the matched OSM feature where that has both
`addr:street` and `addr:housenumber`: 2,000 lines in Portugal and
2,853 in Brazil. Streets count as the same after folding case and
accents, spelling out the type (`R` → `rua`) and leaving out
prepositions, and house numbers after folding case and spaces.

| | PT street | PT street and number | BR street | BR street and number |
|---|---:|---:|---:|---:|
| `main` | 81.4% | 61.8% | 78.0% | 65.1% |
| change | 85.5% | 64.3% | 80.4% | 67.0% |
| libpostal | 69.2% | 40.5% | 64.7% | 47.5% |

libpostal gives a `road` for more lines (21,911 of 22,981 in Portugal
and 19,432 of 19,799 in Brazil, against our 16,297 and 16,803), but
keeps them as written (`r. dr. frança jardim`), so its road names an
OSM street less often, and it keeps the number's sign in the house
number (`nº 161`, `n.º 10`, `nr 66 loja c`). Where libpostal is right
and we are not, 32 lines in Portugal and 15 in Brazil, it is mostly a
street that we don't find nearby (`AVENIDA JK, 510`, `AV. 28 DE ABRIL
176`), a comma inside the name (`Avenida Guilherme, Campos 500`), or a
number written in words (`RUA QUINZE DE NOVEMBRO` for OSM's `Rua Quinze
de Novembro`, which we find as `Rua 15 de Novembro`). Scripts:
`address-br-pt-1400/` in the project files.

### Not yet handled

- **Shops, parish councils and landmarks** after the address: `JUNTA
  FREGUESIA`, `POSTO CORREIOS`, `oposto ao número 84`.
- **Another type and initials where other streets nearby fit too**,
  and a single number after a comma that is smaller (`Nº 800, 158`).
- **Units after a comma** (`AV.DOS OPERARIOS, 171, LOJAS 165, 101, 103
  E 105/109`) and ranges of shops (`LOJAS 259 A 262`), as well as a
  range of plots (`LT 01 A 07`).
- **The rest of Brazil**, which wasn't measured. Brasília (`SGAN 610`,
  `QNO 05`) and Goiânia (`Rua C-149`) name streets in their own ways.
- **Villages without streets** in Portugal, and addresses further than
  about 1 km from their street.

## The Netherlands, Belgium and Luxembourg

### The format

Dutch and Flemish addresses put the house number after the street
(`Kalverstraat 92`), and so do most French ones in Belgium and
Luxembourg (`Rue Neuve 123`), though Luxembourg also writes it first
(`12, rue de la Gare`). The general rules split most of these lines:
on `main`, 89% of the one-line addresses in the Netherlands got a
street and house number with nothing left over, 80% in Belgium and
44% in Luxembourg. What they missed falls into a few kinds.

How OSM writes the house number: in the Netherlands, from the BAG
import, a letter joins the number (`69A`, 810,000 addresses) and an
addition follows a dash (`41C-1`, `116-H`, `75-HS`); in Belgium the
letter joins too (`14B`), and a box number (*bus*, *boîte*) is rarely
mapped. In the openstreetmap.fr extracts of 7 to 31 December 2026,
only 895 Dutch and 6,186 Belgian addresses have `addr:unit`. Brussels
names its streets in both languages, in one `name`: `Rue Neuve -
Nieuwstraat`, `Wezembeeklaan - Avenue de Wezembeek`.

What AllThePlaces writes otherwise:

- A Belgian box after the number: `Luikersteenweg 151 bus 25`,
  `Luikersteenweg 151/bus 27`, `Route de Florenville 1 Bte 1`. The
  general rules read `Luikersteenweg 151 bus` as the street.
- The number twice, the second time in full, as Zeeman writes its
  shops: `Dorpsstraat 37 37`, `Walstraat 3 3-7`, `Hoofdstraat 230
  230 A`.
- A street with a number in its name, before the house number, as
  for the service areas on motorways: `Rijksweg A2 75`, `RIJKSWEG A59
  NR. 5`, `Plein 1969 1`, `1e Middellandstraat 115` (which the
  general rules read as number `1e` on `Middellandstraat 115`).
- The number joined to the street: `Stationsplein-138`,
  `Henegouwenlaan-2-A` (Statiegeld), `Zandberg14`.
- Text after the number: `Acaciastraat 44 Zwart`, `Zijlstraat 68 ZW`.
  Geldmaat and ABN AMRO write `NABIJ`, `BIJ` or `T.O.` (*near*, *at*,
  *opposite*) after the number of a cash machine that stands near it.
- The street spelled otherwise than OSM spells it:
  - titles cut short or left out: `Burg. Keyzerweg` for `Burgemeester
    Keijzerweg`, `Kapt. Nemostraat` for `Kapitein Nemostraat`,
    `Colijnstraat` for `Burgemeester Colijnstraat`, `Troelstralaan` for
    `Mr. P.J. Troelstralaan`, `Place Albert` for `Place Roi Albert`;
  - ordinals in figures: `2e Nassaustraat` for `Tweede Nassaustraat`;
  - `ij` as `y`: `Quinten Matsijslaan` for `Quinten Matsyslaan`,
    `EIJKEREIND` for `Eykereind`, and Frisian `Bitgumerdijk` for
    `Bitgumerdyk`;
  - articles and prepositions added or left out: `De Markt` for
    `Markt`, `Het Loo` for `'t Loo`, `Beethovenlaan` for `Van
    Beethovenlaan`, `Rue De Bailli` for `Rue du Bailli`;
  - compounds written apart or together: `Zevenkampsering` for
    `Zevenkampse Ring`, `24 Oktober Plein` for `24 Oktoberplein`;
  - a joining `s` or `e` before the street type, mostly in Flanders:
    `Stationstraat` for `Stationsstraat`, `Olsenesteenweg` for
    `Olsensesteenweg`;
  - a first name left out on either side: `Dansaertlaan` for `Robert
    Dansaertlaan`, `Chaussée Winston Churchill` for `Chaussée
    Churchill`;
  - one half of a Brussels name: `Avenue de Wezembeek` for
    `Wezembeeklaan - Avenue de Wezembeek`.

### The rule

In `benelux.rs` and `conflate`, only where the feature is in the
Netherlands, Belgium or Luxembourg (by `addr:country`, or else by its
location), and only once the general rules have found no address:

- The first comma-separated part of the line is split in these ways,
  in this order, and the first whose street is found wins: before a
  box word (`bus`, `bte`, `boîte`, `bt`); at the number given twice,
  where the second starts with the first and is the house number; at
  the last word, a house number, after a street with a digit in its
  name (with `nr`, `no` or `nummer` between them understood); at the
  number joined to a street of three letters or more (so that
  `Rijksweg A2` stays whole); and at the first number after a street
  without digits, with the text after it left unparsed. Not after a
  single letter (`RIJKSWEG A 58 NZ`), and not before a road number
  (`RIJKSWEG 7 E10`).
- A line with `nabij`, `bij`, `naast`, `tegenover`, `t.o.`, `thv`,
  `achter`, `face` or `devant` after its first word gives no address
  here: the place is near that number, not at it.
- In Belgium and Luxembourg, `bus 25`, `Bte 1` and `boîte 2` are
  units, and give `addr:unit` with the box alone (`25`), as other
  units do.
- A house number with a space before its letter gets none:
  `Hoofdweg 164 A` gives `164A`, `13 - 15` gives `13-15`. A suffix
  after a dash stays (`116-H`).
- If no street of the line's name is found, the streets nearby are
  compared by a key that folds case and accents, writes `ij` as `y`,
  turns ordinals into numbers (`2e`, `2de`, `Tweede`), writes out
  abbreviations (`Burg.`, `Bgm.`, `Weth.`, `Kapt.`, `Nw.`, `St.`, ...)
  and leaves out articles and prepositions (`de`, `het`, `'t`, `van`,
  `der`, `du`, `la`, ...), titles (`Burgemeester`, `Prins`, `Mr.`,
  `Roi`, ...) and initials (`P.J.`, `Th.`), and joins the words, so
  that compounds written apart match. In three steps, each only if
  just one street nearby fits, first among the roads and then among
  OSM's addresses: the same key; the same key but for `s`, `e`, `n`,
  `c` and `h` before a final Dutch street type (`straat`, `steenweg`,
  `laan`, `weg`, ...); and that, with one word more on either side,
  which may not be the last word, a street type, a letter, a number, a
  street of its own (`Kontichstraat` in `Kontichstraat-Boniverlei`) or
  a word such as `Nieuwe`, `Oude`, `Korte` or `Grote` that makes
  another street of the name (`Kerkstraat` is not `Nieuwe
  Kerkstraat`). A single word must end in a Dutch street type there,
  so that `Gasperich` isn't `Rue de Gasperich`. An OSM name with ` - `
  fits if either half does. A name with `/` names two streets and
  gets no key, and a letter without a dot at the start of the street
  (`97 a Route d'Esch`) or `I`, `V` and `X` (`Rue Philippe II`) count
  as words.
- In Belgium, a line that joins two names of one street with ` / ` or
  ` - ` is read as in Finland (`Chau. de la Hulpe 191 /
  Terhulpsesteenweg 191`).

The Dutch abbreviations stay out of the street-abbreviation table
that every lookup uses. With them there, `Burg. de Kockstraat` found
the road `Burgemeester de Kockstraat` instead of OSM's addresses there,
which say `Burg de Kockstraat`, and 10 lines in the Netherlands that
were right on `main` weren't any more. libpostal's dictionary spells
`burg` as `burgermeester`, so the general lookup never found
`Burgemeester` from it anyway.

### How we measured

Pipeline runs of `main` (d0d994e) and of the change, stopped after
`conflate`, on the openstreetmap.fr extracts of the Netherlands (29
December 2026), Belgium (7 December) and Luxembourg (31 December), and
the AllThePlaces features of run 2026-12-26-13-32-33 in a box around
each country. All one-line addresses of features in the country, by
the address context: 47,026 in the Netherlands, 30,079 in Belgium and
2,665 in Luxembourg. A line is *fully parsed* if it got an address and
nothing of it was left unparsed. Against the matched OSM feature, for
the lines whose feature has `addr:street` and `addr:housenumber`
(23,481, 9,106 and 518): *street* and *number* are the same after
folding case, accents and punctuation. Scripts: `address-benelux/` in
the project files.

### Results

| | NL main | NL change | BE main | BE change | LU main | LU change |
|---|---:|---:|---:|---:|---:|---:|
| fully parsed | 89.0% | 91.9% | 80.0% | 83.2% | 44.1% | 45.0% |
| no address | 10.3% | 7.0% | 18.7% | 14.6% | 53.8% | 52.8% |
| with street and number | 42,168 | 43,733 | 24,421 | 25,638 | 1,212 | 1,240 |
| with `addr:unit` | 33 | 39 | 55 | 200 | 3 | 4 |
| street as OSM | 88.8% | 91.7% | 85.2% | 88.6% | 64.5% | 65.3% |
| number as OSM | 82.0% | 84.3% | 76.5% | 79.5% | 60.6% | 62.2% |
| street and number as OSM | 80.9% | 83.2% | 75.2% | 78.1% | 58.5% | 59.3% |
| another street than OSM | 1.9% | 2.0% | 2.5% | 2.7% | 2.9% | 3.7% |

- **Nothing that was right got worse.** Of the lines whose street and
  number were OSM's on `main`, all still are, in all three countries;
  537 lines in the Netherlands, 261 in Belgium and 4 in Luxembourg
  became right.
- **The new addresses mostly agree.** Of the new addresses whose OSM
  feature has a street, 677 of 701 have that street in the
  Netherlands (97%) and 318 of 335 in Belgium (95%). Most of the
  others are features matched to a neighbour, or ATP lines with
  another street than OSM's (`Poolsterplein 161 161` on
  `Poolsterstraat`).
- **The house numbers with a space** make most of the changed
  addresses: 1,359 in the Netherlands, nearly all `164 A` becoming
  `164A`.
- **Luxembourg gains little.** Its lines are mostly without a number
  (Chargy's `Waistrooss, L-5440 Schengen`, POST's `ROUTE DU VIN`), or
  name a street in French where OSM has Luxembourgish (`Route du Vin`
  for `Wäistrooss`, which has `name:fr` on some of its ways only) or
  another type (`Rue de Bastogne` for `Bastnicherstrooss`).

A letter before the street in Belgium and Luxembourg belongs to the
house number, as in France, but joined to it as OSM writes it there:
`24 A avenue de la Porte Neuve` gives `24A` ([#1427](https://github.com/brawer/osmdiffs/issues/1427)).

### Not yet handled

- **Two numbers that differ**: `Kapelstraat 100 127`, `Bergstraat 57
  59`, `Bosstraat 51 53`, which may be a range or a list
  (`addr:housenumber=51-53` or `51;53` in OSM).
- **Another French type**: `Route de Mons` for `Rue de Mons`, `Route de
  Neufchâteau` for `Rue de Neufchâteau`, frequent in maes_dkv's and
  TotalEnergies' lines.
- **Motorway service areas without a number** (`Rijksweg A7 OZ`,
  `A 28 / E 232 NZ`, Fastned's `Jutphaas A2`), and sides (`OZ`, `WZ`,
  `Noordzijde`) that OSM puts in the house number (`1-NZ`).
- **Luxembourgish names** for French ones, and German ones in
  East Belgium (`Route de Herbesthal` for `Herbesthaler Straße`).
- **Additions after the number** (`Zijlstraat 68 ZW`, `Tongerseweg 57
  A02`) stay unparsed, since OSM writes them as `68-ZW` or `57A-02`
  and ATP's spelling doesn't say which.

## Romania

### The format

OSM Romania spells out the street's type: of the 969,831 addresses
with `addr:street` in the geo2day extract of 30 December 2026, 581,522
start with `Strada`, 24,835 with `Bulevardul`, 14,885 with `Calea`,
11,174 with `Șoseaua` and 11,155 with `Aleea`. 105,443 more give
`addr:place`, a village without streets. House numbers have their
letter right after them (`35A`, 105,036, against 589 with a space),
as they have `bis` (`9bis`, `9BIS`, 1,906, against 220) and ranges
(`39-41`, 8,589, against 88 with spaces).

AllThePlaces gives 20,183 one-line addresses in Romania (by
`address.context`), half of them from easybox and Poșta Română.
They write them in many ways:

- The type abbreviated, in many spellings: `Str.`, `Bd.`, `Bdul.`,
  `B-dul`, `Bd-ul`, `Bld.`, `Bv.`, `Sos.`, `Cal.`, `Al.`, `Int.`,
  `P-ta`, `Spl.`.
- The number after a sign, mostly after a comma: `Str. Henri Ford, Nr.
  29`, `Str.Ghermanesti nr.56`, `n.r 46`, `numarul 1a`, `no. 116-118`.
  The general rules took `Nr.` for the street in `Str. 9 Mai, Nr. 25`.
- Streets named after a date: `Bd. 1 Decembrie 1918, Nr. 56`, which
  the general rules split as `Bd. 1 Decembrie` and `1918`, and `Str. 9
  Mai`, `Calea 13 Septembrie 90`.
- `FN`, `F.N.`, `f/n`, *fără număr* (without a number): `Str. Scolii
  FN`, `STR. BARAJULUI, NR. F.N.`.
- A block of flats, its staircase, floor and flat after the street,
  often instead of a number: `Str. Gradinarilor, Bl. R1, Sc. A, Ap.2`,
  `Str. Libertatii Bl. L7, Parter`.
- Another type than OSM's (`Str. Tudor Vladimirescu` for `Bulevardul
  Tudor Vladimirescu`), two types (`Str. Calea lui Traian`, `Str. Aleea
  Sporturilor`), or none (`Aurel Vlaicu nr 218`).
- Poșta Română names the county, the village and the commune around
  the street: `Teleorman, Sat Beiu, Str. Vasile Racotta, nr. 2, Comuna
  Ştorobăneasa`, and in villages without streets `Covasna, Sat
  Sânzieni, nr.637, Comuna Sânzieni`.
- Ship & Go starts with the town and ends with an empty number and
  the postcode: `Moisei, Principala 397, Nr., Cod postal. 437195`,
  `Gheja, PACII NR 62, Nr. 0, Cod postal. 545205`.
- The number first: `121a, Strada Mihai Viteazu`, `nr. 140/B, Calea
  Șagului`.

### The rule

In `romanian.rs` and `conflate`, only where the feature is in Romania
(by `addr:country`, or else by its location), before the general
rules, which still get the lines that these don't find:

- The line is split at commas. The street is the first part that
  starts with a street type. Its number comes after a sign anywhere in
  it (`Str. 9 Mai nr. 25`) or ends it (`Victoriei 353`), but a year
  after a month (`1 Decembrie 1918`), a day before a month (`9 Mai`) and
  a number after `Km` or `DN` don't count. A block, staircase, floor,
  flat, shop or plot (`Bl.`, `Sc.`, `Et.`, `Parter`, `Ap.`, `Spatiu`,
  `Lot`, `Tarla`, ...) ends the street.
- Without a number in the street's part, the next part gives it (`Nr.
  29`, `213`, `FN`); after a block or shop only with a sign, as in `Str
  Unirii, Complex B1, Nr. 48`, since `Bl. 4A, 12` may number a flat.
  Or else the part before, if that is only a number (`121a, Strada
  Mihai Viteazu`). `Nr. 0` and `Nr.` alone give no number.
- If no part starts with a type, each of the first four parts with a
  name and a number after it is a street without a type (`Principala
  397`), but not the town of the feature's `addr:city` (`Joseni, 32`).
- A village after `Sat` with a number, and no street, is `addr:place`
  if OSM's addresses nearby give it so (from the neighbourhood-name
  index).
- `FN` gives `nohousenumber=yes`, as `S/N` does.
- House numbers lose their spaces: `47A` for `47 A`, `9bis` for `9
  bis`, `60-64` for `60 - 64` and `172–176`.
- Lines with a kilometre (`Km 110`, `km5+600`) are left to the rules
  for roads and kilometres, and lines in Cyrillic, as Lukoil writes
  them, to the general rules.

To find the street: first as written, as the general rules do; then
with a shortened name (`Strada A.I.Cuza`); then with another type or
none, as one street nearby whose name but for its types is the same
(`Bulevardul Tudor Vladimirescu` for `Str. Tudor Vladimirescu`).
Streets of the type as written come first, so that `Bd-ul Unirii` is
`Bulevardul Unirii` though `Strada Unirii` is nearby; with two types,
only the second counts (`Str. Drumul Fermei` is `Drumul Fermei`, not
`Strada Fermei`); and a street without a type in OSM (`I. C.
BRATIANU`) only after the shortened names. Two streets of other types
that fit are no answer. Last, Romania is now one of the countries of
the single-address-street index: of the 401 lines that named a street
within 1 km but weren't found, 131 had only one OSM address of that
name nearby and no road. There, only a street of the type as written
(or its second) counts.

### How we measured

Pipeline runs of `main` (d0d994e) and of the change, on the geo2day
extract of Romania with data up to 2026-12-30 (with the
`osmosis_replication_timestamp` header added by `osmium cat`), and the
AllThePlaces features of run 2026-12-26-13-32-33 in a box around
Romania. Of the one-line addresses with a digit, a sample of 3,000, no
spider more than 300, each paired with the nearest OSM address within
60 m whose house number's digits all appear in the line, and which has
`addr:street` (2,987) or `addr:place` (13). That OSM address is the
reference. A name is right if it equals the reference's after folding
case and accents, and a house number if it equals it after folding
case and spaces. Scripts: `address-romania/` in the project files.

### Results

| | `main` | change |
|---|---:|---:|
| sampled | 3,000 | 3,000 |
| right (name and house number as the reference) | 53.9% | 64.1% |
| name as the reference | 62.9% | 76.0% |
| house number as the reference | 60.7% | 72.3% |
| house number one of the reference's | 70.8% | 85.2% |
| another street | 9.2% | 11.9% |
| no address | 27.9% | 12.1% |

None of the 3,000 was right on `main` and isn't with the change. Over
all rows of the two runs:

| | `main` | change |
|---|---:|---:|
| one-line addresses | 20,183 | 20,183 |
| with a street | 12,141 | 15,218 |
| with a house number | 11,842 | 14,055 |
| with `nohousenumber=yes` | 0 | 275 |
| with `addr:place` | 0 | 16 |
| street and number that OSM has within about 500 m | 5,583 | 6,500 |
| with text left unparsed | 11,019 | 9,093 |
| naming a street within 1 km, but not found | 2,578 | 269 |

No line that had a street on `main` lost it. Six changed their
street, all from `Strada 1 Decembrie` with the house number `1918` to
`Strada 1 Decembrie 1918`. The run log counts 2,602 lookups that found
a street with another type or none, 447 lines without a type, and 100
streets from the single-address-street index.

- **Another street** grows by 81 lines of the sample in which `main`
  found nothing. 52 of them have the street we give within 100 m of the
  feature: the reference is the next building or the other street at
  a corner (`Str. Libertatii, Nr. 11` gives `Piața Libertății`, whose
  shop has the address `Strada Republicii 11`).
- **House numbers** grow most where the number was after a comma or
  after a date (`Str. 1 Decembrie 1918, Nr. 8`), and from the spaces
  OSM leaves out (`7A` for `7 A`, 245 lines of `main` that had the
  number with a space).

### Compared with libpostal

libpostal, the same build as for Turkey (commit `25099c5` with its
v1.0.0 model), with the country set to `ro`, on the same 3,000 lines
and references. We gave it the benefit of the doubt: its `road`
counts as right if it equals the reference after folding case and
accents and spelling out the type (`str.` → `strada`), as a lookup in
OSM would make it, and its `house_number` also without the sign that
it keeps (`nr. 13a`).

| | `main` | change | libpostal | libpostal, without the sign |
|---|---:|---:|---:|---:|
| name as the reference | 62.9% | 76.0% | 61.9% | 61.9% |
| house number as the reference | 60.7% | 72.3% | 29.0% | 69.9% |
| right | 53.9% | 64.1% | 20.0% | 46.8% |
| another street | 9.2% | 11.9% | 36.5% | 36.5% |

libpostal always gives a `road`, but a third of them aren't the
reference's: it keeps the county and village before the street
(`galaţi sat munteni str. eroilor`), keeps the type it was given where
OSM has another (`str. tudor vladimirescu`), and can't tell a postcode
from a number after the street (`67 Strada Lungă, 550114` gives the
house number `550114`).

### Not yet handled

- **Lukoil's Cyrillic**: `ул. Питешть, 221, Слатина, Олт, Румыния`,
  308 lines. A transliteration would have to guess `ă`, `â`, `î`, `ș`
  and `ț`.
- **Blocks of flats as the address**: `Str. Rahovei, bl. L8-L9` gives
  the street alone. Some OSM addresses have the block as
  `addr:housenumber` (`Bl. B16`), most have none.
- **Streets that several nearby fit**, such as `Strada Unirii` and
  `Piața Unirii` for `Str. Unirii`, when neither type is as written.
- **Villages**: Poșta Română's rural lines mostly name streets that
  OSM doesn't have, and few villages have `addr:place` addresses near
  the feature; only 16 village addresses were found.
- **Counties, communes, sectors and Ship & Go's `Cod postal.`** stay
  unparsed (`Jud. Ilfov`, `Comuna Chirnogi`, `Sectorul 3`), as do
  staircases, floors and flats (`Sc. A`, `Parter`, `Ap. 2`).
- **English and malls before the street**: `13 University Street`,
  `Iulius Mall Timisoara, Sp. T 10 Dimetriade Street`.

## Poland

### The format

Polish addresses put the house number after the street: `ul.
Floriańska 20`. OSM names streets without `ulica` (`Floriańska`), but
keeps the other types: `Aleja Wojska Polskiego`, `Plac Wolności`,
`Osiedle Jagiellońskie`, `Rondo Grunwaldzkie`. A street named after a
person has the full name in OSM, with the title: `Henryka
Sienkiewicza`, `Generała Władysława Sikorskiego`, `Kardynała Stefana
Wyszyńskiego`, `Konstytucji 3 Maja`. A village without streets numbers
its houses by the village, and OSM tags them with `addr:place`
(`addr:place=Kamionka Wielka`, `addr:housenumber=714`): 35% of the
8.7 million addresses in the openstreetmap.fr extract of Poland of
31 December 2026 have `addr:place` and no `addr:street`
([Pl:Key:addr](https://wiki.openstreetmap.org/wiki/Pl:Key:addr)).

AllThePlaces writes them in a few ways:

- The surname alone, in the genitive, as people say it: `ul.
  Sienkiewicza 14`, `Wyszyńskiego 7`, `3 Maja 9` for `Konstytucji 3
  Maja`; with a title cut short (`Gen. Sikorskiego`, `Ks. Jerzego II
  Piasta`, `ABP.BARANIAKA`), other words cut short (`al.
  Powst.Wielkopolskich`, `ul. Boh. Warszawy`), and ordinals (`1-go
  Maja`, `ul. 3Maja`).
- With or without the street type, on either side: `Wojska Polskiego
  86` for `Aleja Wojska Polskiego`, `Al. Jerozolimskie` for `Aleje
  Jerozolimskie`, `ul. Grunwaldzka` for `Aleja Grunwaldzka`.
- Villages as a street: `Kamionka Wielka 714`, InPost's `Skarszyn 14,
  Skarszyn 55-100`.
- A flat or shop after a slash: `ul. Poniatowskiego 14/1`, `9F/1`.
  A slash also joins the numbers of a house on two lots or a corner
  (`Fordońska 48/50`, `Linki 3/4`), which OSM's addresses keep.
- Odido gives the town after the number, without a comma: `Legnicka
  49 Chorzów`.
- Żabka ends many lines with ` .` and writes its shops in many ways:
  `UL. ZIEMOWITA 75 .`, `Grochowska 304 lok.65`, `Ul. Karłowicza 14
  lok. użytk. 1 .`, `Jana Kazimierza 11 lok. LU 6`, `UL. STAROWIEJSKA
  93 LOK 2 I 1 .`.
- A postcode where the house number would be: `Nakomiady b/n,
  Nakomiady 11-400`.

### The rule

In `polish.rs` and `conflate`, only where the feature is in Poland (by
`addr:country`, or else by its location, as for the villages):

- If the usual matching finds no street, a street type at the start
  (`ul.`, `al.`, `aleja`, `aleje`, `pl.`, `plac`, `os.`, `osiedle`,
  `rondo`, `skwer`) and titles (`gen.`, `ks.`, `abp`, `prof.`,
  `marsz.`, `św.`, ...) may be missing on either side, words may be cut
  short as elsewhere (`same_shortened_words`), and the shorter name
  may be the end of the longer one: `Sienkiewicza` of `Henryka
  Sienkiewicza`, `3 Maja` of `Konstytucji 3 Maja`. Both must end in the
  same word of four letters or more, not cut short; an OSM name cut so
  must have no street type, so that `Walki Młodych` isn't `Osiedle
  Młodych`; and just one street nearby may fit, so that `Mickiewicza`
  finds nothing where `Adama Mickiewicza` and `Aleja Adama
  Mickiewicza` are both nearby. Not if the name is the feature's
  `addr:city` (`Mrągowo 11-700`).
- A village is an address with `addr:place` as in Germany, Austria and
  Switzerland (see there): if no street of the name is
  nearby, but OSM's addresses nearby, a place node or an admin unit
  that contains the feature give the name.
- `20/4` is house 20 with flat 4, `addr:housenumber=20` and
  `addr:unit=4`, unless ATP or the line names a unit already: if the
  house number has a letter (`9F/1`), if the second number isn't
  larger (`20/4`, `1/1`), or if it is more than twelve larger or of the
  other parity, but not just one larger (`17/115`, `2/7`). `48/50`,
  `11/17` and `3/4` stay whole.
- Two digits, a hyphen and three, where the second number is smaller
  or more than fifty larger (`11-400`, `10-088`), is a postcode, and
  gives no address; `99-101` and `71-105` are ranges.
- `Legnicka 49 Chorzów`: the street and number at the start of the
  first comma-separated part, if one to four words without digits
  follow; these stay unparsed.

In `split.rs`, everywhere: a line may end in ` .`; `lok.65` (with the
number glued to it), `lok. użytk. 1`, `lok. uż. 1` and `lok. usł. 2`
are units; a line is cut before `lok.` (or `lok` and `lokal` before a
number) whatever follows (`lok. LU 6`, `lok. niem. 1`); and the last
number of a line is no house number if `lok.` comes before it (`93 LOK 2
I 1`). On the 15.9 million distinct one-line addresses of the
AllThePlaces run of 26 December 2026, this changes how 772 lines
split, all with `lok` or a final ` .`.

### How we measured

Pipeline runs of `main` (d0d994e) and of the change, on the
openstreetmap.fr extract of Poland of 31 December 2026 and the
AllThePlaces features of run 2026-12-26-13-32-33 in a box around
Poland. Of the 102,325 features in Poland with a one-line address,
82,238 have an OSM address within 60 m whose house number's digits
appear in the line and which has `addr:street` or `addr:place`; the
nearest such address is the reference. It is sometimes another
building with the same number, so even a right address can count as
wrong. Scripts: `address-pl/` in the project files.

- *name right*: `addr:street` is the reference's, or, for a reference
  without a street, `addr:place` is.
- *number as OSM*: `addr:housenumber` is the reference's, after
  folding case and spaces.
- *right*: both.
- *other name*: a street or place that isn't the reference's.

### Results

| | `main` | change |
|---|---:|---:|
| references with a street | 72,955 | |
| references with only a place | 9,283 | |
| name right | 63.2% | 90.5% |
| number as OSM | 62.8% | 91.0% |
| right | 60.5% | 87.9% |
| right, street references | 68.1% | 90.4% |
| right, place references | 0% | 68.2% |
| other name | 2.6% | 3.5% |
| no address | 34.3% | 6.1% |

Over all 102,325 features, 92,815 get a street or place and a house
number, against 64,708 on `main`, and 10,984 lines keep unparsed text,
against 38,438. Of the features that are right on `main`, 109 aren't
with the change, all of them a flat after a slash that OSM's address
there keeps (`Żabia 9/1`); without the flat rule, about 1,000 fewer
numbers would be as OSM's. Of the 16,588 streets that the change
finds where `main` found none or another, 16,037 are the reference's;
of the other 455, most are a neighbour with the same house number on
another street, as far as we looked. Of 8,718 `addr:place` addresses,
6,451 have the reference's place, 179 another place or a reference on
a street, and 2,088 no reference.

### Not yet handled

- **Moje Sklepy without a street** (`- 38D`, 1,081 lines with a
  reference): the line gives no name at all.
- **Surnames that several streets nearby share** (`Dąbrowskiego` for
  `Jana Henryka Dąbrowskiego` or `Generała Jarosława Dąbrowskiego`):
  the house numbers of OSM's addresses would tell them apart.
- **`os.` for an `addr:place`** (`os. Willowe 28` for `addr:place=
  Osiedle Willowe`), and villages written with `ul.` (`ul.
  Targowisko 474`).
- **Names that differ more** (`NMP` for `Najświętszej Maryi Panny`,
  `Grzymały-Sokołowskiego`, `28 Czerwca 1956r.` for `28 Czerwca 1956
  roku`) and typos (`Odalonowska`).
- **Two numbers or a range and a unit** (`Kaliska 93 lok.1 i 93B
  lok.2`, `5A-H`), and units with Roman numerals (`LOK. II`).

## Malaysia, Singapore and Indonesia

### The format

Malaysian and Singaporean addresses put the house number before the
street, and AllThePlaces often gives it a comma-separated part of its
own, with the unit, the floor, the building and the neighbourhood
(*taman*) before or after: `No. 5, Jalan Sejambak 14, Taman Bukit
Dahlia, 81700, Johor`, `Lot G-01, Ground Floor, Wisma Lim Foo Yong, 86,
Jalan Raja Chulan, 50200 Kuala Lumpur`. Many Malaysian streets end in a
number of their own (`Jalan Sejambak 14`, `Jalan SS 2/24`, `Jalan PU
7/2`), which the general rules take for the house number. Singapore's
public housing writes the block, which OSM Singapore tags as
`addr:housenumber`, with `Blk` and the unit after a `#`: `Blk 26 Teck
Whye Lane, #01-180`, `BLK 871 WOODLANDS STREET 81 #01-292`.

Indonesian addresses put the number after the street, after `No.`
(*nomor*), and go on with the neighbourhood (`RT.5/RW.1`), the village
(`Kel.`, `Desa`), the district (`Kec.`), the regency (`Kab.`) and the
town (`Kota`): `Jl. Wijaya II No. 3, RT.5/RW.1, Pulo, Kby. Baru, Kota
Jakarta Selatan`. The general rules read most of these when the street
comes first and the line has few parts, but not `JL. VETERAN RT. 21
NO.393` or `Jl. Sunset Road, No. 99X Kuta`. Many lines in all three
countries name a street and no number at all (`Jalan Sambu, Pandau
Hilir, Medan Timur, Kota Medan`, OYO's hotels; `JALAN KOTA TINGGI`,
Shell's stations), or a land lot instead (`LOT 5211 JALAN TUN FATIMAH`,
`PT 313 Jalan Pantai Kok`).

Indonesian streets are named after people, with titles that addresses
and OSM give or leave out, and spell in full or not: `JL. A. YANI` for
`Jalan Jenderal Ahmad Yani`, `Jl. K.H. Wahid Hasyim` for `Jalan Kyai Haji
Wahid Hasyim`, `Jl. Ir H. Juanda` for `Jalan Insinyur Haji Juanda`; and
in the spelling before 1972, `Soekarno` for `Sukarno`, `Tjokroaminoto`
for `Cokroaminoto`.

### The rule

In `malay.rs` and `conflate`, only where the feature is in Malaysia,
Singapore, Brunei or Indonesia (by `addr:country`, or else by its
location), and only once the general rules have found no address:

- The line is read in these ways, in this order, and the first whose
  street OSM has nearby wins. First those with a house number, part by
  part from the left: a number and the street in one part (`No. 128
  Jalan Suria 2`, `Blk 26 Teck Whye Lane`); a number as a part of its
  own and the street in the next part, or the one after a floor such
  as `Ground Floor` (`No 45, Ground Floor, Jalan Molek 3/10`); the
  street, `No.` and the number in one part (`JL. VETERAN RT. 21
  NO.393`); and a street with `No.` and the number in the next part
  (`Jl. Sunset Road, No. 99X Kuta`). Then a part that is a street
  alone, which starts with a Malay street word (`Jalan`, `Jln`, `Jl.`,
  `Lorong`, `Gang`, `Persiaran`, `Lebuh`, ...) or ends in an English
  street type (`Bishan St 13`, `Toh Yi Dr`), also after a land lot
  (`Lot`, `PT`, `PTD`), which counts as understood but isn't taken for
  the house number. A street alone gives `addr:street` only.
- The street ends before a unit (`#01-180`), a postcode, the country,
  `off` (`2 JALAN TARA OFF JALAN TAMPOI`), a car park's `DECK` (`187
  MARSILING ROAD DECK 3B`, as Shell writes it in Singapore), and
  Indonesia's `RT`, `RW`, `KM`, `Kav.`, `Blok`, `Kel.`, `Desa`, `Kec.`,
  `Kab.` and `Kota`. A number at the end of the street stays.
- A house number is a number with a letter or more parts after a dash
  or slash (`3A`, `95-G`, `49-B-G`, `612/620`), but not an ordinal
  (`1st Floor`) and not a postcode.
- If no street of the line's name is found, nor one with initials or
  words cut short, the streets nearby are compared by a key that
  writes the street word in full (`Jl.` as `Jalan`), runs single
  letters together (`M.H.` as `MH`), leaves out titles (`Jenderal`,
  `Jend.`, `Letjen`, `KH`, `H.`, `Ir.`, `Dr.`, `Prof.`, `Raden`, `Tun`,
  `Datuk`, ...) and `Raya` (*main*), and writes `oe`, `dj` and `tj` as
  `u`, `j` and `c`. A word of initials may then stand for words that
  start with them (`A. Yani` for `Ahmad Yani`), but the last word must
  be the same and have three letters or more. Only if one street
  nearby fits, or several names of one street (`Jalan KH Wahid Hasyim`
  and `Jalan Kyai Haji Wahid Hasyim`).

### How we measured

Pipeline runs of `main` (e6793c0) and of the change, stopped after
`conflate`, on the openstreetmap.fr extracts of Indonesia (31 December
2026) and of Malaysia (31 December) merged with Singapore's (23
December), whose own extract lacks many of the newer addresses in
Woodlands, and the AllThePlaces features of run 2026-12-26-13-32-33 in
a box around each. All one-line addresses of features in the country,
by the address context: 8,897 in Malaysia, 2,690 in Singapore and 6,766
in Indonesia. Brunei has 68, but no OSM data in these extracts. A line
is *fully parsed* if it got an address and nothing of it was left
unparsed. Against the matched OSM feature, for the lines whose feature
has `addr:street` and `addr:housenumber` (688, 715 and 362): *street*
and *number* are the same after folding case, accents and punctuation.
Scripts: `address-my-sg-id/` in the project files.

### Results

| | MY main | MY change | SG main | SG change | ID main | ID change |
|---|---:|---:|---:|---:|---:|---:|
| fully parsed | 8.3% | 13.8% | 37.7% | 40.4% | 10.9% | 20.1% |
| no address | 85.5% | 58.9% | 24.1% | 12.1% | 77.8% | 47.5% |
| with street and number | 1,246 | 1,908 | 2,041 | 2,232 | 1,378 | 2,209 |
| with a street only | 44 | 1,749 | 1 | 132 | 122 | 1,340 |
| street as OSM | 18.5% | 48.4% | 61.0% | 68.4% | 24.0% | 37.8% |
| number as OSM | 17.6% | 33.3% | 64.9% | 72.4% | 28.7% | 42.0% |
| street and number as OSM | 15.8% | 29.7% | 55.8% | 62.7% | 19.6% | 27.6% |
| another street than OSM | 3.2% | 9.9% | 19.3% | 20.1% | 15.7% | 33.4% |

- **Nothing that had an address changed.** In all three countries, the
  lines that got an address on `main` get the same one; 2,367 lines
  in Malaysia, 322 in Singapore and 2,049 in Indonesia got one.
- **Most of the new addresses are a street alone**, as the lines
  give no number: Shell's and Caltex's stations in Malaysia, OYO's
  hotels in Indonesia. Few lines are *fully parsed* even so, since the
  neighbourhood, town and state after the street stay unparsed.
- **The new streets mostly agree in Malaysia and Singapore.** Of the
  new addresses whose OSM feature has a street, 335 of 448 have that
  street in Malaysia (75%) and 56 of 65 in Singapore (86%). Most of
  the others are shops in malls, whose OSM feature is the mall, with
  the mall's street (`Lebuh Bandar Utama` for 1 Utama's `Dataran Bandar
  Utama`).
- **In Indonesia, OSM's own addresses differ.** Only 120 of 257 have
  the street of the matched OSM feature, but in a review of the 63
  lines among them whose feature also has a house number, about 50
  have the same street in another spelling: OSM's `addr:street` often
  isn't the name of the road (`Jl. MH. Thamrin` for `Jalan M.H.
  Thamrin`, `Jalan Casablanca Raya Kavling 88`, `Sudirman Central
  Business District (SCBD), Jl. Jendral Sudirman Kav. 52-53`). The rest
  mostly follow the street that the line names (`10 RAYA PASAR MINGGU`
  where OSM says `Jalan Kyai Haji Guru Amin`).

### Not yet handled

- **Plot numbers in Indonesia** (`Kav. 52-53`, *kavling*): OSM writes
  them as `addr:housenumber=52-53`, as `Kav. 52-53`, or in the street,
  so the street is taken and the plot left unparsed.
- **Land lots in Malaysia** (`Lot 1401`, `PT 2308`, `PTD 66311`), which
  OSM Malaysia sometimes tags as `addr:housenumber=Lot 1401` (2,204 of
  215,094 addresses): the street is taken, the lot isn't.
- **Lines without a street word** that name a building, a mall or a
  village (`Kompleks Karamunsing`, `Kg. Beluru, Nenasi Pekan`,
  `DESA TERAS KAROMBASAN`), and roads with a kilometre and a number
  (`JL. MEDAN SIANTAR KM.6 NO.53`).
- **Two numbers and ranges** (`33 35 Sembawang Cres`, `No 11 and 13,
  Jalan Intan 1`, `Jl. R.Suprapto No.141- 143`), glued types (`CHOA CHU
  KANG AVE1`), typos (`Anchorvale Cresent`, `Woodland Ave 6`,
  `Harbour Front Walk`), and Singapore's units (`#01-180`), which stay
  unparsed.
- **Brunei**, which we couldn't measure without its OSM data.

## India

### The format

Indian one-line addresses seldom give a house number on a street.
They list a shop or floor, a building, a landmark, the street, the
locality and the town, in any order and mostly between commas:

```
Ground Floor, Navalgund Ron Road
Shop No. 1, Espee Tower, Dattapada Road, Borivali East
485, Sri Krishna Complex, Amruthahalli Main Road, Betrayanapura
Door No 4/48, Kumarapuram, Annur Road, Mettupalayam
Gupkar Road, Next to United Nation Head Office, Sonwar
953, 16th Main, BTM, 2nd Stage
```

The general rules want a number next to the street, so they found
an address for only 1,120 of the 84,671 Indian lines (1.3%), mostly
`No 28, Bukkathurai Uthiramerur Road` and `55/2 Lavelle Road`. A
number before the street often belongs to a shop, plot or survey
(`Shop No. 5`, `Plot No 44`, `Survey No 28/A`, `Khasra No 707`) or to
a door in a locality (`10-50-83`, as Andhra Pradesh numbers them),
not to the street. And 50 of the 1,120 took the postcode for the
house number and the town for the street: `M.G.Road, Ernakulam -
682011` gave `addr:street=Ernakulam` and `addr:housenumber=682011`.

OSM India has many localities in `addr:street` (`Lohia Nagar`,
`Civil Lines`, `Sector 43`, `Safdarjung Enclave`), which the
address-street index takes for streets. So a part of the line needs
a street word to be taken for one.

### The rules

`src/matchers/address/indian.rs`, for lines in India only:

- **A street is a comma part that ends in a street word**: `Road`,
  `Rd`, `Marg`, `Street`, `St`, `Salai`, `Lane`, `Gali`, `Path`,
  `Highway`, `Expressway`, `Avenue`, `Bypass`, `Sarak`, `Sarani`, and
  `Main` and `Cross` as Bengaluru writes `16th Main` and `2nd Cross`,
  which OSM names `16th Main Road` and `2nd Cross Road`. It needs a
  word besides these, so `Main Road` alone isn't one. `Chowk`,
  `Circle` and `Bazar` name squares, junctions and markets, and
  `Nagar` and `Colony` localities, so none of them is a street word.
- **Landmarks are skipped**: a part that starts with `Near`, `Nr`,
  `Opp`, `Opposite`, `Off`, `Behind`, `B/H`, `Beside`, `Next to`,
  `Adj`, `Facing` or `Above` names a street the place isn't on.
- **The first street that OSM has nearby wins**, as the other rules
  look for streets. Corners and two roads are rare, and the first
  part is mostly the more specific road.
- **A house number** comes with the street when it is written in
  front of it (`126 Senapati Bapat Marg`), or alone in the part
  before (`No 96/3, Bangalore Mysore Road`, `#577, Link Road`), with
  or without `No.`, `Door No.` or `H.No.`. Not after `Shop No`, `Plot
  No`, `Survey No`, `Khasra No`, `Ward No` and the like, nor when the
  line gives several numbers (`112, 113, Commercial Street`). An
  ordinal (`16th Main`) or a width (`80 Feet Road`) is part of the
  name.
- **A postcode is no house number**: six digits, or digits after a
  dash at the end of the line (`Palakkad - 67`, cut short by the
  spider). Such a split is dropped, and the line goes to the rule
  above. A postcode after the street (`Kamarajar Salai -625009`) is
  left out of it.

The rest of the line stays unparsed, as elsewhere, apart from what
the general rules already take: floors, units, town, state and
postcode.

### How we measured

Pipeline runs of `main` (d0d994e) and of the change, on the
openstreetmap.fr extract of India of 31 December 2026 and the
AllThePlaces features of run 2026-12-26-13-32-33 in the box 68–98°
E, 6–37.5° N. Rows count for India by their `addr:country`, or else
by `address.context`. Each new address whose matched OSM feature has
`addr:street` was compared with it, and 100 new addresses drawn at
random were checked by hand. Scripts: `address-india/` in the
project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 84,671 | 84,671 |
| with an address found | 1,120 (1.3%) | 8,386 (9.9%) |
| parsed fully | 0.5% | 1.2% |
| parsed partly | 0.8% | 8.7% |
| not parsed | 98.7% | 90.1% |
| with a house number | 1,117 | 2,043 |

- **7,299 addresses are new**, 976 of them with a house number.
- **33 are lost, all rightly**: each had the postcode as its house
  number and the town as its street.
- **17 changed for the better**: `College Road` for `Pathanamthitta`
  and `682011`, and the like.
- **Of 100 new addresses drawn at random**, 99 have the street the
  line names. One house number is doubtful: `516` in `Khasara No. 454
  & 454, 516, Tonk Rd`.
- **Where the matched OSM feature has an `addr:street`**, ours agrees
  369 times of 544 (68%), as often as on `main` (66 of 96). Most
  disagreements are OSM's: a whole address in `addr:street` (`Door
  No.40-1-151, M.G.Road (Bandar Road, …`), a locality (`Piplod`,
  `Gouthami Enclave`), another name of the road (`Lal Bahadur Shastri
  Marg` for `LBS Marg`, `NH275` for `Bangalore Mysore Road`) or the
  next road of a mall.

Most of the new addresses come from banks (`icici_bank_in`,
`hdfc_bank_in`, `bank_of_baroda_in`, `kotak_mahindra_bank_in`), from
`hindustan_petroleum_in`, whose lines are mostly `Ground Floor,
<road>`, and from shops in malls.

### Not yet handled

Of the 76,285 lines still without an address:

- **41,538 name no street word at all**: a village, locality or
  landmark (`Sagardighi`, `Village Kuthipara, Post Office Bagula,
  Police Station Hanskhali`, `C-6, Lohia Nagar`). OSM India would put
  these in `addr:place`, `addr:suburb` or `addr:city`, which needs a
  rule of its own and checks against OSM's places.
- **29,655 have a street that OSM doesn't have nearby** by that name:
  `Gudhan Road`, `Shevgoan Road`, or a name that differs, such as
  `Hisar Tosham Road` for OSM's `Tosham Road` or `Main Batala Road`
  for `Batala Road`.
- **4,779 have the street inside a part without commas**: `Opp. J.K.
  Palace Hoshiarpur Road Kaki Pind Rama Mandi`, `GARHWA Ranka Road
  Near Tiwary Guest House Garhwa Jharkhand Pin- 822114`.
- **313 name streets only after a landmark word**.
- National and state highways by number (`NH 53`, `SH 17`) are left
  to the milestone and highway rules.

### Localities and villages

Most Indian lines that name no street name a locality or a village:
`C-6, Lohia Nagar`, `Q-27, RAJOURI GARDEN, WEST DELHI`, `VILL. ROPAN,
TEH. JAHAJPUR`. OSM India tags these addresses in several ways. Of
the 479,393 features of the extract with an address key, 11,428 have
`addr:suburb` (7,809 of them without `addr:street`) and 24,395
`addr:place` (16,607 without a street, 11,382 without a house
number), and many put the locality into `addr:street` itself.
`addr:district` (193,282) and `addr:subdistrict` (37,691) are the
revenue district and the taluk, larger units.

So `indian_localities` takes the comma parts that aren't a street, a
landmark, a number, a shop, plot or floor, or a block (`C Block`),
without a postcode at the end and without `Village`, `Vill.` or `VPO`
in front, and the lookup takes the first that OSM has nearby:

- **A suburb, quarter or neighbourhood**, as the one name that fits
  in the neighbourhood-name index, goes into `addr:suburb`. That
  index has OSM's `place=suburb`, `quarter` and `neighbourhood`
  nodes and areas, and the `addr:neighbourhood` and `addr:place` of
  buildings.
- **Otherwise a village or hamlet**, as the one name that fits among
  the place nodes within about 2 km, goes into `addr:place`, but only
  if the line has no street, since `addr:place` stands for one.
- A name that a town or city within about 18 km also has, or that ATP
  gives as `addr:city`, is the city, and is skipped. `place=locality`
  is not in the place-name index, so landmarks mapped as localities
  (`BOC Gate`) don't pass.

Neither comes with a house number: a number before a locality
(`C-6`, `D NO 9-2-42`) is mostly a door or plot in a colony, not a
house on a street.

Same runs as above, with the change on top:

| | streets only | with localities |
|---|---:|---:|
| with an address found | 8,386 (9.9%) | 17,757 (21.0%) |
| parsed fully | 1.2% | 1.7% |
| parsed partly | 8.7% | 19.2% |
| `addr:suburb` without a street | – | 6,285 |
| `addr:suburb` with a street | – | 1,751 |
| `addr:place` | – | 3,073 |

No address is lost, and none changes its street or number. 9,358
addresses are new, and the 1,751 with a street that gain `addr:suburb`
had one before. Checked by hand, 39 of
40 random `addr:suburb` without a street name a locality of the
line's town (`Regal Square` is a square), and 29 of 30 random
`addr:place` a village or locality. Matched against the 120,000 named
place nodes of the extract, 4,872 of the `addr:suburb` without a
street are a suburb, quarter or neighbourhood there and 67 a village;
of the `addr:place`, 1,922 are a village or hamlet and 582 a suburb.
Those 582 are suburbs that OSM maps only as a node with another name
nearby, or areas whose name the index doesn't have, such as `Rohini`
and `Dwarka` in Delhi or `Andheri East` in Mumbai; `addr:suburb` would
fit them better. Where the matched OSM feature has an address at all,
it mostly puts the locality into `addr:street` (90 of 498 for
`addr:suburb`), so there is little to compare with.

## Australia

### The format

OSM Australia spells out the street's type at the end of the name
(`Street`, `Road`, `Avenue`, `Court`, `Drive`, `Crescent`, `Highway`,
`Place`, `Close`, `Way`, `Grove`, `Parade`, `Terrace`, `Esplanade`,
...), and gives the house number alone: of its 97,522 house numbers in
the openstreetmap.fr extract of 31 December 2026, 91,852 are plain
numbers, 2,855 ranges without spaces (`12-14`) and 282 with spaces,
1,156 have a letter (`12A`), and 5 have a slash. Units, where mapped,
go to `addr:unit`.

AllThePlaces gives 70,958 one-line addresses in Australia (by
`address.context`), on `main` 55,686 of them (78%) with a street. Most
are shops in shopping centres, and the lines say so:

- The shop, tenancy, kiosk or suite first, often with the centre's
  name before the street: `Shop 1122, Westfield Shopping Centre 1151
  Creek Rd`, `Tenancy 1, 100 Miller Street`, `Kiosk K118, Eastland
  Shopping Centre 171-175 Maroondah Highway`, `Shop 3 Rose City
  Shopping World 81 Palmerin St`. 17,464 lines name a shop, unit,
  tenancy, kiosk, suite, level or lot, and 11,683 a centre. The
  general rules took `Tenancy` and `1` for a street and its number, or
  left such lines unsplit.
- A unit before the house number, with a slash: `Unit 7/24 Kent Way`
  (unit 7 at number 24), `4/70 Simpson Rd`, `14a/32-40 Stockton
  Avenue`, `Shop T40/533-555 High Street`, `T1/ 18 John Oxley Drive`,
  `MM1/415 McDonalds Rd`, 4,075 lines. The general rules gave
  `addr:housenumber=4/70`, or left the line unsplit when a unit word
  came first.
- The suburb, state and postcode after the street, often without a
  comma: `95 Murray St Gawler SA 5118 Australia`, `1110 Chung Wah
  Terrace, Palmerston, NT, 830` (where the general rules took `NT` for
  the street and `830` for its number).
- Ranges written out: `40 to 42 Horton Street`, `391 395 Princes
  Highway`, `54 – 68 West Esplanade`.
- A lot instead of a number, on new estates and highways: `Lot 85
  Deviation Road`, `Lot 1 Capricorn Hwy`.
- No number at all, the centre and its street: `Shop 39A, Benjamin
  Way`, `Shop 2058 Stocklands Merrylands, McFarlane Street`, or only
  the street, `Turner Drive`.
- Corners, `Cnr Beach St & Dandenong Rd`, 6,242 lines, which the rules
  for corners mostly handle already (5,272 get a street on `main`).

Of the 15,272 lines without a street on `main`, 6,208 have no number
and street type in them that a pattern could find (mostly a centre's
name alone, `Westfield Carindale`), 4,257 have a shop, unit or
centre before a number and a street of that name within about 1 km
in OSM, 1,247 are corners, and 1,141 split without anything before
the number but miss the street, mostly for what follows it.

### The rule

In `australian.rs` and `conflate`, only where the feature is in
Australia (by `addr:country`, or else by its location), once the
general rules have found nothing:

- A house number and a street anywhere in the line: the number,
  maybe a range (`32-40`, `40 to 42`, `391 395`), then up to four
  words of a name, then a street type (`St`, `Rd`, `Pde`, `Tce`,
  `Cct`, `Esp`, `Hwy`, `Wy`, ... or written out), maybe with a
  direction after it if nothing else follows (`Commercial St W`). Of
  the streets that a number starts, the shortest is tried first
  (`Marine Parade` before `Marine Parade St` in `54a Marine Parade
  St Kilda Marina`), and `St` at the start is a saint (`St Quentin
  Ave`). Whatever follows the street is left, and the state, postcode
  and `Australia` there count as understood.
- The number may come after a unit and a slash (`7/24`, `T1/ 18`,
  `Shop 1 / 634`), or be alone in its part, with the street in the
  next (`260A, Liverpool Rd`, `3/332-338, Centre Road`).
- A number right after a shop, unit, tenancy, kiosk, suite, level,
  lot, building or office word is the unit's, not the building's
  (`Shop 221 Sunshine Plaza`, `Tenancy 1, 100 Miller Street`). A
  street right after it is tried without a number, after the lines'
  other numbers: `Shop 100 Hamilton Road`, `Lot 85 Deviation Road`.
  So is a street after a shop's code (`Shop G157A Pascoe Vale Rd`,
  `T219 Syren St`), and a street that is a whole part of the line
  (`Shop 39A, Benjamin Way`, `Turner Drive`).
- To find the street, each of these is looked up as the general rules
  look up a street and number, in order, until one is found.
- In all Australian addresses, from these rules or the general ones,
  a house number with a unit before a slash gives the unit to
  `addr:unit` and the number to `addr:housenumber`: `4/70` is unit 4
  at number 70, `14a/32-40` unit 14a at 32-40, `MM1/415` unit MM1 at
  415. Not two numbers of two digits or more, of as many digits and
  the same parity, the second larger by at most 20, which are rather
  a range (`163/165 Hampton Street`).
- House numbers get a hyphen without spaces between the two ends of a
  range: `40-42` for `40 to 42`, `391-395` for `391 395`, `172-176` for
  `172–176`.

In `unit.rs`, everywhere: `Tenancy` and `Kiosk` are unit words (`Tenancy
1`, `Kiosk 8`), and `Shop T40/533-555 High Street` is shop T40 at
numbers 533 to 555, as `Unit 1/89 Norseman Approach` already was
unit 1 at number 89.

### How we measured

Pipeline runs of `main` (19d98be) and of the change, on the
openstreetmap.fr extract of Australia of 31 December 2026, and the
AllThePlaces features of run 2026-12-26-13-32-33 in a box around
Australia, without the spiders of address points, poles, trees,
graves, street lamps and cabinets and radio licences, which give no
one-line addresses of shops. Of the one-line addresses with a digit, a
sample of 3,000, no spider more than 300, each paired with the
nearest OSM address within 60 m whose house number's digits all
appear in the line, and which has `addr:street`. That OSM address is
the reference. A name is right if it equals the reference's after
folding case and punctuation, and a house number if it equals it
after folding case and spaces. Scripts: `address-australia/` in the
project files.

### Results

| | `main` | change |
|---|---:|---:|
| sampled | 3,000 | 3,000 |
| right (name and house number as the reference) | 74.0% | 82.6% |
| name as the reference | 85.3% | 93.0% |
| house number as the reference | 76.0% | 84.8% |
| house number one of the reference's | 87.4% | 94.6% |
| another street | 2.8% | 3.2% |
| no address | 11.9% | 3.8% |

None of the 3,000 was right on `main` and isn't with the change. Of
the 11 sampled lines that get a street only with the change and
another one than the reference, 9 have that street within about
100 m of the reference: a corner (`Lot 2 Brechin Dr Cnr Princes Hwy`)
or the street that the line names for a centre on two streets
(`Northland Shopping Centre 2-50 Murray Rd`). Over all rows of the
two runs:

| | `main` | change |
|---|---:|---:|
| one-line addresses | 70,958 | 70,958 |
| with a street | 55,686 | 63,733 |
| ... found by the Australian rules | | 8,047 |
| ... of these, without a house number | | 3,322 |
| with a house number | 51,526 | 56,251 |
| with a slash in the house number | 1,892 | 197 |
| with `addr:unit` | 9,281 | 15,439 |
| with nothing unparsed | 43,982 | 47,389 |

### Compared with libpostal

The same 3,000 lines through libpostal (built from `master` at
25099c5, `parse_address` with the country `au`, the line followed by
the suburb and state that `conflate` found), whose `road` counts as
right if it equals the reference's street once the street types are
written out, as a lookup in OSM would make it:

| | `main` | change | libpostal |
|---|---:|---:|---:|
| name as the reference | 85.3% | 93.0% | 79.9% |
| house number as the reference | 76.0% | 84.8% | 77.3% |
| right | 74.0% | 82.6% | 63.7% |
| another street | 2.8% | 3.2% | 19.5% |

libpostal gives a `road` for nearly every line, but a fifth of them
aren't the reference's, mostly where the line has more than the
street: it keeps a corner in brackets (`glenferrie rd cnr malvern
rd`), takes a note or a level for the road (`near coles`, `next to
the domain radiology`, `lower`), the shop for the house number (`shop
36a`, `level 1`), and keeps a unit before a slash in it (`22/24`).

### Not yet handled

- **A centre's name alone**: `Westfield Carindale`, `Shop 22 Narellan
  Town Centre`, `Kiosk 103 Logan Hyperdome Shopping Centre`, most of
  the 7,225 lines still without a street. The centre is often in OSM
  as a `shop=mall`, whose address the feature could take.
- **Spellings that OSM doesn't share**: `Chesterpass Rd` for `Chester
  Pass Road`, `Princess Highway` for `Princes Highway`, `Robert St` for
  `Roberts Street`, `Hanna Rd` for `Hannah Road`, `O'CALLAGHANS
  PARADE` where OSM has both `OCallaghans Parade` and `O'Callaghans
  Parade`.
- **Two numbers joined by `and` or `&`**: `6 and 14 Castle St` gives
  `14`, where OSM has `6-14`. And `4/6 Niangala Cl` is unit 4 at
  number 6 here, but `4-6` in OSM.
- **A unit number taken for the house number**: `Unit 1499 Lower West
  Burleigh Road`, or `Shop 391 Hamilton Rd`, which may be shop 391 or
  number 391, give the street alone.
- **Suburbs after the street** stay unparsed (`Gawler` in `95 Murray
  St Gawler SA 5118`), as do the centres' names (`Westfield Shopping
  Centre`) and floors such as `Ground Floor`.

## Iran

### The format

Iranian addresses are written in Persian and lead the way from a
large street to a smaller one, then give landmarks around the place,
and rarely a house number, the *plaque* (`پلاک`): `میدان امام حسین،
خیابان معلم، جنب آموزشگاه شاهد` (Imam Hossein Square, Moallem
Street, next to Shahed School), `بلوار امام خمینی، بین خیابان 43 و
41، روبروی دبستان قدس` (Imam Khomeini Boulevard, between streets 43
and 41, opposite Qods school), `خیابان شهید اندرزگو، کوچه تابان، پلاک
۳`. Words before a street or a landmark say how the place lies to it:
`نبش` (at the corner of), `روبروی` (opposite), `جنب` and `کنار` (next
to), `بین` and `حدفاصل` (between), `بعد از` and `نرسیده به` (after,
before), `تقاطع` and `چهارراه` (crossing); `ابتدای`, `انتهای` and
`اواسط` put it at the start, end or middle of the street after them.

In the AllThePlaces run of 26 December 2026, 3,645 of the 4,019
features with `addr:country=IR` come from Ofogh Kourosh, all with
such lines in `addr:full`. The rest have no address, or an English
one.

OSM Iran, in the Geofabrik extract of 31 December 2026, names most
streets with their type (`بلوار`, `خیابان`, `کوچه`, `میدان`), but
many without (`حجاب`, `شهید بهشتی`), and the same street may be a
`خیابان` in an address and a `بلوار` in OSM (`خیابان جام جم`, `بلوار
جام جم`). Titles before a person's name come and go: `خیابان بهشتی`
for `شهید بهشتی`, `بلوار چمران` for `بلوار شهید چمران`. Some names
have Persian digits, some ASCII ones (`خیابان ۱۷ شهریور`, `خیابان 17
شهریور`), and some the Arabic `ي` and `ك` for the Persian `ی` and
`ک`.

### The rule

`match_key`, everywhere: the Arabic `ي`, `ى` and `ك` become `ی` and
`ک`, the Persian and Arabic digits ASCII digits, the tatweel `ـ` is
dropped, and a space goes between Arabic letters and digits (`کوچه۴`
is `کوچه 4`). `MATCH_KEY_VERSION` is now 4.

In `iranian.rs` and `conflate`, only in Iran and for lines with
Arabic letters, before the general splitting:

- The line is cut at `،`, `,`, `؛`, `;` and ` - `, and a part again
  before a word of the list above (`بلوار امام خمینی بعد از مصلی
  امام`).
- The place is on the last part that starts with a street type
  (`خیابان`, `خ`, `بلوار`, `بولوار`, `کوچه`, `ک`, `میدان`, `فلکه`,
  `بزرگراه`, `اتوبان`, `آزادراه`, `جاده`, `کوی`, `کنارگذر`), maybe
  after `ابتدای`, `انتهای` or `اواسط`. A part that starts with a word
  of the list is only near the place. `بلوارفرحزادی` is `بلوار
  فرحزادی`.
- The number after `پلاک` is `addr:housenumber`, in ASCII digits;
  `12/1` too, but not `125.1`.
- The street is looked up as usual, and if not found, among the
  streets and `addr:street`s nearby with the same name, once its type
  and the titles before it (`شهید`, `دکتر`, `آیت الله`, `استاد`,
  `سردار`, ...) are left out: best with the same type, then with no
  type on one side, then a `خیابان` for a `بلوار`. Squares only fit
  squares, a name without a letter (`کوچه 7`) only the same type, and
  `امام` is not a title. If names that differ fit equally well, the
  address is ambiguous.

The landmarks stay in `address.unparsed`; `پلاک`, `ابتدای`, `انتهای`
and `اواسط` count as understood, and `،` and `؛` as separators.

### How we measured

Pipeline runs of `main` (a48268f) and of the change on the Geofabrik
extract of Iran of 31 December 2026 and the AllThePlaces features of
run 2026-12-26-13-32-33 in a box around Iran.

### Results

`main` found no street for any of the 3,645 Ofogh Kourosh lines. The
change finds 1,804 (49%), 129 of them with a house number; 988 of the
streets are found only by the looser comparison. No feature outside
Iran changed, in that box also none in Iraq, the Gulf states, Turkey
or Armenia.

Of 50 found addresses drawn at random, all 50 named a street that the
line puts the place on or at the start of. Of the 37 found addresses
whose matched OSM feature has an `addr:street`, 23 agree; most of the
others give the cross street of a corner, or the square, where the
line gives the other.

### Not yet handled

- About 740 lines have no part with a street type: `چهارراه امام
  خمینی، جنب حسینیه علی اصغر`, `اشکنان، کنار بانک تجارت`, or streets
  by width, `بیست متری جانبازان` (20-metre Janbazan).
- A corner street alone (`شهرک نسابه، نبش خیابان سید ضیا کمانه`) is
  not taken, since the place may be on either street.
- Neighbourhoods and towns before the streets (`سعادت آباد`, `شهرستان
  جم، شهر ریز`) aren't looked up as `addr:suburb` or `addr:city`.

## Georgia

### The format

Georgian names a street by the genitive of a person or place and a
street type after it: `შოთა რუსთაველის ქუჩა` (Shota Rustaveli Street),
`ილია ჭავჭავაძის გამზირი` (Ilia Chavchavadze Avenue), `თავისუფლების
მოედანი` (Freedom Square). OSM Georgia names streets so, mostly with
`name:en` and `name:ru` (`Shota Rustaveli Street`, `улица Шота
Руставели`), which the street-name index holds too.

In a pipeline run of `main` on the Georgia extract of 1 January 2027,
AllThePlaces gave 2,054 one-line addresses in Georgia, and 82.2% of
them split into no address at all. Nearly all come from Georgian
spiders: Bank of Georgia (774), Liberty Bank (343), Gulf (152), Wissol
(147), Rompetrol (83) and Georgian Post (78), and Wildberries and
Lukoil write in English or Russian. Sorted by why:

- **The number after a sign**: `#`, `N` or `№`, sometimes glued to the
  street, sometimes in a part of its own: `ჭავჭავაძის გამზ. #7`,
  `გამსახურდიას ქ.#23`, `ილია ჭავჭავაძის N43`, `თბილისი, ვახტანგ
  გორგასლის ქუჩა №4`, `ქალაქი თბილისი, დიმიტრი გულიას ქუჩა, N 22`, and
  a letter apart: `ყაზბეგის გამზირი #24 გ` for OSM's `24გ`. The
  general rules left most of these unsplit.
- **The type shortened or left out**: `ქ.` for `ქუჩა`, `გამზ.` for
  `გამზირი`, `შეს.` for `შესახვევი`, `მოედ.` for `მოედანი`: `ბათუმი,
  რუსთაველის ქ. 28`, `ჭავჭავაძის N43`.
- **The first name left out, or an initial**: `რუსთაველის ქ.` for
  `შოთა რუსთაველის ქუჩა`, `ი. ჭავჭავაძის გამზ.` for `ილია ჭავჭავაძის
  გამზირი`, `ალ. ლობჟანიძის` for `ალექსანდრე ლობჟანიძის`. In English
  too: `Rustaveli str` for `Shota Rustaveli Street`, and Lukoil's `ул.
  Агмашенебели` for `улица Давида Агмашенебели`.
- **The nominative for the genitive**: `კოსტავა ქ.` for `კოსტავას
  ქუჩა`, and Gulf's type first, as Russian does: `ქუჩა თავისუფლება` for
  `თავისუფლების ქუჩა`. English-language spiders do the opposite, and
  keep the genitive that OSM's `name:en` drops: `Javakhetis Street` for
  `Javakheti Street`.
- **The town, district or municipality first**: `ქალაქი ბათუმი`,
  `სამტრედიის რაიონი`, `ზესტაფონის მუნიციპალიტეტი`, `დ. ჩოხატაური`.
- **No address**: villages (`სოფელი შინდისი`, `ხულო, სოფელი
  ვაშლოვანი`), metro stations (`მეტრო "ავლაბარი"`), "near" notes
  (`სუხიშვილის ქუჩის მიმდებარედ`), kilometres of a road (`თბილისი-
  სენაკი-ლესელიძის მაგისტრალი მე-204 კმ`), microdistricts and blocks
  (`გლდანი, IV მ/რ, კორპუსი #99`). Most of the lines still without an
  address are of these kinds.

### The rule

In `georgian.rs` and `conflate`, for places in Georgia by
`addr:country`, or else by location:

- A line is cut into comma-separated parts, without a note in
  parentheses. A part gives a street and a house number if it ends
  with a number, maybe after `#`, `N`, `№` or `No`, maybe glued to the
  street, and maybe with a letter after a space; or if it is a street
  and the next part only a number (`გულიას ქუჩა, N 22`), or only a
  number and the next part a street (`31, Shota Rustaveli Avenue`); or
  if it starts with a number and a street not in Georgian script
  (`2 Chovelidze Street`), since Georgian names may start with a
  number (`26 მაისის ქუჩა`, 26 May Street). Not a number before `კმ`
  or `km`, after `მე-` (an ordinal), with `-ის`, or of four digits, a
  postcode (`0108`, `6000`); and not a building (`კორპუსი 310`). The
  candidates are tried in order, and the first whose street is found
  wins; if none is, the general rules still run. Towns, districts and
  villages have no number, so they are passed over.
- A street that isn't found as written is compared with the streets
  nearby by its type and the stems of its other words. The type may be
  shortened (`ქ.`, `გამზ.`, `St`, `ул.`), and may come first or last;
  if both names have one, it must be the same. A stem is a word without
  the ending of its case: `-ის` (after which the stem's final `-ა`,
  `-ე` or `-ი` is gone), or `-ს` after a vowel, and then a final `-ა`,
  `-ე` or `-ი`; so `რუსთაველის` and `რუსთაველი` are both `რუსთაველ`,
  `კოსტავას` and `კოსტავა` both `კოსტავ`, and `Javakhetis` and
  `Javakheti` both `javakhet`. In Latin script `gh` is also `g`
  (`Aghmashenebeli`, `Agmashenebeli`). The address may leave out up to
  two words at the start of OSM's name, but no number or street type
  (`აღმაშენებლის ქ.` is no `მე-3 აღმაშენებლის ქუჩა`), and may shorten
  a word but the last to one or two letters that start it. Only one
  street nearby may fit, where two names that fit each other count as
  one (`Shota Rustaveli Avenue` and `Rustavelis Gamziri`, two ways of
  one avenue); first among the roads, then among OSM's addresses. This
  runs before the guesses for other countries, which found several
  streets where this finds one.
- A house number with a letter after a space is written without it,
  as OSM Georgia does: `24გ` for `24 გ`.

In `unparsed.rs`, everywhere: `ქალაქი`, `ქ.`, `დაბა`, `დ.`, `სოფელი`,
`რაიონი`, `მუნიციპალიტეტი` and `საქართველო` count as understood
around a place, as `г.` and `с.` do.

### How we measured

Pipeline runs of `main` (a48268f) and of the change, on the
openstreetmap.fr extract of Georgia of 1 January 2027 and the
AllThePlaces features of run 2026-12-26-13-32-33 in a box around
Georgia (10,645 features, 7,862 with `addr:country=GE`). Rows count
for Georgia by `addr:country`, or else by the address context. Each line was compared, as for
Australia, with the nearest OSM address within 60 m whose house number
the line holds (714 lines), and each row whose address changed with
the OSM feature it matched, where that has an `addr:street`. Scripts:
`address-georgia/` in the project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 2,054 | 2,054 |
| parsed fully | 15.4% | 49.4% |
| parsed partly | 2.4% | 2.9% |
| not parsed | 82.2% | 47.7% |

Against the nearest OSM address (714 lines):

| | main | change |
|---|---:|---:|
| same street | 24.5% | 67.4% |
| same house number | 21.1% | 57.6% |
| both right | 19.9% | 53.8% |
| no street | 73.8% | 28.2% |
| another street | 1.7% | 4.5% |

No line that `main` got right is wrong in the change. Of the
"another street" lines that the change added, most are OSM's spelling
of the same street in another language or form (`Vladimer Vekua
Street` for `ვლადიმერ ვეკუას ქუჩა`, `რაფაელ აგლაძე` for `რაფიელ
აგლაძის ქუჩა`) or a corner building numbered on the cross street. A
few are real doubts, where the address gives another type than the
street nearby has: `ჭავჭავაძის ქ. #50`, taken for `ზურაბ ჭავჭავაძის
ქუჩა`, is at `ილია ჭავჭავაძის გამზირი 50` in OSM.

Of the 77 changed rows whose matched OSM feature has an
`addr:street`, 59 give the same street, and 35 of the 49 with a house
number on both sides the same number too.

By spider, parsed fully: Bank of Georgia 12% → 58%, Liberty Bank
20% → 42%, Gulf 1% → 37%, Wissol 12% → 46%, Rompetrol 6% → 28%,
Georgian Post 3% → 65%, Wildberries 38% → 56%, Lukoil 20% → 32%.

### Villages and microdistricts (#1452)

After the rules above, 980 of the 2,054 lines still gave no address:
182 name a village (`ზესტაფონის რაიონი, სოფელი შროშა`), 52 a
microdistrict or quarter (`გლდანი, IV მ/რ, კორპუსი #99`), 50 a
kilometre of a road, 49 say "near" something, 44 are metro stations,
and most of the others name a mall or a place without an address.

In the Georgia extract of 1 January 2027, 346 addresses give the name
of a village's place node as `addr:place`, mostly without a house
number; others give the village as `addr:city`. In Tbilisi and Rustavi,
the blocks of the Soviet microdistricts are numbered within them, and
most of the 1,940 addresses with `addr:place` and no `addr:street` give
the microdistrict or quarter and the block's number:
`addr:place=გლდანის მე-7 მიკრო რაიონი`, `addr:housenumber=18`, or
`დიღმის მასივი, III კვარტალი`, `ვარკეთილი-3 II მიკრო რაიონი`, `მე-17
მიკრორაიონი`. The spellings vary (`გლდანის მე-4 მიკრო რაიონი`,
`გლდანი IV მ/რ`, `გლდანის IV მ/რ`), and many microdistricts, such as
Mukhiani, Temka and Nutsubidze, have no such addresses yet.

The rules, in `georgian.rs` and `conflate`, for places in Georgia, when
no street of the line is found:

- **Microdistricts and quarters.** The line's microdistrict (`მ/რ`,
  `მკრ.`, `მიკრორაიონი`, `მიკრო რაიონი`, `Microdistrict`) and quarter
  (`კვ.`, `კვარტალი`, `kvartali`) are read with their numbers, the
  ordinal just before the word (`IV`, `მე-4`, `1-ლი`, `4-ე`, `3`,
  `IIIა`), or else a Roman or Georgian one just after it (`მ/რ I`).
  OSM's `addr:place` nearby, from the neighbourhood-name index, must
  have the same numbers, and each of its other words, such as the
  district, must be in the line, by its first four letters
  (`ვაზისუბნის` and `ვაზისუბანი`). Of several spellings, the one in the
  most cells wins. The block's number, after `კორპუსი` or `კორპ.`, or
  alone at the end, is `addr:housenumber`, unless the line says the
  place is only near it (`მიმდებარედ`, `403-ის მიმდებარედ`) or the
  number is a plot's (`ნაკვეთი 14/430`).
- **Villages.** In a line without a house number, a part with
  `სოფელი`, `სოფ.` or `სოფელ` (village), `დაბა` (small town),
  `დასახლება` (settlement), or the Russian `с.` or `село`, names a
  village; so does a part that ends with `დასახლება`, as OSM's own
  addresses spell some (`აეროპორტის დასახლება`). It is looked up
  without the word, then with it, among OSM's `addr:place` nearby and
  the place nodes within about 2 km, and then among the areas around
  the feature; just one may fit, and the address is `addr:place` as
  OSM spells it. The areas come last, since they give the name in the
  line's language (`Мисакциели` for `მისაქციელი`). Not if another part
  names a street without a number (`დაბა ასპინძა, ქუჩა ვარძია`), which
  the village alone would leave out. The parts of the district or
  municipality (`ზესტაფონის რაიონი`, `რაიონი ხონი`) count as understood.

Measured as above, on the same extracts, against `main` (b80d5b5):

| | main | change |
|---|---:|---:|
| parsed fully | 49.4% | 56.3% |
| parsed partly | 2.9% | 4.1% |
| not parsed | 47.7% | 39.6% |

151 lines now give a village, mostly from Liberty Bank (87), Gulf (30),
Bank of Georgia and Wissol; 15 of them keep a part we don't parse, such
as a customs post (`საბაჟო გამშვები პუნქტი`). 16 give a microdistrict,
7 of them with the block's number. Of the 714 lines with an OSM
address nearby, none that `main` got right changed, and the 4
microdistrict lines among them have OSM's place and number, if in
another of its spellings in 2 of them (`გლდანი III მ/რ` for `გლდანის
მე-3 მიკრო რაიონი`).

### Not yet handled

- **Microdistricts that OSM has no addresses of**, as Mukhiani, Temka
  and Nutsubidze, and English and Russian lines (`Tbilisi, Mukhiani I
  kvartalshi 2`, `Тбилиси, 3-Й Квартал 11`), whose district OSM's
  Georgian names don't share. A number after the full word
  (`კვარტალი 5`) isn't read, since it may be the block's.
- **Kilometres**: `აღმაშენებლის ხეივანი მე-14 კმ`, `რუსთავი, წითელი
  ხიდის გზატკეცილი 20 კმ.`, for `addr:milestone`.
- **Russian genitives and translations**: `ул. В. Староселски`,
  `Алея Давида Агмашенебели`, `Шоссе Цхнети` where OSM's `name:ru`
  has another form, and English translations (`Airport Highway`,
  `University Street`).
- **Streets without a type whose name fits several streets nearby**,
  as `აღმაშენებლის #38` with `აღმაშენებლის ქუჩა` and `აღმაშენებლის
  გამზირი` in one town.

## Ireland

### The format

Most Irish addresses have no house number. OSM Ireland gives
`addr:street` to nearly all of its addresses (387,918 of the 402,602
with `addr:housenumber` in the openstreetmap.fr extract of the island
of 31 December 2026, where 387,597 house numbers are plain numbers),
but a shop in a town is on its `Main Street` and a filling station on
the `Dublin Road` out of it, and AllThePlaces mostly gives no number.
Street names end with a type (`Road`, `Park`, `Avenue`, `Drive`,
`Street`, `Court`, `Grove`, `Crescent`, ...), or start with `The`
(`The Square`, `The Mall`, `The Diamond`); many housing estates and
rural roads have a name without a type (`Cois Cairn`, `Bohermore`,
`Brackernagh`). Irish-language names are in `name`, with the English
one in `name:en`, in the Gaeltacht.

AllThePlaces gives 11,077 one-line addresses in Ireland (by
`address.context`), on `main` 1,231 of them (11%) with a street. The
lines are comma-separated parts, with the street among the business,
a shopping centre or retail park, the townland, the town, the county
and the Eircode:

- `LISTOWEL POST OFFICE, SUPERVALU SHOPPING CENTRE, CONVENT STREET,
  LISTOWEL, CO. KERRY`, as An Post gives its 3,100 post offices and
  post points, the largest spider here;
- `Costa Coffee, Lakelands Retail Park, Dublin Road, Cavan, Co. Cavan,
  H12 FW70`, `Tralee Road, Killarney, Kerry, V93 HNN1`, `Main St,
  Newbridge, Kildare`;
- the street alone: `Cork Road`, `Galway Rd.`, `JAMES FINTAN LALOR
  AVENUE`;
- a number, where there is one, before the street, maybe after a
  unit: `Bank of Ireland, 8 Lower Castle Street, Tralee`, `Unit 13
  Opera Lane, Cork, T12 XH98`, `Units 1 + 2, Leopardstown Shopping
  Centre, Ballyogan Avenue`;
- the street before the town without a comma: `Gort Road Ennis`,
  `Swords Road Santry`.

The general rules need a house number, so only the 1,864 lines with a
digit besides the Eircode and Dublin district could split. Of the
9,846 lines without a street on `main`, 3,846 have a part with a
street type that names a street within about 1 km in OSM, 332 an
untyped part that does, and the rest name no street OSM has nearby:
mostly a townland and a town (`KILCRUTTIN, TULLAMORE, CO. OFFALY`,
`BALLYNADOCK, ARAGLIN, MALLOW, CO. CORK`), which is how rural Irish
addresses go.

### The rule

In `irish.rs` and `conflate`, only where the feature is in Ireland
(by `addr:country`, or else by its location), once the general rules
have found nothing:

- The line is cut at commas. The county (`Co. Cork`, `County Kerry`),
  the Eircode (`D02 Y062`, `H12 FW70`), the Dublin postal district
  (`Dublin 15`, `Dublin 6W`), `Ireland` and `N/A` count as understood.
  An Post's office names (`BRIDGE STREET POST OFFICE`, `CLONAKILTY
  DELIVERY SERVICE UNIT`) aren't tried as streets.
- A unit and its code at the start of a part (`Unit 4`, `Units 23-25`,
  `Unit 3 & 4`, `Units 1&2`, `Shop 2`) are skipped; a number there is
  the unit's. Otherwise a number at the start (`8`, `21A`, `48-49`),
  or alone in the part before, is the house number.
- The street candidates, in this order: parts that end with a street
  type (maybe followed by `Upper`, `Lower`, `North`, `South`, `East`,
  `West` or `Middle`), first those with a house number; then the start
  of a part up to a street type (`Gort Road` of `Gort Road Ennis`);
  then untyped parts of up to four words without a digit, but not the
  last part that needs a tag, which is mostly the town. Between parts,
  the order of the line.
- Each is looked up as the general rules look up a street, with or
  without a number, until one is found. If none is found as written,
  one that differs only by an apostrophe is (`Harolds Cross Road` for
  `Harold's Cross Road`, `William OBrien Street` for `William O'Brien
  Street`), or by `Upper`, `Lower` or `Middle` put first, where OSM
  Ireland puts it last (`Lower Castle Street` for `Castle Street
  Lower`): 119 lines.

### How we measured

Pipeline runs of `main` (7d2c22f) and of the change, on the
openstreetmap.fr extract of Ireland of 31 December 2026 (the whole
island), and the AllThePlaces features of run 2026-12-26-13-32-33 in a
box around it (22,787). Since most lines have no number, the nearest
OSM address is a reference for few of them, so we used two:

- The `addr:street` of the OSM feature that `main` matched the ATP
  feature with, for the 2,884 lines where it has one. A name is right
  if it equals the reference's after folding case and punctuation.
- As for the other countries, of the lines with a digit besides the
  Eircode and Dublin district, a sample (811, no spider more than a
  tenth), each paired with the nearest OSM address within 60 m whose
  house number's digits all appear in the line.

Scripts: `address-ireland/` in the project files.

### Results

Against the street of the matched OSM feature:

| | `main` | change |
|---|---:|---:|
| lines | 2,884 | 2,884 |
| the reference's street | 16.1% | 58.4% |
| another street | 2.2% | 13.8% |
| no street | 81.7% | 27.8% |

None of the 2,884 was right on `main` and isn't with the change, and
none of the 811 of the second table either. Most
of the lines that get another street than the reference give that
street themselves, and the OSM feature has another: a shop on a
corner, or a retail park or shopping centre that OSM gives as the
street where the line gives the road (`UNIT 2, ARDKEEN RETAIL PARK,
DUNMORE ROAD`, OSM's `Ardkeen Retail Park`; `Old Youghal Road, Mayfield
Business Park`, OSM's `Mayfield Business Park`). Of the lines whose
reference street is in the line too, 39 got another street of the
line, as in `Spar Five Lamps, ALDBOROUGH COURT, NORTH STRAND ROAD`,
where `Aldborough Court` is a building.

Against the nearest OSM address, for lines with a number:

| | `main` | change |
|---|---:|---:|
| sampled | 811 | 811 |
| right (name and house number as the reference) | 47.7% | 52.5% |
| name as the reference | 59.9% | 71.5% |
| house number as the reference | 53.8% | 58.8% |
| another street | 8.6% | 14.8% |
| no address | 31.4% | 13.7% |

Over all rows of the two runs:

| | `main` | change |
|---|---:|---:|
| one-line addresses | 11,077 | 11,077 |
| with a street | 1,231 | 6,007 |
| ... found by the Irish rules | | 4,777 |
| ... of these, without a house number | | 4,693 |
| with a house number | 1,227 | 1,311 |
| with nothing unparsed | 798 | 3,379 |

### Left open

Tracked in [brawer/osmdiffs#1454](https://github.com/brawer/osmdiffs/issues/1454).

- Lines of a townland and a town only, with no street OSM has nearby:
  about 5,000, most of An Post's rural post points. They want
  `addr:place` or nothing, as OSM Ireland's own rural addresses mostly
  give a townland in `addr:street`.
- Apache Pizza's lines give the house number after the town, `Ashe
  Street, Cloonalour 4, V92 CP29 Tralee`, and the number stays
  unparsed.
- A number before a building's name, then the street: `35 Curzon
  House, Abbey Street lower`.
- Northern Ireland is in Great Britain by `addr:country`, and keeps
  the general rules.

## Israel

### The format

On the AllThePlaces features of run 2026-12-26-13-32-33 in a box
around Israel and Palestine, 4,469 one-line addresses are in Israel
by `addr:country` or location, and `main` parsed 20.2% of them fully
and 78.0% not at all. Sorted by why:

- **Street types that OSM leaves out, or keeps.** OSM Israel names
  most streets without `רחוב` (street), but keeps `שדרות`
  (boulevard) and `דרך` (road) where the street sign has them.
  Addresses write `רחוב הרצל 5` and `רח' הרצל 5` for OSM's `הרצל`,
  `שד' ירושלים` for `שדרות ירושלים`, and `יגאל אלון 94` for `שדרות
  יגאל אלון` or `דרך משה דיין 3` for `משה דיין`, as they please.
- **Hebrew spellings.** Hebrew writes some vowels as the letters `י`
  and `ו`, or leaves them out (`התעשייה` and `התעשיה`, `התקווה` and
  `התקוה`, `דיזינגוף` and `דיזנגוף`), puts the article `ה` before a
  name or not (`החיטה`, `חיטה`), and marks abbreviations with a
  gershayim or not (`האשל"ג`, `האשלג`; `ביל"ו`, `בילו`).
- **Latin transliterations.** Many chains write the streets in Latin
  letters, and spell the Hebrew in many ways: `Sheinkin St 60` for
  OSM's `name:en` `Shenkin`, `Jabotinski St` and `Jebotinski` for
  `Jabotinsky`, `HA-SATAT ST`, `Ha-Stat St.` and `HA'SATAT` for
  `HaSatat`, `Ha-Palmakh St` for `HaPalmach`, `Tzahal St.` for
  `Tsahal`, `David Tuviyahu Ave` for `Sderot David Tuviyahu`. The
  Tel Aviv bike stations (`gbfs`), 1,756 lines, are mostly so.
- **First names and titles.** OSM has `דוד בן גוריון`, `אבא
  אחימאיר`, `הרב מנחם פרוש`, where addresses write `בן גוריון`,
  `אחימאיר`, `מנחם פרוש`, or the other way round: `Zeev Jabotinsky St`
  for `Jabotinsky`.
- **The postcode before the town.** Israeli postcodes have seven
  digits: `14 Berel Kazanelson, 4440514 Kfar Saba, Israel`. The
  general rules took `Kfar Saba` for the street and the postcode for
  its house number, and in `New Beer Sheba, 8400711 Beer Sheba,
  Israel` the street `Beer Sheba` at number `8400711`.
- **A letter after the house number**: `הדקל 52 א'`, `הרצל 63 א`,
  where OSM writes `52א`.
- **The town after the house number, without a comma**: `ז'בוטינסקי
  137 בני ברק`, `Yoseftal 92 Bat-Yam`, mostly from Dor Alon.
- **No street**: junctions (`צומת עין המפרץ`), roads (`כביש 4 אחרי
  צומת קדימה`), kibbutzim and malls (`קניון עזריאלי`), mostly from
  the fuel stations of Paz, Dor Alon and Delek. About 1,700 lines.

### The rule

In `israeli.rs` and `conflate`, for places in Israel or Palestine by
`addr:country` or by location:

- A street that isn't found as written is looked up by
  `israeli_street`, which folds a name so that the ways of writing it
  compare equal. A Hebrew name loses its street type in front (`רחוב`,
  `רח'`, `שדרות`, `שד'`, `דרך`, `סמטה`), the article `ה` before each
  word, and the letters `י` and `ו` after the first of a word. A name
  in Latin letters loses its street types anywhere (`St`, `Street`,
  `Blvd`, `Ave`, `Sderot`, `Derech`, `Road`) and `Ha` before a word,
  makes one of the letters that spell one Hebrew letter (`ch` and `kh`
  are `h`, `tz` and `ts` are `z`, `c` and `q` are `k`, `w` is `v`) and
  keeps the first letter and the consonants of each word. Words of a
  single letter, as `match_key` leaves them from `ז'בוטינסקי`, `קק"ל`
  and `Ze'ev`, are joined to the word before. Only names in the same
  script are compared: Hebrew with OSM's `name`, Latin with its
  `name:en` and other names in Latin letters.
- Three fits are tried in turn, and the first that finds streets must
  find a single one: the same words and street types (`שד' ירושלים`
  for `שדרות ירושלים`, where a `ירושלים` is nearby too), then the same
  words, then one name being the other's last words (`בן גוריון` for
  `דוד בן גוריון`), which in Hebrew must agree with the vowel letters
  too (`אפיקים` is no `נחל אופקים`), needs four letters, and five
  where OSM's name is the shorter, so that `RAMAT HASHARON 1` isn't
  `HaSharon`. First among the roads, then among OSM's addresses.
- A line with a part that is a postcode, a postcode and a town, or
  the country (`4440514 Kfar Saba`, `Israel`, `ישראל`), takes its
  street and house number from the first other part that has them;
  if none has, and the general rules would have taken the postcode
  for the house number, the line gives none.
- A house number with a Hebrew letter after a space is split off
  (`הדקל` and `52 א'`), and written as OSM writes it (`52א`).
- A line that the general rules leave unsplit, with a number between
  words, gives the words before as the street and the number
  (`ז'בוטינסקי 137 בני ברק`), unless they are a road (`כביש 35`) or a
  post box. The street must then be found nearby.

### How we measured

Pipeline runs of `main` (14ec1d1) and of the change, on the
openstreetmap.fr extract of Israel and Palestine of 1 January 2027 and
the AllThePlaces features of run 2026-12-26-13-32-33 in the box
34.2–35.95°E, 29.4–33.45°N. Each row whose address is new was compared
with OSM's addresses within 150 m: whether one has the same street
and number, the same street, or a street that `israeli_street` fits.
Scripts: `address-israel/` in the project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 4,469 | 4,469 |
| parsed fully | 20.2% | 52.2% |
| parsed partly | 1.7% | 8.3% |
| not parsed | 78.0% | 39.5% |

The bike stations went from 8.2% to 56.7% parsed fully, the other
spiders from 28.0% to 49.2%. 1,726 addresses are new. Of these, 796
have an OSM address within 150 m with the same street and number, 432
one with the same street, and 41 one whose street is spelled
otherwise but fits (`Koifman Street` for `קויפמן יחזקאל`); 183 have
no OSM address nearby. The other 274 have OSM addresses nearby only
on other streets; in a sample of 60 of them, the street found was the
one that the line names, as a road nearby, but for two lines of
`דרך חיפה`, found as `דשנים`, a road nearby that OSM also names so.
A third, `RAMAT HASHARON 1` as `HaSharon`, is why OSM's name must be
longer when it is the shorter one. One address that `main` found is gone: `Al Quds 3010000`
was the street `القدس` at the postcode as house number.

A spider writes the gershayim as a broken HTML entity, `התרנ"e;א`
for `התרנ"א`, from `&quote;`. The street matching reads `"e;` and
`&quot;` as `"` ([#1455](https://github.com/brawer/osmdiffs/issues/1455)).

### Not yet handled

- **Roads by number**: `כביש 4`, `כביש מס' 71`, with a junction or a
  place after it, as fuel stations give them. OSM has the roads' `ref`,
  but the lines rarely say where on the road.
- **Junctions, kibbutzim and malls** without a street (`צומת גבעת
  זאב`, `קיבוץ שפיים`, `קניון עזריאלי`).
- **Transliterations that OSM's `name:en` doesn't share**, where the
  Hebrew name has none or another (`King David St` for `המלך דוד`,
  `Hapalmach` where OSM has no `name:en`), and misspellings
  (`Menachen Begin`, `Haplmahch`).
- **Arabic street names** in Arab towns, which OSM often names in
  Hebrew or Arabic only.

## Colombia

### The format

Colombian cities are laid out on a grid of numbered streets: *calles*
run one way, *carreras* the other, and *diagonales* and
*transversales* at an angle. An address names the street the
building is on, then, after `#` or `No.`, the number of the nearest
cross street and the distance from it in metres: `Calle 5 # 10-20` is
on Calle 5, 20 m from Carrera 10. Streets and cross streets may have
letters (`Calle 19A`, `79BB`), `Bis` (`Carrera 3A Bis`) and a side of
the city (`Calle 36 Sur`, `Carrera 1 Este`, `Avenida 3 Norte`).

OSM keeps the street in `addr:street`, spelled out, and the rest in
`addr:housenumber`, without the sign. Of the 79,752 OSM features with
`addr:housenumber` in the geo2day extract of 31 December 2026, 62,562
have `addr:street`. 26,268 of these start with `Carrera`, 25,955 with
`Calle`, 4,005 with `Avenida`, 947 with `Transversal` and 819 with
`Diagonal`. 38,826 house numbers look like `28-30` and 7,883 like
`19A-40`; a side stays in the house number where it belongs to the
cross street (`25 Sur - 81`, `13-22 Este`).

AllThePlaces gives 4,739 one-line addresses in Colombia (by
`address.context`), a third of them from Terpel, then Texaco,
MoneyGram and the bike-share stations of `gbfs`. They write them in
many ways:

- The sign as `#`, `No.`, `No`, `Nº`, `N°`, `N.`, `Nro.`, `numero`,
  glued or not (`#5-20`, `No.17-35`), after a comma or not, or none:
  `Carrera 7 6-13`, `Calle 50 50A-50`.
- Terpel without sign or dash, as three numbers: `CR 8 10 06`, `CL 18
  18 143`, `CR 13 1 SUR 14`.
- The street type abbreviated: `Cl`, `Cll`, `Cra`, `Cr`, `Kr`, `Kra`,
  `Dg`, `Tv`, `Tr`, `Av`, and Bogotá's `AK` and `AC` (*Avenida
  Carrera*, *Avenida Calle*).
- Letters apart or together, in either case: `Calle 19 A`, `calle
  45b`, `151 C-84`, `46-B-120`; spaces around the dash: `122 -05`,
  `27a - 9`.
- A shop or mall before the street, a unit, district or city after it:
  `MANGO TESORO Cra 25A # 1A Sur-45 Local 3006`, `Carrera 27, No.
  22A-32, Barrio San Antonio, Sincelejo`.

The general rules split only 3.4% of these lines. They took the `#`
for a unit, as in the US, or the street's number for the house
number: `Calle 10 # 6-17` became `addr:street=calle` and
`addr:housenumber=10`.

### The rule

`src/matchers/address/colombian.rs` handles the lines of features in
Colombia before the general rules:

- A street is a type, spelled out or abbreviated, and a number of at
  most three digits, with a letter, `Bis` and a side: `Cra 43 A SUR`
  gives `Carrera 43A Sur`. A letter apart from the number must be `A`
  to `H`, so that `N` in `CL 6 N 43 27` stays the sign and `Y` in
  `Calle 10 Y 11` isn't one. An avenue may have a name instead of a
  number (`Avenida Boyacá # 74B-31`), but then needs a sign.
- The house number follows, after a sign or a comma or nothing: the
  cross street with its letter, `Bis` and side, a dash, and the
  distance, with a side after it: `1A Sur-45`, `3-115 Este`, `18N-06`
  (Cali's *norte*). Without a dash, it takes two numbers, which makes
  three with the street's. Letters are written in capitals and glued
  to the number, as most of OSM has them, and the spaces around the
  dash dropped.
- The street may come after other words (`MANGO TESORO Cra 25A …`) and
  anything may follow the house number. `Calle 93 entre Carrera 19b y
  Diagonal 92`, two streets, isn't an address, nor is `Calle 49 11`,
  with only two numbers.
- The street is looked up near the feature as written, then with the
  letter apart (`Calle 19 A`), with `N` for `Norte` or the other way,
  and as an avenue or not (`Avenida Carrera 7` for `Carrera 7`, `Calle
  26` for `Avenida Calle 26`, `Avenida Calle 145` for `Avenida 145`),
  since OSM names Bogotá's main roads both ways. A line that splits
  but whose street isn't found gets no address, rather than the
  general rules' guess.

The run log counts the lines split so (`colombian`), those whose
street OSM has under another name (`colombian_other_name`) and those
whose street wasn't found (`colombian_no_street`).

### How we measured

Pipeline runs of `main` (a48268f) and of the change, on the geo2day
extract of Colombia with data up to 2026-12-31 (with the
`osmosis_replication_timestamp` header added by `osmium cat`), and the
AllThePlaces features of run 2026-12-26-13-32-33 in a box around
Colombia. As for Romania, each one-line address with a digit is paired
with the nearest OSM address within 60 m whose house number's digits
all appear in the line. OSM Colombia has few addresses, so only 318
lines have such a reference. We also read 160 of the lines that the
change gave an address, at random, against the line itself. Scripts:
`address-colombia/` in the project files.

### Results

| | `main` | change |
|---|---:|---:|
| one-line addresses | 4,739 | 4,739 |
| with a street and house number | 169 | 2,726 |
| with text left unparsed | 4,579 | 2,628 |
| run log: split by the Colombian rules | | 2,671 |
| run log: street found under another name | | 77 |
| run log: split, but no street found | | 318 |

Against the 318 nearby OSM addresses, with a street compared after
folding case, accents and spaces, and a house number after dropping
`#`, spaces and leading zeros:

| | `main` | change |
|---|---:|---:|
| street as the reference | 6.3% | 58.2% |
| street and house number as the reference | 5.7% | 45.6% |
| no address | 89.6% | 16.7% |

The references are often another building: 120 of the 265 lines that
got an address differ from the reference, but nearly all read the line
right. The nearest OSM address is at the next door (`Calle 99 52-50`
against OSM's `52`), at the corner on the cross street (`Calle 13 #
15-17` against `Carrera 15`), or OSM has the house number in
`addr:street` or the street in `addr:housenumber` (`Carrera 9 #
35-104` against `addr:street=35-104 anillo vial`). All 160 lines read
by hand have the street and house number that the line gives.

Three lines lost the street they had on `main`. Two of them were
wrong (`Calle 39, No 48-36` gave `calle` and `39`); the third,
`Via Mamonal Km. 3 – Kra 56 # 15 - 46`, had only `Vía Mamonal`, and
now has nothing, as Carrera 56 isn't near it in OSM. 20 lines
changed their address, all for the better: `Calle 10 # 6-17` from
`calle` and `10` to `Calle 10` and `6-17`, `Carrera 58D No. 146 - 51`
from `146` to `146-51`. Venezuela, Ecuador and Panama, in the same
box, are unchanged.

### Not yet handled

- **Streets missing from OSM**: most of the 318 lines that split but
  found no street have no road with that number within 150 m.
- **Two streets, no number**: the bike-share stations of `gbfs`
  (`Carrera 9 entre Calle 82 y Calle 84A`, 257 lines) and Terpel's
  corners (`CR 4 CL 13 ESQ`).
- **A cross street with its type**: `CL 73 DG 20 20`, `Calle 22 cra 18
  esq`, `Carrera 59 Calle 40-51`.
- **Sides written as one letter apart**: `Carrera 6 N, 17-04`, `AV 6N
  N 37 A 12`, where `N` may be *norte* or the sign.
- **Rural addresses**: `Vía al Mar Cartagena-Barranquilla, Km. 82`,
  `Vereda Limoncito`, `Lote denominado La Camera`.

## Latvia

### The format

AllThePlaces gave 2,801 one-line addresses in Latvia in run
2026-12-26-13-32-33. On `main`, 61.0% of them split fully, 23.8% only
partly, and 15.2% into no address at all. OSM Latvia names streets as
the state address register (VZD's *Valsts adrešu reģistrs*) does, with
the type at the end and first names in full: `Krišjāņa Barona iela`,
`Brīvības gatve`, `Andreja Saharova iela`; a building of a house
(*korpuss*) is `31 k-3` in `addr:housenumber`. Sorted by why:

- **The municipality and parish after the town**, as Latvijas Pasts
  and its letter boxes write them, abbreviated and in the genitive:
  `Ceriņu iela 3, Jumprava, Jumpravas pag., Ogres nov., LV-5022`,
  where the units are `Jumpravas pagasts` and `Ogres novads`. Virši
  writes them in English: `Rīgas street 2, Valle, Valles parish,
  Bauskas district`. 700 lines have `nov.` or `pag.`, 31 `parish` or
  `district`.
- **Riga's districts**, which OSM has no boundaries for: `Gaiļezera
  iela 8, Vidzemes priekšpilsēta, Rīga`, `Kurzemes rajons`. 27 lines.
- **A street without its type**, as in `Maskavas 240`, `Rigas 107`,
  `Piebalgas 99A`, or with an English type: `Stacijas Street 13B`,
  `DURBES STR 10`, `Lielirbes st.29`, `Brivibas av. 372`, mostly
  Virši, Maes DKV, Shimano and fashion brands.
- **A first name as a short form**, as `Kr. Barona iela 4` for
  `Krišjāņa Barona iela`, `A. Saharova iela` or `K. Ulmana Ave`, or
  left out, as `Saharova iela 23a`, `Barona 97`. OSM Ainaži has
  `Valdemāra iela` where Swedbank writes `Kr. Valdemāra iela 36`.
- **A house name in quotes**, as rural addresses have no street:
  `"Mazie Melderi", Valle, Valles pag., Bauskas nov., LV-5106`. OSM
  has 226,000 such addresses in Latvia, with `addr:housename`, the
  village in `addr:city`, the parish in `addr:subdistrict` and the
  municipality in `addr:district`. 107 lines.
- **Russian**: Fix Price writes its Latvian shops in Cyrillic, as
  `г.Рига, ул.Стурманю, д.25-2`. 20 lines.

### The rule

In `latvian.rs` and `conflate`:

- In Latvia (by `addr:country`, or else by location), a street that
  isn't found as written is compared with the nearby OSM streets by
  [same_latvian_street]: the type may be left out, in English
  (`street`, `str`, `st`, `avenue`, `av`, `highway`, ...) or
  abbreviated, and must then fit the Latvian type of the OSM name; a
  first name may be a short form of OSM's (`Kr.` for `Krišjāņa`), or
  left out in OSM if it is a short form; and the last word of the name
  must be the same, in full. Only if just one street nearby fits.
  Then, if none does, OSM's name may have up to two first names more
  (`Barona` for `Krišjāņa Barona iela`), so that `Lāčplēša 5` is
  `Lāčplēša iela` and not also `Mazā Lāčplēša iela`.

In `unparsed.rs`, everywhere:

- `nov.` and `pag.`, `parish` and `district` after a name count as
  understood if that name with `novads` or `pagasts` is a place
  nearby: `Ogres nov.` with `Ogres novads`. `nov`, `novads`, `pag` and
  `pagasts` also count after a known place, for names that are their
  own genitive, as `Jēkabpils nov.`.
- Riga's six districts, in Latvian or as Virši's `Vidzeme Suburb`,
  count as understood.

### How we measured

Pipeline runs of `main` (a48268f) and of the change, on the Geofabrik
extract of Latvia of 31 December 2026 and the AllThePlaces features of
run 2026-12-26-13-32-33 in a box around Latvia. Rows count for Latvia
by their `addr:country`, or else by `address.context`. Each row whose
address changed was compared with the OSM feature it matched, where
that feature has an `addr:street`. Scripts: `address-latvia/` in the
project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 2,801 | 2,801 |
| parsed fully | 61.0% | 87.0% |
| parsed partly | 23.8% | 2.6% |
| not parsed | 15.2% | 10.4% |

No address that was found on `main` is lost or changed. 130 addresses
are new; of the 91 whose matched OSM feature has an `addr:street`, 90
have OSM's street and 78 its house number. The one other street is
Europcar's `KRISJANA VALDEMARA 8`, matched to a building on `Torņa
iela`. Of the 13 numbers that differ, 11 differ only in the case of
the letter (`11a` for OSM's `11A`) or a space before it (`1 A`); one
is OSM's `145 k-1` for the written `145/1`.

A letter after a space or in lower case (`Cukura 1 A`, `Brīvības
146c`) is now joined to the number in upper case, as `1A` and `146C`,
as the address register and OSM Latvia write it
([#1458](https://github.com/brawer/osmdiffs/issues/1458)). This takes
care of the 11 numbers above that differ only so from OSM's.

### Not yet handled

- **House names in quotes**, the largest group left: we don't write
  `addr:housename` yet.
- **Russian lines** from Fix Price, which would need OSM's Latvian
  names transliterated.
- **A house number and building with a slash**, as `Kr. Valdemāra
  iela 145/1`, where OSM has `145 k-1`.
- **Floors** as `1.stāvs` (*stāvs*, floor), and shopping centres after
  the street, as `KC Kauguri`, `T/C Apelsīns`, stay unparsed.

## China

### The format

AllThePlaces gave 29,700 one-line addresses in mainland China in run
2026-12-26-13-32-33. On `main`, 1.7% of them split fully, 0.8% only
partly, and 97.5% into no address at all. Hong Kong, Macau and Taiwan
don't count here. OSM China has about 186,000 house numbers; most are
plain numbers (`496`), 8,000 are written with `号` (`496号`). Streets
are in Chinese, with `name:en` on about a third of the named roads
(`华北路`, `Huabei Road`). OSM's addresses tag the province, the
prefecture-level city and the district in `addr:province`,
`addr:city` and `addr:district`, and Shanghai's lanes go into the
street, as Taiwan's do (`沪南路2727弄`). Sorted by why the lines
didn't split:

- **Chinese order**, as in Taiwan but in simplified characters and
  with a province in front: `浙江省杭州市拱墅区莫干山路813号大悦城5F`,
  `湖南省长沙市浏阳市西北环线磊石路29号`. Nothing read these outside
  Taiwan. About 20,000 lines, mostly `starbucks_cn`, `skechers`,
  `nike` and `shell`.
- **The wrong line**: `starbucks_cn` gives only the province and city
  in `addr:street_address` (`浙江省宁波市`), and the whole address in
  `addr:full`, which starts with them again: `浙江省宁波市,
  浙江省宁波市高新区梅墟路496号1-257、1-258商铺, 宁波市, 315000`. 8,470
  lines.
- **`No.` before the number**, as hotels write addresses in English:
  `No.379 Huabei Road, Shahekou District`, `No. 245, Zhongzhouzhong
  Road`, `Jingyuan road no.15`. About 3,600 lines, mostly IHG, Marriott,
  Hilton, Accor and Wyndham. `379 Huabei Road` did split.
- **Provinces that OSM doesn't confirm**: in the extract we used, the
  boundaries of Jiangsu and Shandong don't come out as areas, so
  `江苏省` in `江苏省如皋市中山路418号` wasn't understood.
- **What follows the number**: malls, floors, shop units and counters,
  as `大悦城5F`, `万达广场一层1078号铺位`, `耐克专柜`, and, in
  `skechers`, the same address again in English.

### The rule

In `taiwanese.rs` and `conflate`:

- In mainland China (by `addr:country`, or else by location), a line
  in Chinese order is read as in Taiwan ([Streets::lookup_taiwanese]):
  the street before the house number must be one that OSM has nearby,
  and becomes `addr:street` as OSM spells it, with `addr:housenumber`
  without `号` and `addr:floor` right after the number. A street may
  also start after a province (`省`), an autonomous prefecture (`州`),
  a banner (`旗`) or a subdistrict (`街道`); a floor may also be
  written with `层` (`1层`, `一层`).
- The province (`admin_level=4`), the prefecture-level city (5) and
  the district or county (6) that the feature lies in count as
  understood if the line names them, and go to `addr:province`,
  `addr:city` and `addr:district` as OSM names the units, unless ATP
  gives those tags itself. A name that ends with `省` or `自治区` right
  before the first of them counts as understood too, without a tag.
- A first part that the line repeats after a comma, as the
  `浙江省宁波市` of `starbucks_cn`, counts as understood.
- An English line in mainland China with `No.` before a number is read
  as that number and the street next to it (`numbered_english_streets`),
  if OSM has the street nearby, usually by its `name:en`;
  `addr:street` is then OSM's `name` (`华北路`).

In `mod.rs`, everywhere:

- A Chinese `addr:street_address` without a digit gives way to an
  `addr:full` that holds it and more, with a digit.
- A floor that the lookup found stops the later search for floors in
  the rest of the line, so that a second one isn't added as a second
  `addr:floor` (`珞喻路6号5F … 5楼`).

### How we measured

Pipeline runs of `main` (b80d5b5) and of the change, on the geo2day
extract of China of 1 January 2027 (which also holds Hong Kong and
Macau, and strips of neighbouring countries) and the AllThePlaces
features of run 2026-12-26-13-32-33 in a box around China, without
those whose `addr:country` is another country. Rows count for mainland
China by their `addr:country`, or else by `address.context`. Each row
whose address changed was compared with the OSM feature it matched,
where that feature has an `addr:street`. Scripts: `address-china/` in
the project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 29,700 | 29,700 |
| parsed fully | 1.7% | 7.5% |
| parsed partly | 0.8% | 27.2% |
| not parsed | 97.5% | 65.3% |

Of the lines in Chinese script, 8,846 of 19,990 now give an address;
3,097 more are in Chinese order, but name no street that OSM has
nearby. 932 English lines are found by their `No.`.

No address that was found on `main` is lost. About 4,200 addresses are
new; of the 232 whose matched OSM feature has an `addr:street`, 195
have OSM's street, and 11 more the same street as OSM's address writes
it in English or pinyin (`East Nanjing Road` for `南京东路`). The other
26 are mostly shops in malls, matched to a mall that OSM maps on
another street, and three where OSM's street is tagged differently
(`黄兴路中路`, `张杨路` with `2389弄4号` as the number).

### Not yet handled

- **What follows the number**, the reason most lines parse only
  partly: malls, shop units (`1-257商铺`, `101室`), counters
  (`耐克专柜`), floors after a mall's name (`万达广场一层`), and the
  English copy of the address after the Chinese one.
- **Lines without a number**, as `鹤壁市淇滨区鹤煤大道爱之城耐克专柜`, and
  street corners (`永庆路与永敏路十字西北角`).
- **Development zones** (`经济技术开发区`, `高新区`, `工业园区`), which
  aren't admin units in OSM.
- **English lines without `No.`** whose street OSM doesn't have in
  English, or spells otherwise (`Zhongzhouzhong Road` for OSM's
  `Zhongzhou Middle Road`).
- **Hong Kong and Macau**, where OSM's streets are bilingual
  (`彌敦道 Nathan Road`).

## Nigeria and Ghana

### The format

AllThePlaces gave 1,097 one-line addresses in Ghana and 904 in
Nigeria in run 2026-12-26-13-32-33. On `main`, 17 of the Ghanaian
(1.5%) and 68 of the Nigerian (7.5%) gave an address. Like Indian
lines, most name a road without a house number, among landmarks,
localities and the town, and the general rules want a number next to
the street:

```
Spintex Road, Accra, Ghana
Along Oron Road, Opposite Water Board, IFA ATAI, UYO L.G.A.
11B Kachia Road Opposite Deeper Life Church, Kaduna State
53 Ojo Street Off Uwasota Road, Benin City, Edo State
Graphic Road PO Box KN 501, Kaneshie
Plot 206 Bende Street, Port Harcourt, Rivers State
Opposite Abidjan Hotel, DICHEMSO
Tema, Community 12
```

Shell, TotalEnergies and MoneyGram give most Ghanaian lines, and the
Church of Jesus Christ of Latter-day Saints most Nigerian ones. Shell
in Ghana mostly gives the town alone (`Obuasi`), which is no address.

- **Landmarks come inside a part**, not only as a part of their own:
  a street then `Opposite`, `Off`, `By`, `Beside`, `After` or `Btw`
  (*between*) something else. `Off X Road` at the start names the
  road that the place's street leaves, not its own.
- **`Along` and `On the`** in front of a road say the place is on it.
- **Plot numbers**, as `Plot 388 Constitution Avenue`, are mostly no
  house numbers in OSM: 106 of OSM Nigeria's 8,451 house numbers are
  written `Plot 903` and the like.
- **Post office boxes** follow the street without a comma: `Graphic
  Road PO Box KN 501`, `Nwaniba Road PMB 1200`.
- **States, LGAs and regions** end most Nigerian and many Ghanaian
  lines: `Lagos State`, `Udu LGA`, `Obingwa L.G.A.`, `Ashanti Region`,
  `Atiwa District`.
- **Localities without a street**: `Dzorwulu`, `Airport City, Accra`,
  `Tema, Community 12`. OSM Ghana has 32,652 addresses with
  `addr:suburb` (of 53,662 with an address key); OSM Nigeria only 12
  of 22,136, and 181 with `addr:place`.
- Ghana's digital addresses (GhanaPostGPS, `GA-037-5792`) and plus
  codes (`MQ67+R5C`). OSM Ghana has 971 `addr:ghanapostgps`, and some
  in `addr:housenumber` or `addr:postcode`.

### The rule

India's rules (see "India" above) now take Nigeria and Ghana too, in a
style of their own (`Style::WestAfrican` in
`src/matchers/address/indian.rs`), by `addr:country`, or else by
location:

- **Street words** are `Road`, `Rd`, `Street`, `St`, `Str`,
  `Avenue`, `Ave`, `Av`, `Way`, `Close`, `Cl`, `Crescent`, `Cres`,
  `Lane`, `Ln`, `Link`, `Loop`, `Boulevard`, `Blvd`, `Bypass`,
  `Highway`, `Hwy` and `Expressway`; not India's `Main` and `Cross`,
  nor `Estate`, `Junction` or `Roundabout`.
- **Landmark words** are India's and `By`, `After`, `Before`, `Btw`,
  `Between`, `Inside`, `Within` and `Close to`. A part that starts with
  one is skipped, as in India; a part is also cut where one follows
  the street, or `Along`, or a post office box (`PO Box`, `P.O. Box`,
  `P. O. Box`, `PMB`): `Kachia Road` for `Kachia Road Opposite Deeper
  Life Church`.
- `Along`, `Alongside` and `On the` in front of the street are left
  out.
- `Plot 206` in front of the street is left out, and is no house
  number.
- A house number comes with the street as in India (`No. 1`, `#5`,
  `56,`).
- Localities, as in India: a part that is the one suburb, quarter or
  neighbourhood of its name nearby goes into `addr:suburb`, with a
  street or without; a village or hamlet within about 2 km, into
  `addr:place`, if the line has no street.

In `unparsed.rs`, everywhere: `State`, `LGA` (`L.G.A.`), `Region`,
`District` and `Municipal District` after a place count as
understood.

### How we measured

Pipeline runs of `main` (b80d5b5) and of the change, on the
openstreetmap.fr extracts of Nigeria and Ghana of 1 January 2027 and
the AllThePlaces features of run 2026-12-26-13-32-33 in a box around
each country. Rows count for a country by their `addr:country`, or
else by `address.context`. Each new street was compared with the
OSM road of that name, by the distance from the feature to the
road's nearest sampled node, and with the matched OSM feature where
that has `addr:street`. Scripts: `address-ng-gh/` in the project
files.

### Results

| | GH main | GH change | NG main | NG change |
|---|---:|---:|---:|---:|
| one-line addresses | 1,097 | 1,097 | 904 | 904 |
| with an address | 17 (1.5%) | 251 (22.9%) | 68 (7.5%) | 188 (20.8%) |
| parsed fully | 1.3% | 14.0% | 4.9% | 7.2% |
| parsed partly | 0.3% | 8.8% | 2.7% | 13.6% |
| not parsed | 98.5% | 77.1% | 92.5% | 79.2% |
| with `addr:street` | 17 | 165 | 68 | 155 |
| with `addr:housenumber` | 17 | 24 | 62 | 76 |
| `addr:suburb` | – | 78 | – | 18 |
| `addr:place` | – | 25 | – | 17 |

No address that was found on `main` is lost or changed; 354 are new.
Of the new streets that are a road's name in OSM, 99 of 121 in Ghana
and 43 of 58 in Nigeria lie within 300 m of the feature, and all but
9 within 1 km; those 9 are long roads (`Nsawam Road`, `Oron Road`).
Only 13 of the matched OSM features have an `addr:street`; 10 of them
agree. Checked by hand, the localities name a part of the line's town
(`Osu`, `Adabraka`, `Community 12` in Tema, `Jibowu` in Yaba); a few
name the town itself where OSM has it as a suburb (`Takoradi`), or a
village with another name (`Tantum` for `Otuam`).

### Not yet handled

- **Town only**, as Shell Ghana gives it (`Obuasi`, `Tarkwa`).
- **Roads that OSM doesn't have by that name**, mostly roads between
  two towns: `Kumasi - Ejisu Road`, `Techiman-Tamale Rd` in Kintampo,
  where OSM has only a `ref`.
- **Plot numbers as house numbers.** Some OSM addresses in Abuja and
  Lagos have the plot (`Plot 502`, `1292` on `Akin Adesola Street`),
  most don't.
- **Ghana's digital addresses and plus codes**, which could go to
  `addr:ghanapostgps`, or be dropped as understood.
- **Landmarks and malls** (`Jabi Lake Mall`, `Tetteh Quarshie
  Interchange`, `By Union Bank Junction`) stay unparsed, as in India.

## Italy

### The format

AllThePlaces gave 105,295 one-line addresses in Italy in run
2026-12-26-13-32-33 (rows of `conflated.parquet` whose
`address.context` is Italy). On `main`, 53.9% of them got a street and
48.5% a house number. Italian addresses are regular, type first:
`Via Roma, 102`, `PIAZZA DELLA VITTORIA, 83/A`, `C.so Garibaldi 68`.
OSM Italy names streets as their signs do, with first names and
titles in full: `Via Giuseppe Garibaldi`, `Via Camillo Benso Conte di
Cavour`, `Via Papa Giovanni XXIII`, `Via Don Giovanni Minzoni`. We
compared each line whose street wasn't found with the names of OSM's
roads and addresses within about 1 km, and sorted the misses:

- **First names and titles left out**, as people say the name:
  `VIA GARIBALDI, 193` for `Via Giuseppe Garibaldi`, `Via Crispi, 43`
  for `Via Francesco Crispi`, `VIA GIOVANNI XXIII` for `Via Papa
  Giovanni XXIII`, `VIA D. ROOSEVELT` for `Via Franklin Delano
  Roosevelt`. 9,300 of the 24,000 split lines whose street wasn't
  found have a street nearby that OSM names so.
- **First names that OSM leaves out**, or a name surname first, as
  banks write some: `VIA ALCESTE COLITTA` for `Via Colitta`, `VIA
  LOMBROSO CESARE` for `Via Cesare Lombroso`. 3,000 and 200.
- **Articles and prepositions left out or added**: `Viale Resistenza`
  for `Viale della Resistenza`, `Piazza Mercato` for `Piazza del
  Mercato`, `Via di Prato` for `Via Prato`. Part of 2,700 lines that
  share words with a street nearby; the others mostly give another
  type (`Viale Stazione` for `Via Stazione`), which we leave alone.
- **The street without a house number**: `Via dei Musicisti`,
  `PIAZZA DUOMO`, `Loc. Pancole`, `Via delle Serre, Centro Commerciale
  Le Vele`, from `piattaforma_unica_nazionale_it`, `chargepoint`,
  `maes_dkv`, `ip_it_sm` and `q8_italia`. About 10,000 of the 19,800
  lines that didn't split start with a street type and have no digit.
- **The town after the number**, as Monte dei Paschi (`mps_it`)
  writes it: `Via Ginori 77 Roma`, `Viale Margherita 30/32 Laureana Di
  Borrello`. 1,300 lines.

### The rule

In `italian.rs` and `conflate`, in Italy, San Marino and the Vatican
(by `addr:country`, or else by location):

- A street that isn't found as written is compared with the nearby
  OSM streets by [same_italian_street], after
  [Streets::find_shortened_street] has had its go (so `VIA ANT.
  CONSOLARE CAMPANA` stays `Via Antica Consolare Campana`). Both must
  start with the same type, which may be a short form (`P.zza`,
  `V.le`, `C.so`, `C.da`, `Loc.`, `Fraz.`). Articles and prepositions
  (`di`, `della`, `dei`, `d'`, ...) don't count, nor does `S.` against
  `San`, `Santo` or `Santa`. OSM's name may have up to three first
  names or titles more, anywhere before the last word, which must be
  the same; the line may give them as initials. The words left out
  must not be ones that make another street of it: `Nuova`, `Vecchia`,
  `Porta`, `Ponte`, `San`, `Madonna`, `Provinciale`, a street type,
  `e` (two streets, as in `Via Milano e Don Antonio Villoresi`) or a
  word with a digit. Only if just one street nearby fits.
- Then, if none does, the line's name may have up to three first names
  more than OSM's (`VIA ALCESTE COLITTA` for `Via Colitta`), give a
  name of two words surname first, or have no type at all. Not if the
  line gives an initial (`VIA G. GARIBALDI`), which names a first name
  that OSM should have too.
- A line that doesn't split, or whose street isn't found, is tried as
  a street and house number with more text after them and no comma
  between ([italian_street_number_head]), the street starting with a
  type; the text after stays unparsed. Else, if the line has no digit
  up to its first comma and starts there with a street type and a
  name, of two to seven words and without `angolo`, `c/o`, ` - ` or a
  slash, as a street alone ([italian_street_without_number]): the
  address gets `addr:street` and no house number.

### How we measured

Pipeline runs of `main` (344f8eb) and of the change, on the
openstreetmap.fr extract of Italy of 1 January 2027 (Geofabrik was not
reachable from our sandbox) and the AllThePlaces features of run
2026-12-26-13-32-33 in a box around Italy. Rows count for Italy by
`address.context`. Each row whose address changed was compared with
the OSM feature it matched, where that feature has an `addr:street`.
Scripts: `address-italy/` in the project files.

### Results

| | main | change |
|---|---:|---:|
| one-line addresses | 105,295 | 105,295 |
| with a street | 53.9% | 72.0% |
| with a house number | 48.5% | 58.8% |
| parsed fully | 50.2% | 65.4% |
| parsed partly | 3.7% | 6.6% |
| not parsed | 46.1% | 28.0% |

`conflate.address: street lookups` counts 11,340 streets found by
[same_italian_street], 7,730 streets without a house number, and
2,024 streets and numbers with the town after them. No address that
`main` found is lost or changed; 19,023 are new. Where the matched
OSM feature has an `addr:street`, it agrees with ours:

| rule | new | matched OSM has a street | the same |
|---|---:|---:|---:|
| first names, titles, particles | 9,642 | 2,088 | 1,840 (88%) |
| street without a house number | 8,103 | 1,526 | 1,267 (83%) |
| town after the number | 1,278 | 264 | 224 (85%) |

Most of the others are a shop matched to the building next door, on
another street. A few are wrong: `VIA SAN LORENZO 60` became `Via dei
Casali di San Lorenzo`, because `Casali` passes for a first name.

### Not yet handled

- **Another type**: `Viale Stazione` where OSM has `Via Stazione`,
  `Corso XXV Aprile` for `Via XXV Aprile`, 2,700 lines together with
  other near misses. The type often names another street nearby.
- **No type**: `Nocchieto`, `Libica, 19`, `DELLA REPUBBLICA`, and
  places that are a frazione without a street.
- **Corners and malls before the street**: `VIA BROSETA, 64/B ANG. VIA
  ZENDRINI`, `c/o C.C. I Gigli - Via S. Quirico 165`.
- **Roads by their number alone**, without a kilometre: `S.S. 64
  Porrettana`, `SP 66 Via Modena 24`.
- **Lines whose street is too far** from the ATP point for the
  lookup: 1,460 lines have a street of that very name within about
  1 km, but not near enough.
