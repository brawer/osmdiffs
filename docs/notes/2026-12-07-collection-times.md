# Collection times

OSMDiffs matches the post boxes and parcel lockers of AllThePlaces (ATP) to OSM's, and uses `collection_times` to
confirm a post box match, but proposed no edits of it. This change proposes ATP's `collection_times` under a topic
of its own. The question was whether the edits need a restriction by feature type: the key is mostly set on post
boxes, but also on recycling containers and elsewhere.

All numbers are from the published planet run of 2026-12-02 (`conflated-20261202-7ed07176.parquet`).

## What ATP has

22 spiders give `collection_times`, all of them postal services. By the ATP feature's `amenity`:

| ATP `amenity` | features | spiders |
|---|---:|---|
| `post_box` | 628,932 | 21 |
| `parcel_locker` | 1,464 | `deutsche_post_de` (Packstation), 9 of `an_post_ie` |
| `post_office` and `yes` | 1,059 | `an_post_ie` |

These are rows of `conflated.parquet`, so features without a matcher aren't counted.

No ATP recycling container, or any other kind of feature, has the key, and the matchers don't match recycling
containers anyway. The 208,980 ATP features with `collection_times` matched as `same` are on OSM `amenity=post_box`
(207,778), `post_office` (608), `parcel_locker` (539), and 55 other An Post features.

Some spiders write values that OSM's syntax doesn't allow, or that our parser doesn't read:

- `postnl_nl_be` (9,767 features) uses Dutch weekdays: `Ma t/m Za 09:00`.
- `postnord_letter_boxes_se` gives alternating weeks for 11,706 of its 15,466 boxes, such as `week 01-53/2 Tu,Th
  09:00; week 02-52/2 Mo,We,Fr 09:00`. That is valid OSM syntax, but we don't parse week numbers.
- `an_post_ie` gives a time without weekdays, such as `17:00`, which in OSM's syntax means every day, Sunday too.
  OSM has `Mo-Fr 17:00` or `Mo-Sa 17:00` for these offices: only 3 of the 16 offices that have a value on both
  sides agree.

## How well ATP agrees with OSM

Compared as weekly schedules of points in time, so that `Mo-Fr 17:00; Sa 17:00` and `Mo-Sa 17:00` agree, on matched
post boxes and parcel lockers with a value on both sides:

| spider | agree | within 1 h | differ | share agreeing or within 1 h |
|---|---:|---:|---:|---:|
| `deutsche_post_de` | 34,658 | 9,599 | 10,297 | 0.81 |
| `royal_mail_gb` | 27,420 | 5,088 | 19,974 | 0.62 |
| `usps_collection_boxes` | 3,845 | 180 | 1,841 | 0.69 |
| `swiss_post_ch` | 3,319 | 578 | 1,353 | 0.74 |
| `posten_no` | 1,017 | 77 | 54 | 0.95 |
| `japan_post_jp` | 276 | 426 | 319 | 0.69 |
| `postnord_letter_boxes_se` | 630 | 46 | 222 | 0.75 |
| `poste_italiane_postboxes_it` | 590 | 2 | 190 | 0.76 |
| `posti_fi` | 395 | 63 | 243 | 0.65 |
| `slovenska_posta_postboxes_sk` | 345 | 30 | 42 | 0.90 |
| `ctt_pt` | 125 | 50 | 113 | 0.61 |
| `post_lu` | 147 | 12 | 120 | 0.57 |
| `poczta_polska_pl` | 181 | 11 | 40 | 0.83 |
| `jersey_post_je` | 26 | 5 | 12 | 0.72 |
| `aland_post_ax` | 20 | 6 | 6 | 0.81 |
| `liechtensteinische_post_li` | 14 | 4 | 4 | 0.82 |
| `guernsey_post_gg` | 3 | 5 | 45 | 0.15 |
| `latvijas_pasts_letter_boxes_lv` | 5 | 2 | 15 | 0.32 |
| `omniva_letter_boxes_ee` | 6 | 0 | 53 | 0.10 |
| `korea_post_kr` | 1 | 2 | 4 | (7 pairs) |

That is less agreement than for opening hours, whose median spider has 0.85. But most of the difference is OSM being
out of date, not ATP being wrong. Where a mapper recorded a recent survey of the times, ATP agrees far more often:

| OSM post boxes | pairs | agree | agree or within 1 h |
|---|---:|---:|---:|
| `check_date:collection_times` from 2025 or later | 9,953 | 80% | 90% |
| `check_date:collection_times` before 2025 | 3,584 | 60% | 78% |
| no `check_date:collection_times` | 98,146 | 56% | 69% |
| OSM feature last edited in 2025 or later | 63,039 | 67% | 79% |
| OSM feature last edited before 2025 | 48,644 | 48% | 62% |

Royal Mail shows this most clearly. 61% of its boxes say `Mo-Fr 09:00; Sa 07:00`, and of the 1,586 such boxes whose
OSM times were checked in 2025 or later and parse, 1,548 agree (98%). Royal Mail moved most of its boxes to an early
collection, and OSM still has the old afternoon times on many. The other spiders also agree more often on
recently edited OSM features. The exceptions are Guernsey and Omniva: Omniva's `Mo-Sa 06:00` (258 of 437 boxes)
differs from the `Tu,Th,Fr 08:00` that OSM has on most compared boxes, recently edited ones too, so there the
spider looks wrong, not OSM.

## The rules

- **Where.** On an OSM post box (`amenity=post_box`) or parcel locker (`amenity=parcel_locker`) that an ATP
  feature of the same kind matched as `same`. Not on post offices: An Post's values lack weekdays, and on a post
  office the key may be about the counter or about the box outside. If ATP's recycling containers ever carry
  the key, a matcher and a look at their values come first.
- **Which spiders.** A spider edits only if, on at least 10 matched features with a value on both sides, at least
  half agree or differ by an hour a day at most. This is the opening hours gate with a lower bar (0.5 rather than
  0.7), because collection times change more often than mappers check them. It is built from the matched features
  of the same run, like the fuel gate, since `spider-stats` doesn't compare collection times. On the planet, 16
  spiders pass; Guernsey, Latvia and Omniva fail, and Korea Post has too few pairs.
- **Values.** Compared as weekly schedules. Where OSM has none, ATP's value, tidied up (`Mo-Fr 10:00; Sa 10:00;
  Su,PH 10:00` becomes `Mo-Su 10:00`). Where OSM has another week, ATP's week, with the reason `small`,
  `over_60_min` or `other_days`, as for opening hours. A collection more or fewer on some day counts as
  `over_60_min`.
- **Holidays.** OSM's public holiday rule is kept when ATP has none of its own. A rule that names weekdays too,
  as in `Sa,PH 10:00`, follows those days' new times. ATP's `PH` counts only if it differs from its Sunday.
- **Needs review.** An OSM value that doesn't parse, such as `Mo-Sa 08:00-08:00`, `unknown`, `24/7` or a ferry's
  `1 hour prior to departure of the ferry`, gets a `needs_review` change with ATP's value, as for opening hours.
- **No edit.** ATP values that don't parse (PostNL, PostNord's alternating weeks), that say there is no collection
  at all, or that differ between two spiders of the same box.
- **No creates.** Post boxes and parcel lockers still never become creates.

## Results

Running the new rules (the real `collection_times_changes` and `Gate`, from a throwaway test) over the matched post
boxes, parcel lockers and other features with `collection_times` of the planet file gives 124,622 changes on as many
OSM features: 124,114 post boxes and 508 parcel lockers.

| reason | changes |
|---|---:|
| `missing_in_osm` | 73,382 |
| `over_60_min` | 30,613 |
| `small` | 16,177 |
| `other_days` | 4,216 |
| `needs_review` | 234 |

| spider | changes | missing | small | over 60 min | other days | needs review |
|---|---:|---:|---:|---:|---:|---:|
| `royal_mail_gb` | 58,638 | 33,575 | 5,088 | 19,564 | 410 | 1 |
| `deutsche_post_de` | 35,955 | 15,916 | 9,599 | 8,107 | 2,189 | 144 |
| `usps_collection_boxes` | 10,997 | 8,951 | 180 | 1,493 | 348 | 25 |
| `japan_post_jp` | 9,247 | 8,499 | 426 | 226 | 93 | 3 |
| `swiss_post_ch` | 4,279 | 2,330 | 578 | 652 | 701 | 18 |
| `poste_italiane_postboxes_it` | 1,871 | 1,657 | 2 | 56 | 134 | 22 |
| `postnord_letter_boxes_se` | 792 | 522 | 46 | 92 | 130 | 2 |
| `ctt_pt` | 735 | 571 | 50 | 68 | 45 | 1 |
| `posti_fi` | 669 | 362 | 63 | 229 | 14 | 1 |
| `post_lu` | 536 | 402 | 12 | 5 | 115 | 2 |
| `poczta_polska_pl` | 480 | 423 | 11 | 13 | 27 | 6 |
| `posten_no` | 200 | 69 | 77 | 54 | 0 | 0 |
| `slovenska_posta_postboxes_sk` | 112 | 40 | 30 | 40 | 2 | 0 |
| `jersey_post_je` | 77 | 51 | 5 | 10 | 2 | 9 |
| `aland_post_ax` | 20 | 8 | 6 | 2 | 4 | 0 |
| `liechtensteinische_post_li` | 14 | 6 | 4 | 2 | 2 | 0 |

Only one feature had two sources that disagree. This counts the `collection_times` changes alone; it is not a full
run of `make_edits`, so it doesn't say how many of these features already get edits of other topics.

## What we left out

- **Royal Mail's other times.** Its `Mo-Fr 09:00; Sa 07:00` is right on 98% of recently checked boxes, but its
  other values agree with recently checked OSM times, or come within an hour, on only 65% (534 of 824). The gate
  judges a whole spider, so it lets both through. If reviewers find bad Royal Mail edits, a gate by value, or the
  warning that a time moved by hours, would be next.
- **PostNord's alternating weeks**, which would need a parser for week numbers.
- **PostNL**, until the spider writes OSM syntax.
- **`check_date:collection_times`.** An edit could set it, or treat a recent check date in OSM as a reason to keep
  OSM's value, but ATP's data isn't a survey.
