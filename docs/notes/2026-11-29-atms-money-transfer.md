# ATMs and money transfer agents

## Background

OSMDiffs compares [AllThePlaces](https://www.alltheplaces.xyz/) (ATP), which scrapes store locators of chains, banks
and other businesses, with OpenStreetMap (OSM). For each ATP feature, the `conflate` step looks for the OSM feature it
describes. Each feature gets a row in `conflated.parquet` with a relation:

- `same`: OSM has the feature.
- `missing_in_osm`: OSM lacks the feature.
- `located_in`: the feature is inside another OSM feature, its *host*.

OSM features that ATP should list but no longer does become `deletion_candidate` rows. From these rows, the edits step
writes `edits.parquet`: suggested changes for mappers, either a *modify* of an OSM feature or a *create* of a new one.

Until now, ATP's ATMs (`amenity=atm`) and money transfer agents (`amenity=money_transfer`, such as Western Union or
MoneyGram counters in stores) were dropped on import, since no matcher handled them. In the 2026-11-14 ATP run, the
countries of our eval regions alone have 312,155 ATMs and 56,712 agents. This change matches them, following the plan
in [#1046](https://github.com/brawer/osmdiffs/issues/1046) (milestone 8 of the
[edits plan](2026-11-23-edits-parquet.md#services-offered-by-a-host)) and
[#991](https://github.com/brawer/osmdiffs/issues/991). The rules follow those for postal partners
([2026-11-22](2026-11-22-post-partners.md)), which are services inside a store too.

## How OSM maps them

**ATMs.** An ATM is either a node of its own, `amenity=atm`, often with `brand`, `operator` or `network`, or the tag
`atm=yes` on the bank or store that has one. `atm=no` says there is none. `atm=separate` says the ATM is mapped as its
own node (rare: 2 in Berlin). The `atm:*` keys that some mappers use (`atm:operator`, `atm:network`) have no
documented meaning. A follow-up suggests them anyway, for stores that host another bank's ATM; see
[2026-11-29-atm-operator.md](2026-11-29-atm-operator.md).

**Money transfer.** A dedicated agent is `amenity=money_transfer`. A store that offers the service gets
`money_transfer=*` with the network, in lower case with underscores, and several networks separated by `;`: for
example `money_transfer=western_union` or `money_transfer=moneygram;western_union`.

OSM's coverage in three eval regions:

| | Berlin | Japan | Thailand |
|---|---:|---:|---:|
| `amenity=atm` | 1,055 | 6,178 | 3,361 |
| `atm=yes` on another feature | 289 (228 banks, 10 convenience stores) | 9,067 (4,501 banks, 3,978 convenience stores, 363 post offices) | 1,438 (1,386 banks) |
| `atm=no` | 42 | 418 | 27 |
| `amenity=money_transfer` | 8 | 7 | 11 |
| `money_transfer=*` on a store | 2 | 0 | 0 |

## What ATP gives

The largest ATM and agent spiders in the eval countries (ATP of 2026-11-14 filtered by `addr:country`):

| country | ATMs | agents |
|---|---|---|
| Germany | 20,639: `sparkasse_de` 11,141, `volksbank_raiffeisenbank_de` 8,640, `deutsche_bank_de` 423, `commerzbank_de` 395 | 1,163 `moneygram` |
| US | 160,175: `citi` 58,637, `bmo_us` 44,222, `allpoint` 31,804, and 7,938 bitcoin ATMs | 43,828 `western_union` |
| Japan | 59,880: `seven_bank_jp` 26,876, `enet_jp` 11,608, `aeon_bank_jp` 8,560, `takarakuji_jp` 7,607 | 8 |
| India | 53,638: `hdfc_bank_in` 16,206, `bank_of_baroda_in` 11,033, `icici_bank_in` 9,077 | 9,990 `moneygram` |
| Thailand | 11,213: `kasikorn_bank_th` 9,426, `ttbbank_th` 1,787 | 0 |
| Brazil | 6,530: `banco_do_brasil_br` 4,220, `bradesco_br` 2,310 | 440 `moneygram` |
| Kenya, UAE, Switzerland | 36, 44, 0 | 1,027, 199, 57 `moneygram` |

The spiders say where an ATM or agent is in several ways:

- `located_in` and `located_in:wikidata`, as in `allpoint` (`Walgreens`), `citi` (`CVS Pharmacy`) and
  `kasikorn_bank_th` (`7-Eleven`).
- The host's name as the agent's `name`, as in `western_union` (`WALGREENS #5024`, `STOP & SHOP #402`).
- The host's name in `branch`. `seven_bank_jp` uses `セブン-イレブン　府中白糸台店`. `enet_jp` uses
  `ファミリーマート東温志津川`. `aeon_bank_jp` uses the part after the last `<br>` in
  `イオン銀行 イオンのほけん相談<br>マックスバリュ大村諏訪店`. `moneygram` uses the part before ` - ` in
  `FORTUNA-LEBENSMITTEL - WEIMAR`.
- Nothing at all, for ATMs at a bank of the same brand (`sparkasse_de`, `banco_do_brasil_br`, `icici_bank_in`).

## The rules

A new matcher, `matchers::host_service`, takes ATP features that are `amenity=atm` or `amenity=money_transfer` and
nothing else. A bank with `atm=yes` in ATP is still the bank, and a fuel station with `atm=yes` is still the fuel
station.

- **The brand must agree.** Two ATMs or agents may be of one network if they share a Wikidata ID, or a distinctive
  word, of their `brand`, `operator`, `network` or `money_transfer`. They may also be of one network if one side has
  nothing to compare. Words such as `bank`, `atm`, `geldautomat`, `cash` and `services`, and legal forms such as
  `GmbH` or `eG`, don't count. On the OSM side, if nothing else is known, `name` counts too. So `Berliner Sparkasse`
  agrees with Sparkasse, but an OSM ATM of Japan Post doesn't agree with a Seven Bank ATM.
- **`same`, rule `atm`:** an OSM `amenity=atm` of the brand, within 30 m.
- **`same`, rule `money_transfer`:** an OSM `amenity=money_transfer` of the network, or an OSM feature whose
  `money_transfer` names it, within 100 m. Agent positions are often geocoded from the address, and are farther off
  ([alltheplaces#6818](https://github.com/alltheplaces/alltheplaces/issues/6818)).
- **`located_in`, rule `service`:** otherwise, the host that ATP names, within 100 m. It is found as for postal
  partners: by `located_in:wikidata` against OSM `brand:wikidata`, or by name.
  - For Japanese, Chinese or Thai names, where the brand runs into the branch without a space, it is enough that the
    OSM `brand` or `name` starts the host's name, as `ファミリーマート` does `ファミリーマート東温志津川`.
  - If OSM has a `branch`, it must agree: `福生志茂` agrees with `セブン-イレブン 福生志茂店`, but `府中駅前店` doesn't.
    The comparison ignores width, so `４丁目` matches `4丁目`. It also treats kanji digits as digits, so `一丁目`
    matches `1丁目`, treats `ヶ` as `ケ`, and drops a final `店`.
  - A mall is never a host: `atm=yes` on a whole mall says nothing about where the ATM is. Neither is a vacant shop,
    an OSM ATM, a parking lot or another of the `NOT_HOST_CATEGORIES`.
- **`located_in`, rule `atm_bank`:** otherwise, for an ATM, the nearest OSM `amenity=bank` within 50 m that shares a
  Wikidata ID or brand word with the ATM.
- **Already mapped nearby.** An ATM gets no host if OSM has an `amenity=atm` of its brand, or one without a brand,
  within 50 m, just beyond the 30 m of `same`. OSM maps it already, and `atm=yes` on the store next to it would map it
  twice. This held back 541 rows in Japan, 182 in Thailand, 31 in Karnataka, 29 in Berlin and 23 in Massachusetts.
- **No `missing_in_osm`.** An ATM or agent without a match or host gets no row: OSM maps most ATMs as a tag on their
  host, if at all, so it isn't missing. ATM nodes for these are left for later.
- **Coverage and deletion.** An OSM ATM is never a deletion candidate.
  - ATMs don't count for local coverage, since they say nothing about whether the bank's branches are mapped. In the
    first run, they did, and Commerzbank's ATMs in its banks made eight other Commerzbank banks in Berlin deletion
    candidates.
  - Agents do count for coverage.
  - A store or fuel station that hosts a service is no deletion candidate, like a postal partner's host. Western Union
    still lists an agent there, so the store exists.
  - A bank that hosts an ATM of its own brand stays a deletion candidate if the bank's spider no longer lists it.
    Banks close and leave the ATM behind. In Massachusetts, 26 Bank of America banks were of this kind, with ATP
    ATMs named `Walk-Up ATM | Gloucester Harbor Remote` or `Drive-Thru ATM | Wakefield` at 0–13 m. Retagging such a
    bank as an ATM is [#1082](https://github.com/brawer/osmdiffs/issues/1082). Until then, such a bank gets no
    edits.
- **Exclusive.** Two ATMs of one spider don't take the same OSM ATM.
- **Not in the contact tables.** As for postal partners, an ATM's or agent's phone and website don't go into the
  nondescript contacts nor the brand domains: an agent often has its host's phone, and an ATM its bank's. Because of
  this, 201 creates in Massachusetts now get a phone. Albertsons and Walgreens phones were nondescript before,
  because the Western Union agents in those stores shared them.
- **Not similar.** An OSM ATM doesn't count as a `similar_osm` feature for a bank. In the first run, Sparkasse ATMs
  held back the creates of Sparkasse offices next to them.
- **Left out on import:**
  - The 7,607 `takarakuji_jp` "ATMs", which are lottery booths (OSM `shop=lottery`;
    [alltheplaces#20893](https://github.com/alltheplaces/alltheplaces/issues/20893)).
  - Bitcoin ATMs, which have `currency:XBT=yes` or another cryptocurrency. They take cash for coins and pay none
    out, so `atm=yes` on their host would mislead. A cash ATM never matches an OSM bitcoin ATM either. Since
    [2026-11-30](2026-11-30-bitcoin-atms.md), those with `currency:XBT=yes` match OSM bitcoin ATMs.

### Edits

The edits only add the service's tag to the host, never a create and never the host's other tags.

- **ATM:** `atm=yes`, if the host has no `atm` tag. A host with `atm=no` or `atm=separate` keeps it, since OSM may know
  better. An ATM that is `same` as an OSM `amenity=atm` gets the ordinary edits of a business on that node, mostly its
  `website`.
- **Agent:** `money_transfer=western_union` or `moneygram`. The value is taken from the ATP `money_transfer` tag,
  normalized, or else from a table by `brand:wikidata`, since `moneygram` gives no tag. If the host lists other
  networks, the value is appended, as in `western_union;moneygram`. A host with `money_transfer=yes` or `no` keeps it.
- **No opening hours, phones or websites** from an ATM or agent, either for its host or for an OSM ATM it is `same` as.
  ATP's ATM hours are often the bank lobby's or a 24/7 placeholder, and MoneyGram's are broken
  ([alltheplaces#20892](https://github.com/alltheplaces/alltheplaces/issues/20892)). Services
  also stay out of the spider statistics for opening hours, so their 24/7 values don't make a bank spider's real hours
  look like placeholders. The first run lost the hours of 391 Deutsche Bank creates in Berlin this way.
- The edits of several services on one host are merged with its other edits, so a kiosk that hosts a DHL counter and a
  MoneyGram agent gets both, in one edit.

## Results in the eval regions

These numbers compare ATP of 2026-11-14 filtered by `addr:country`, against the OSM extracts of the
[eval regions](2026-11-06-eval-regions.md). Each region got a full run with main at 424241e and with this
change. Switzerland, Kenya and the UAE ran before the last fixes (vacant shops, OSM ATMs within 50 m, Japanese
branches, bitcoin ATMs), none of which touch their agents.

| region | ATM `same` | ATM `located_in` (service + bank) | agent `same` | agent `located_in` | `atm=yes` edits | `money_transfer` edits | deletion candidates |
|---|---:|---:|---:|---:|---:|---:|---:|
| Japan | 2,034 | 28,241 + 608 | 0 | 0 | 25,120 | 0 | 10,782 → 10,625 |
| US: Massachusetts | 111 | 2,115 + 110 | 3 | 447 | 842 | 445 | 884 → 848 |
| Thailand | 374 | 1,059 + 547 | 0 | 0 | 989 | 0 | 1,579 → 1,519 |
| Brazil: Sudeste | 6 | 50 + 1,053 | 1 | 3 | 550 | 3 | 1,451 |
| India: Karnataka | 66 | 0 + 195 | 0 | 1 | 77 | 1 | 261 |
| Germany: Berlin | 99 | 0 + 123 | 3 | 22 | 12 | 22 | 379 |
| Kenya | 1 | 0 | 3 | 63 | 0 | 62 | 90 |
| UAE | 1 | 0 | 0 | 4 | 0 | 4 | 92 |
| Switzerland | 0 | 0 | 1 | 10 | 0 | 10 | 2,502 |

**No other row changed.** In every region, the rows of all other ATP features are the same as on main: same
relation and same OSM feature. The edits for them differ in three ways only:

- Edits are merged with service tags.
- Some creates gained a phone that was nondescript before.
- In Massachusetts, 4 creates of 7-Eleven shops outside the region are gone, while their fuel stations are still
  created. I didn't find the cause.

ATP covers whole countries while Berlin, Massachusetts, Brazil Sudeste and Karnataka are extracts, so most of a
country's ATMs lie outside them.

- **Japan.** The convenience store ATMs make up most of the change:
  - Seven Bank: 16,912 `located_in` a store, mostly 7-Elevens, plus supermarkets such as York-Benimaru and Yaoko.
  - E-net: 7,713, mostly in FamilyMarts, plus Life supermarkets and Daily Yamazaki stores.
  - Aeon Bank: 3,616 in a Ministop, Aeon, MaxValu, My Basket or Maruetsu store, plus 412 in an Aeon Bank branch.

  The edits add `atm=yes` to 20,905 convenience stores and 3,568 supermarkets. There are also 44 hospitals, whose
  ATMs ATP names after the hospital, as in `高知医療センター`. 157 convenience stores and supermarkets are no longer
  deletion candidates, because ATP lists an ATM in them. The city banks' ATMs (`mufg_jp`, `mizuho_bank_jp`,
  `japan_post_jp`) mostly match OSM ATM nodes (788 `same`).
- **Massachusetts.** `citi`, `bmo_us`, `allpoint` and `santander_us` give the store as `located_in`: CVS,
  Walgreens, 7-Eleven, Speedway, Target, Market Basket. 1,909 of their ATMs are in such a store, and `citizens_us`
  puts 205 more in Stop & Shop, Shaw's and Cumberland Farms. Western Union names its agents after the store, as in
  `STOP & SHOP #402`. 447 agents are in a store, mostly a Walgreens, Stop & Shop, 7-Eleven, Walmart or Speedway. The
  edits add `atm=yes` to 842 stores and banks, and `money_transfer=western_union` to 445. 36 stores are no longer
  deletion candidates: 15 Walmarts and some Walgreens, Speedways and supermarkets. Western Union still lists an agent
  in each.
- **Thailand.** `kasikorn_bank_th` gives `located_in:wikidata` for ATMs in 7-Eleven, Lotus's, Big C, PTT and Bangchak
  stations. 851 of its ATMs and 208 of `ttbbank_th` are `located_in` such a store. 547 more are in a bank of their own
  brand. 60 stores and fuel stations, mostly 7-Elevens, are no longer deletion candidates, because a bank's ATM is
  listed in them.
- **Brazil, Karnataka.** Nearly all ATMs are at a branch of their bank. The edits add `atm=yes` to 550 Banco do Brasil
  and Bradesco banks and to 77 Indian banks. The other rows are more ATMs in the same bank, or banks that already
  have the tag.
- **Berlin.** Most Sparkasse and Volksbank banks already have `atm=yes`, so of the 123 ATMs in their bank only 12 add
  it. The 99 ATMs that are `same` as OSM ATMs give 90 edits, mostly a `website`, such as Sparkasse's page for each
  ATM. MoneyGram's 22 agents are `located_in` phone shops, travel agencies, grocers and an Afro shop.
- **Kenya, UAE, Switzerland.** In Kenya, 61 of the 63 MoneyGram hosts are banks, which act as MoneyGram agents
  there. In the UAE, all 4 are exchange offices. In Switzerland, the 10 are kiosks, phone shops, exchange offices and
  3 money transfer shops of another network.

## Precision

I checked samples by hand.

- **Massachusetts.** 40 of 40 random host rows are in the store that ATP names: a CVS, Walgreens, 7-Eleven, Speedway,
  Stop & Shop, Market Basket, Target or Cumberland Farms, 0–75 m away.
- **Japan.** 15 of 15 random hosts with an OSM `branch` have the branch that ATP names. Of 15 without one, all are a
  store of the right chain, 0–39 m away, and the ATM's branch name is the only check. Before OSM's `branch` had to
  agree, 814 of the 12,629 hosts with a `branch` disagreed. In a sample of 25 of these, about half were the same store
  spelled differently (`４丁目` and `四丁目`). The other half were another store of the chain nearby, such as
  `京王稲田堤駅南口店` for `川崎稲田堤店`.
- **Berlin.** 19 of 22 MoneyGram hosts are clearly right. Three have a generic name, and I couldn't tell whether they
  are the right shop: `SMART MOBILE SHOP` in an OSM `Mobile`, `HANDY REPARATUR` in `Handyreparatur`, and `MULTIMEDIA`
  in `Multimedia`.
- **Thailand, Brazil, Karnataka.** In samples of 12–15 each, all are in a store that ATP's `located_in:wikidata` names,
  or in a bank of the ATM's brand.

**Chance.** As for postal partners, I moved a sample of about 100 features per spider 2 km in a random direction. A
match or host found from there is by chance (`chance_matched` in `spider-stats.parquet`, which now counts hosts too
for these spiders):

| spider | sampled | matched by chance |
|---|---:|---:|
| `seven_bank_jp` | 106 | 0 |
| `enet_jp` | 103 | 0 |
| `aeon_bank_jp` | 103 | 2 |
| `mufg_jp`, `mizuho_bank_jp` | 185 | 7 |
| `citi`, `bmo_us`, `allpoint`, `santander_us`, `western_union` (Massachusetts) | 486 | 0 |
| `citizens_us`, `bank_of_america` | 202 | 0 |
| `kasikorn_bank_th`, `ttbbank_th` | 180 | 2 |
| `banco_do_brasil_br`, `bradesco_br` | 212 | 3 |
| `sparkasse_de`, `volksbank_raiffeisenbank_de`, `moneygram` (Berlin) | 298 | 0 |

The chance rate is 0–2%, and about 4% for the MUFG and Mizuho ATMs. It overstates the error, since at the real
position the true host usually wins. In Japan, a wrong host is still a store of the same chain nearby, which almost
always has the same ATM.

## Bugs in ATP

We filed these spider bugs upstream:

- [alltheplaces#20892](https://github.com/alltheplaces/alltheplaces/issues/20892), **`moneygram`**: 7,770 of 12,884
  features have a day at `00:00-24:00`, where the agent is most likely closed. 5,932 `branch` values are cut at 40
  characters, as in `HANDY ZENTRUM 2 - BERLIN - CASH AND DEBI`. The spider could give the host as `located_in`.
- [alltheplaces#20893](https://github.com/alltheplaces/alltheplaces/issues/20893), **`takarakuji_jp`**: 7,607 lottery
  outlets are bare `amenity=atm`.
- [alltheplaces#20894](https://github.com/alltheplaces/alltheplaces/issues/20894), **`aeon_bank_jp`**: 1,673 Mizuho
  ATMs carry the Aeon Bank brand, and 162 branches contain a `<br>`.
- [alltheplaces#20895](https://github.com/alltheplaces/alltheplaces/issues/20895), **`commerzbank_de`**: internal fields
  (`barriere_type`, `cash_register`, `vault`, `cashback`, `cashgroup`) leak into the tags. The hours cover mornings
  only: 102 of 106 close at 13 or 14.
- [alltheplaces#20896](https://github.com/alltheplaces/alltheplaces/issues/20896), **`volksbank_raiffeisenbank_de`**: a
  raw `services` object is in every feature. 12,332 of the 17,280 phones lack an area code.
- [alltheplaces#20897](https://github.com/alltheplaces/alltheplaces/issues/20897), **`kasikorn_bank_th`**: `website:th`
  holds the English page, for all 10,211 features.
- [alltheplaces#20898](https://github.com/alltheplaces/alltheplaces/issues/20898), **`western_union`**: the spider
  probably skips the last page of each search (`range(2, total_pages)`).

## What we left out

- **Creating ATM nodes.** An ATM without a match or host gets no row. With thousands of bank ATMs per country that OSM
  maps as `atm=yes` or not at all, creates would mostly duplicate that tag.
- **Closed banks** that keep their ATM: [#1082](https://github.com/brawer/osmdiffs/issues/1082).
- **Bitcoin ATMs**, left out on import (see above). OSM has no approved tagging for them. De facto, mappers use
  `amenity=atm` with `currency:XBT=yes`, which the [Cryptocurrency](https://wiki.openstreetmap.org/wiki/Key:currency:XBT)
  wiki page recommends for any place that accepts bitcoin. Nothing suggests `atm=yes` on a host. Matching them to
  such OSM nodes is [#1083](https://github.com/brawer/osmdiffs/issues/1083), done in
  [2026-11-30-bitcoin-atms.md](2026-11-30-bitcoin-atms.md).
- **`atm:*` keys** such as `atm:operator`, whose meaning isn't documented. Suggesting `atm:operator` on stores that host another bank's ATM was a follow-up: [#1085](https://github.com/brawer/osmdiffs/issues/1085), [2026-11-29-atm-operator.md](2026-11-29-atm-operator.md).
- **Removing tags.** A store whose ATM or agent ATP no longer lists could lose `atm=yes` or a `money_transfer` value.
  But ATP's lists are incomplete for most hosts, and OSM's `atm=yes` doesn't say whose ATM it is.
- **MoneyGram in India.** Of the 9,990 agents, many of them Muthoot Finance branches, only one in Karnataka found its
  host. Muthoot's offices may be mapped under another name or not at all; I didn't check.
