# Whose ATM is in the store: `atm:operator` and `atm:network`

## Background

OSMDiffs compares [AllThePlaces](https://www.alltheplaces.xyz/) (ATP), which scrapes store locators of chains and
banks, with OpenStreetMap (OSM), and suggests edits. Since [2026-11-29](2026-11-29-atms-money-transfer.md), an ATP
ATM that is `located_in` an OSM store or bank (its *host*) suggests `atm=yes` on the host. That says the store has an
ATM, not whose it is. This change, [#1085](https://github.com/brawer/osmdiffs/issues/1085), also suggests the
ATM's owner.

## How OSM tags it

According to taginfo on 2026-11-29, `atm:operator` is used 1,767 times and `atm:network` 3,848 times. Neither is
documented on the wiki, but the meaning is clear: the operator or network of the ATM, as opposed to the host's own
`operator`. Most `atm:operator` values are Spanish banks on fuel stations and shops, such as `Banco Santander` (692)
and `BBVA` (629). `atm:operator:wikidata`, `atm:network:wikidata` and `atm:brand:wikidata` have no uses, so we don't
suggest them. A new key should first be raised on the wiki or the tagging list.

None of the hosts in our eval regions has `atm:operator`, `atm:network` or `atm:brand` yet.

## What ATP gives

The ATM spiders differ:

| spider | `brand` | `operator` | `network` |
|---|---|---|---|
| `seven_bank_jp`, `enet_jp` | `セブン銀行`, `イーネット` | | |
| `aeon_bank_jp`, `kasikorn_bank_th`, `ttbbank_th`, `santander_us`, `citizens_us` | the bank | the bank | |
| `allpoint` | | | `Allpoint` |
| `citi` | `Citibank`, or another MoneyPass bank such as `PNC Bank` | the same | sometimes `MoneyPass` |
| `bitstop_pr_us_ca` (bitcoin, left out on import) | `Bitstop` | `ATM OPS, Inc.` | |

ATP's `brand` is the name that OSM uses for ATM nodes: `セブン銀行`, `三菱UFJ銀行`, `ธนาคารกสิกรไทย`, `Bank of America`
and `Santander` are the most common `operator` values of the OSM ATMs that ATP ATMs match. ATP's `operator` is
sometimes a legal name.

**Partner ATMs.** Some banks list the ATMs where their customers pay no fee, not only their own. Of the 37,411
`bmo_us` ATMs with a `located_in`, 28,837 are at the same position (to four decimals) as a `citi` ATM and 23,613 as
an `allpoint` ATM. So are 22,287 of the 39,414 `citi` ATMs with a `located_in`. In Massachusetts, both spiders put
exactly 333 ATMs in a CVS, 173 in a 7-Eleven and 78 in a Speedway. `citi` names some of them `ATM 7ELEVEN-FCTI`,
after FCTI, the company that runs the 7-Eleven ATMs. Neither BMO nor Citibank operates these. A first run without a
rule for this suggested `atm:operator=BMO;Citibank` on 346 Massachusetts stores, and `BMO;Citibank;Santander` on 209.
`santander_us` shares only 180 of its 1,324 positions with `citi`.

## The rules

For an ATM `located_in` a host that ATP names (rule `service`):

- `atm:operator` is ATP's `brand`, or else its `operator`.
- `atm:network` is ATP's `network`, such as `Allpoint` or `MoneyPass`.
- Each is suggested only if the host has none, since OSM may know better.
- Nothing if the host has `atm=no` or `atm=separate`.
- Nothing on a host of the ATM's own brand, such as an Aeon Bank branch with an Aeon Bank ATM. There, `atm:operator`
  would only repeat the host's `operator`. The same goes for every bank found by rule `atm_bank`.
- Nothing from `citi` and `bmo_us`, whose store ATMs are mostly partner ATMs. Their `atm=yes` is still right.
- **Several ATMs in one host.** If the ATMs that ATP puts in one host give different `atm:operator` values, the host
  gets no `atm:operator`, and likewise for `atm:network`. Mostly, two banks list the same partner ATM. Joining the
  values with `;` would say that two banks operate ATMs in the store.

The tags go with `atm=yes` in the same edit, under topic `atm`. A host that already has `atm=yes` can get
`atm:operator` alone.

## Results

ATP of 2026-11-14 filtered by `addr:country`, against the OSM extracts of the [eval regions](2026-11-06-eval-regions.md),
with main at 8a37a44 and with this change. Both runs share one `conflated.parquet`, since the change is in the edits
only. Berlin, Karnataka, Kenya, the UAE and Switzerland have no ATM `located_in` by rule `service`, so I didn't rerun
them.

| region | `atm:operator` | `atm:network` | new edits | edits that also add `atm=yes` |
|---|---:|---:|---:|---:|
| Japan | 27,652 | 0 | 155 | 24,977 |
| Thailand | 873 | 0 | 1 | 872 |
| US: Massachusetts | 493 | 381 | 8 | 697 |
| Brazil: Sudeste | 44 | 0 | 15 | 29 |

- **No other change.** In every region, the edits are the same as on main apart from the two new keys. New edits are
  hosts that already had `atm=yes`.
- **Japan.** `セブン銀行` 16,847, `イーネット` 7,447 and `イオン銀行` 3,358, mostly in 7-Eleven, FamilyMart and Ministop
  stores. 60 hosts are banks of another brand, such as SBI Shinsei Bank and Tokyo Star Bank, which have Seven Bank or
  E-net ATMs instead of their own.
- **Thailand.** `ธนาคารกสิกรไทย` 717 and `ธนาคารทหารไทย` 156, in 7-Eleven, Lotus's, Big C and fuel stations. The latter is
  the old name of ttb; OSM ATM nodes use it too.
- **Massachusetts.** `Santander` 287 in CVS stores, `Citizens Bank` 205 in Stop & Shop and Cumberland Farms, and
  `TD Bank` 1. `atm:network=Allpoint` on 381 stores. 130 CVS stores get both `atm:operator=Santander` and
  `atm:network=Allpoint`. I can't tell whether that is one Santander ATM in the Allpoint network, or two ATMs.
- **Brazil.** `Saque e Pague`, an independent ATM network, on 44 hosts: 25 banks of other brands, 14 supermarkets and
  a few others.

**Hand check.** In a random sample of 20 Massachusetts and 15 Japanese edits, the value is that of the ATP spider
whose `located_in` or `branch` names the host (at 0–71 m in the Massachusetts sample). Whether a Santander ATM in a CVS still exists I can't check from here.

## What we left out

- **`atm:operator:wikidata`** and the other Wikidata keys, unused in OSM.
- **Partner ATMs as a network.** `citi`'s and `bmo_us`'s store ATMs are mostly Allpoint ATMs, but where `allpoint`
  doesn't list them, we can't say so.
- **Correcting OSM.** A host whose `atm:operator` differs from ATP's keeps it.
