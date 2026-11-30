# Bitcoin ATMs

Since [2026-11-29](2026-11-29-atms-money-transfer.md), OSMDiffs matches AllThePlaces (ATP) ATMs, but leaves out
cryptocurrency ATMs on import. This change, [#1083](https://github.com/brawer/osmdiffs/issues/1083), matches the
bitcoin ATMs among them. ATMs for other cryptocurrencies only, such as Ethereum, stay out.

## How OSM tags them

No tagging scheme is approved. De facto, mappers use `amenity=atm` with `currency:XBT=yes`, as the
[Key:currency:XBT](https://wiki.openstreetmap.org/wiki/Key:currency:XBT) page says for any place that accepts
bitcoin. Taginfo on 2026-11-30 has 2,097 `amenity=atm` with `currency:XBT=yes`. Of the features with `currency:XBT`,
about 1,900 also have `cash_in` and 1,700 `cash_out`.

The wiki's [Key:cash_in](https://wiki.openstreetmap.org/wiki/Key:cash_in) and
[Key:cash_out](https://wiki.openstreetmap.org/wiki/Key:cash_out) are about ATMs in general: `cash_in=yes` if the
machine takes cash, `cash_out=yes` if it pays out cash. `cash_out=yes` is the default of an ATM, and the wiki asks for
`cash_out=no` on one that only takes cash, as most bitcoin ATMs do. So ATP's values mean what OSM's do.

## What ATP has

The 2026-11-14 run has 8,181 `amenity=atm` features with `currency:XBT=yes` from nine spiders, nearly all in the US:

| spider | features | `cash_in` | `cash_out` |
|---|---:|---|---|
| `bitstop_pr_us_ca` | 3,025 (238 in Canada) | `yes` | `no` for all |
| `coinhub_us` | 1,649 | `yes` | `no` for all |
| `bytefederal` | 937 | `yes` | per ATM: `no` for 936, `yes` for 1 |
| `unbank_us` | 798 | `yes` | `no` for all |
| `cash2bitcoin_us` | 764 | `yes` | `no` for all |
| `athena` | 604 | `yes` | |
| `rockitcoin_pr_us` | 275 | per ATM | `yes` for 28, else none |
| `coinflip` | 119 (of 182 features) | | |
| `coin_flip_us` | 10 | | |

Four spiders set `cash_out=no` for the whole brand. `unbank_us` reads an API that has `is_sell` for each ATM, and on
2026-11-30 one of 798 sells ([alltheplaces#20910](https://github.com/alltheplaces/alltheplaces/issues/20910)). The 63
`coinflip` ATMs outside the US have neither `amenity=atm` nor `currency:XBT`, since the spider takes them from the
name-suggestion-index, whose CoinFlip entry covers the US only
([alltheplaces#20909](https://github.com/alltheplaces/alltheplaces/issues/20909)). Bitcoin Depot, the largest US
operator, has no spider.

## The rules

- **Import.** An `amenity=atm` with `currency:XBT=yes` is a bitcoin ATM (`Service::BitcoinAtm`). Other cryptocurrency
  ATMs are still left out.
- **`same`.** A bitcoin ATM matches an OSM `amenity=atm` within 30 m that has `currency:XBT=yes`, or that shares a
  brand word or Wikidata ID with it, as an OSM `Coinhub` ATM without currency tags. Brands must agree where both have
  one: an OSM Athena ATM 23 m from a RockItCoin ATM in Los Angeles doesn't match. `bitcoin`, `btc`, `btm`, `crypto`
  and `cryptocurrency` say nothing about the brand, so `Athena Bitcoin` and an OSM `Bitcoin ATM` may match, but
  `Athena Bitcoin` and `Bitcoin Depot` don't. A cash ATM still never matches an OSM bitcoin ATM.
- **`located_in`.** A bitcoin ATM with `located_in` is in its host, as a cash ATM, so that its host counts neither as
  matched nor as a deletion candidate. A first version gave it the generic `located_in` rule instead, which counts the
  host as matched: an Athena ATM in a Valero raised Valero's local share in Massachusetts, and made another Valero a
  deletion candidate.
- **Edits.** The host gets no `atm=yes`: to most map users, it means one can withdraw cash there. A matched OSM ATM
  gets the ordinary edits of a business (contacts, Wikidata IDs), and under topic `atm`:
  - `currency:XBT=yes`, if OSM has no `currency:XBT`. No other currencies.
  - ATP's `cash_in` and `cash_out`, if `yes` or `no`. If OSM has another value, the edit still proposes ATP's, with
    the warning `cash_differs`: a mapper who was there may know that this machine pays out cash, while the spider
    gives one value for the brand.
- **No creates.** An ATM without a match or host gets no row, as before.

## Results

ATP of 2026-11-14 filtered to the US, against the OSM extract of Massachusetts (2026-11-05), with main at b040232 and
with this change; and with this change alone, against BBBike's extracts of Chicago and Los Angeles of 2026-11-30.

- **Massachusetts.** The edits are the same as on main: 250,732, none of them changed. `conflated.parquet` has 17 more
  `located_in` rows, all bitcoin ATMs (rule `service`), and no other change. ATP lists 154 bitcoin ATMs in
  Massachusetts; OSM maps three, a Bitcoin Depot and two LibertyX, brands that ATP doesn't have.
- **Chicago and Los Angeles.** 17 and 56 bitcoin ATMs `located_in` their hosts, such as `rockitcoin_pr_us` ATMs in CVS
  and Arco stores, and `bitstop_pr_us_ca` ATMs in Superior Grocers. None matches `same`. Of the 11 OSM bitcoin ATMs
  there, only one is within 30 m of an ATP one, and of another brand.

So the matching works, but there is hardly anything to match yet. OSM maps few bitcoin ATMs in the US, and many of
those are of operators without a spider (Bitcoin Depot, LibertyX, CoinTime, Hermes) or have moved. Nearly all ATP
bitcoin ATMs end up `located_in` their host, without an edit.

## What we left out

- **Creates.** Most of the value would be in adding the ATP bitcoin ATMs that OSM lacks, as `amenity=atm` nodes in
  their host. Creates of ATMs need their own rules (see the ATM note), and bitcoin ATMs come and go quickly, so this
  is a decision of its own.
- **Other cryptocurrencies**, such as `currency:ETH`, which many bitcoin ATMs also take. OSM's `currency:*` tags for
  them are rarer, and spiders set them per brand.
