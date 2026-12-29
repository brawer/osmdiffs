# Disputed areas: following OpenStreetMap's tagging

*December 2026. Follows
[#1375](https://github.com/brawer/osmdiffs/issues/1375), which added
`official_languages` to the address context; builds on the address
context ([`2026-12-26-address-context.md`](2026-12-26-address-context.md)).*

Some areas are claimed by more than one country. For those, the country,
the state and the official languages of a place depend on whose claim
one follows. OSMDiffs takes no position on any of these disputes. This
note says what we do instead, and why.

## The rule

**We follow OpenStreetMap's tagging.** We neither keep our own list of
disputed areas nor decide between claims. Where OpenStreetMap records
the claims of several countries, we pass all of them on, side by side,
and say that the area is disputed. Where it records one, we use that
one. How a disputed area is tagged is decided in the OpenStreetMap
community, not here; see
[Disputed territories](https://wiki.openstreetmap.org/wiki/Disputed_territories)
on the OpenStreetMap wiki. When the tagging changes, the next release
follows.

OpenStreetMap records a claim with the `claimed_by` tag on a boundary,
such as `claimed_by=UA`, and the other side with `disputed_by`. In
`address.context`:

- If the boundaries around a location are claimed by two or more
  countries, the context has no single `country`, `state` or
  `official_languages`. Instead, `claims` has one entry per claiming
  country, ordered by country code. Each has that country, the state,
  the official languages, and the boundaries that the country claims,
  such as `relation/3788485`. A claim sees the boundaries that no
  country claims and the ones it claims itself, but not the ones that
  only another country claims, nor that country's `admin_level=2`
  boundary.
- The row then gets the warning `disputed_area`, with the claiming
  countries' codes as params, such as `["RU", "UA"]`.
- The city, neighbourhood and postcode stay as they are, since they
  don't depend on a claim.
- The feature's own `addr:country` doesn't pick a claim. It only picks
  between two neighbouring countries near an ordinary border.

The web app can then say what OpenStreetMap records, for example
*"Disputed. OpenStreetMap records claims by Russia and Ukraine"*,
link the boundaries, and leave the choice of claim to the reader.

## Why

Any choice of side, whether by us or by a dataset we take it from,
would be one that we would have to defend. OpenStreetMap already has
a process for these questions and a community that argues them out.
By following its tagging, and by passing on every claim it records,
OSMDiffs stays out of it: a question about a disputed area is a
question about OpenStreetMap's data, and can go there.

The official languages come from
[local-official-languages](https://github.com/brawer/local-official-languages),
which also stays out of geopolitics. It records what each side's law
says, and the areas passed to its lookup decide whose law applies. So
each claim gets the languages under that claimant's law.

## Two examples

As OpenStreetMap tagged them on 2026-12-29:

| | Sevastopol | Girne (Kyrenia) |
| --- | --- | --- |
| `admin_level=2` around it | Russia, Ukraine | Cyprus |
| Claimed boundaries | `Севастополь` (`ISO3166-2=UA-40`, `claimed_by=UA`); `Севастополь` (`claimed_by=RU`) | none |
| Other boundaries | Southern Federal District (`admin_level=3`), districts | Northern Cyprus (`admin_level=3`), Girne district (`ISO3166-2=CY-06`), Girne |
| `address.context` | `claims`: RU with state Q17436425 (no code) and `ru-RU`; UA with state `UA-40` and `uk-UA` | country CY, state `CY-06`, `official_languages` `["tr"]` |
| Warning | `disputed_area` `["RU", "UA"]` | none |

In Crimea, OpenStreetMap records both claims, so we pass on both. In
Northern Cyprus, it records one country, Cyprus, with Northern Cyprus
as a boundary within it and without `claimed_by`, so there is no
dispute in the data, and the languages are those of the boundaries
around the place. The two cases look different because OpenStreetMap
tags them differently.

## What this doesn't cover

- **The built-in country borders.** The pipeline also finds a
  location's country from the
  [country-boundaries](https://crates.io/crates/country-boundaries)
  crate, whose data comes from JOSM. It says `RU` in Crimea. That
  country is still used for parsing phone numbers in national format
  and for deletion candidates, which are about how numbers are dialled
  and how stores report their branches, not about borders. In a
  disputed area it no longer gives the context's country.
- **Edits.** The edits of `edits.parquet` don't carry
  `disputed_area`; it is on the row of `conflated.parquet`, and so in
  `details.zip`.
- **Close to a disputed area.** A boundary's polygon is grown by up to
  200 m, so a place within about 200 m outside a claimed area may see
  its claims too, and get `claims`.
- **States without a code.** Elsewhere, `state` needs a boundary with
  an `ISO3166-2` code of the country, or a unit that the state table
  names. Within a claim that has neither, the state is the boundary
  that the country claims at the lowest `admin_level` above 2, with no
  `code` but with its Wikidata item: Russia's Sevastopol (Q17436425),
  or the Republic of Crimea (Q15966495) around Simferopol. Its names
  are those in the official languages under that claim.
- **Areas that OpenStreetMap tags with one claim only**, or not at
  all, are not disputed as far as we can tell, whatever their status
  elsewhere.
