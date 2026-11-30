# Design: remembering AllThePlaces across weeks

**Status:** proposed on 2026-11-30, not yet implemented. Tracking
issue: [#1093](https://github.com/brawer/osmdiffs/issues/1093).

## Summary

Each week, AllThePlaces runs thousands of scrapers, and each scraper
publishes a list of a chain's branches. Many of these lists come out
incomplete in any given week, usually without any error being
reported. Today osmdiffs looks only at the latest week, so a branch
that a scraper happened to miss looks as if it had closed. This is
the main reason why our first attempt at suggesting deletions for
OpenStreetMap was too imprecise to publish.

We propose to keep the last 20 weekly runs of AllThePlaces in a
compact, sorted form, and to merge them each week. A branch then
counts as present if any recent run listed it, and as gone only after
several *complete* runs of its scraper have stopped listing it. We
measured on 10 real weekly runs that this works: the IDs that
AllThePlaces gives its features are stable from week to week for
about 96% of scrapers, and the merge recovers most of what partial
runs drop.

## Background

### What osmdiffs does

[OpenStreetMap](https://www.openstreetmap.org/) (OSM) is a map that
volunteers edit. It has tens of millions of shops, restaurants, bank
branches, post boxes and other places, and it has no automatic way of
learning when one of them closes, moves or changes its opening hours.

[AllThePlaces](https://www.alltheplaces.xyz/) (ATP) is an open data
project that runs a scraper, called a *spider*, for each chain's store
locator: one for REWE supermarkets in Germany, one for Walgreens
pharmacies in the US, one for Japan Post, and some 5,800 more. Once a
week ATP runs all spiders and publishes their output as one large zip
file of GeoJSON, about 3 GB compressed and 40 million features.

osmdiffs compares the two each week. It pairs each ATP feature with
the OSM feature that describes the same place (*conflation*), and
from the differences it suggests edits to OSM: a phone number OSM
lacks, opening hours that changed, a branch that is missing from the
map. People review these suggestions before anything reaches OSM; see
the [edits.parquet plan](2026-11-23-edits-parquet.md).

### Suggesting deletions

One kind of suggestion would be especially valuable: telling mappers
which places in OSM have closed. Shops close all the time, but a
closure leaves nothing on the ground for a mapper to notice, so stale
places pile up in OSM. A chain's own store locator is a good source:
if REWE's website no longer lists a branch, the branch has probably
closed.

Our first attempt ([#1038](https://github.com/brawer/osmdiffs/pull/1038))
suggested deleting OSM places of a chain that the chain's spider no
longer listed. It was not merged. In a hand check, only 3 of 11
places whose status could be settled on the web had really closed;
the rest were open. The evaluation is in
[Suggesting deletions of closed places: a first attempt](2026-11-23-deletion-suggestions-eval.md),
and [Finding closed places with better precision](2026-11-24-deletion-signals.md)
explains why.

### The problem: partial runs

The core of the problem is a base rate. Perhaps 2 to 5% of shops close
in a year, so in a given week only a tiny fraction of a chain's
branches has closed. If a spider misses even a few percent of the
branches in one week, the branches it missed far outnumber the ones
that closed, and most "missing" branches are mistakes.

Spiders miss branches often. A chain's website may answer some
requests with HTTP 503 errors (server overloaded) and others normally;
a spider that searches a grid of locations may time out in some
cells; a site may block the scraper halfway through. The result is a
spider output that looks plausible but lacks part of the chain.

osmdiffs already handles the extreme case. When a spider crashes, or
returns fewer than half the features of its last healthy run, we use
that older run's file instead
([#1010](https://github.com/brawer/osmdiffs/issues/1010),
[`fallback.rs`](../../src/pipeline/atp/fallback.rs)). That decision is
all or nothing for the whole spider, and it misses the common case of
a run that lost 10 to 60% of its features.

### How common partial runs are

We converted the 10 weekly ATP runs from 2026-09-19 to 2026-11-21 and
followed each feature across them by its ID.

- **Partial runs are common and mostly silent.** Of the spiders whose
  IDs are stable (see below), 342 had at least one week with fewer
  than 80% of their highest weekly count. Of those 1,058 short weeks,
  696 reported **zero errors** in ATP's own statistics
  (`_results.json`).
- Examples:

  | spider | features per week | errors reported | features seen in any of the 10 weeks |
  | --- | --- | --- | ---: |
  | `walgreens` | 2,714 to 7,986 | 0 every week | 7,988 |
  | `rewe_de` | 1,514 to 4,031 | 0 to 1,255 | 4,233 |
  | `inditex` | 1,006 to 3,892 | 4 to 702 | 3,956 |

  The latest run of `walgreens` has 2,714 features. Taken alone, it
  would make about 5,000 open Walgreens look closed.
- So ATP's error count can't tell a complete run from a partial one.
  The spider's own feature count, compared with its recent history,
  can.

## Why this matters for osmdiffs

- **Deletion suggestions are blocked on it.** Without a way to tell
  "the spider missed it this week" from "the chain stopped listing
  it", every deletion suggestion is a guess. The deletion-signals note
  lists "disappearance, not absence" as the second most useful signal,
  and this design provides it.
- **Conflation becomes steadier.** Every partial run today turns
  thousands of matched OSM features into deletion candidates, and
  back the week after. `conflated.parquet`, the maps and
  `spider-stats.parquet` swing with it, and so do the warnings of
  `summarize_spider_churn`.
- **It replaces a special case with a general mechanism.** The
  whole-spider fallback becomes one instance of the same rule.

## The design

### 1. A weekly snapshot of each ATP run

ATP gives every feature an `id`, which is the base64 SHA-1 hash of the
feature's `ref` (the chain's own branch ID) followed by the spider's
name. For example, REWE branch 540594 has the ID
`b64(sha1("540594rewe_de"))`. So the ID is exactly as stable as the
chain's branch IDs.

For each weekly run, we write two files:

- **Features**, sorted by (spider, ID): one row per feature with the
  ID, the full tags and the geometry, as GeoParquet. About 1.5 GB per
  week with a few tags; somewhat more with all tags.
- **Spiders**: one row per spider in the run, including those that
  crashed or produced nothing. It holds the spider's feature count,
  ATP's reported errors, and `dataset_attributes` (the licence and
  attribution the spider declares). Under 1 MB per week.

We store these files in our internal S3 bucket (`INTERNAL_S3_*`, see
[PRODUCTION.md](../PRODUCTION.md)), named by ATP's run ID. In our
experiment, converting a run took about 2.5 minutes on 4 cores.

**The pipeline keeps the snapshots in order by itself.** There is no
separate backfill tool. Each weekly run lists the 20 newest ATP runs in
ATP's `history.json`, which goes back to 2021, and converts every one
that has no usable snapshot in the bucket. Usually that is just the
newest run. The very first run, or a run after a format change,
converts all 20, which costs about an hour once. A run that fails
partway keeps the snapshots it finished, so the next one picks up
where it stopped.

**Every snapshot says what made it.** Each file carries, in its
Parquet key-value metadata:

- `osmdiffs_version`: the release and git commit of the pipeline that
  wrote it, for debugging;
- `snapshot_format`: a number that we raise whenever the files' content
  or layout changes;
- the ATP run ID, and the size and SHA-256 of the `output.zip` it came
  from.

A snapshot counts as usable only if its `snapshot_format` is the
current one and its `osmdiffs_version` isn't on a short list, kept in
the code, of releases known to have written bad snapshots. Otherwise
the pipeline converts that run again and replaces the file. So fixing
a bug in the converter means raising the format number or listing the
bad release, and the next weekly run repairs the history. We stamp a
separate format number, instead of rebuilding on every new release,
because most releases don't touch the snapshots, and rebuilding 20 of
them each week would waste an hour.

**Old snapshots are deleted.** After a successful merge, the pipeline
deletes the snapshots in the bucket that are no longer needed: those
of ATP runs outside the 20-run window, those it just replaced, and
leftovers of interrupted uploads. It deletes only after the merge has
succeeded, so a failed run never loses data that the next run needs.

### 2. Merging the last 20 runs

Because every snapshot is sorted the same way, the pipeline can read
the last 20 snapshots side by side and merge them in one streaming
pass, like merging sorted card decks (a *k-way merge*). Memory stays
small, whatever the size of the files. For each (spider, ID), the
merge keeps the newest version of the feature, and adds:

- `first_seen`, `last_seen`: the runs in which the feature first and
  last appeared;
- `missed_complete_runs`: how many *complete* runs of the spider
  (see below) have not listed the feature since `last_seen`.

The result replaces today's single-run input to `import_atp`.

20 weeks is a starting point. The window only needs to be long enough
to span outages: of the outages up to 2026-11-14 that ended within 26
weeks, 88% ended within 4 weeks (#1010).

### 3. Telling complete runs from partial ones

A run of a spider counts as **complete** if it lists at least 95% of
the IDs that the spider's previous complete run listed. Runs that fail
this test still contribute the features they have, but they say
nothing about the features they lack: they neither confirm nor count
against them.

This needs nothing from ATP beyond the IDs themselves, and it catches
the silent partial runs above. The threshold is a starting point, to
be tuned on the history (see [Evaluation](#evaluation)).

### 4. Spiders whose IDs aren't stable

The merge only works if IDs stay the same from week to week. Our
measurement, on pairs of consecutive weeks in which a spider's size
changed by at most 5%:

| median share of IDs kept from one week to the next | spiders | features |
| --- | ---: | ---: |
| 99% or more | 4,731 | 39.7 million |
| 95 to 99% | 97 | 0.65 million |
| 80 to 95% | 27 | 0.10 million |
| 20 to 80% | 21 | 0.19 million |
| under 20% | 162 | 0.64 million |

The 162 spiders at the bottom give their features new IDs in nearly
every run, mostly because the chain's data has no branch ID and ATP
then has nothing stable to hash. Examples are `sok_tr`, `dino_pl`,
`ampm_us` and `omniva`. These are easy to recognize: the size of the
run stays the same, but almost no IDs carry over.

Two rules handle them:

- **Unstable spiders.** If a spider's runs keep their size but share
  few IDs, its history is not used: the merge takes only its latest
  complete run, and the spider can't produce deletion suggestions.
  This is safe, because it is what osmdiffs does for every spider
  today.
- **ID scheme changes.** Sometimes a spider switches to new IDs once.
  `japan_post_jp` kept only 43,696 of its 128,340 IDs from one week to
  the next. Without care, the old IDs would linger for 20 weeks as
  copies of the same post offices: the 10-week merge has 275,800 IDs
  for it, against 167,322 in its latest run. When a run is about as
  large as the spider's previous complete run but shares less than
  half its IDs, the merge drops the spider's older history and starts
  afresh.

### 5. Spiders that were removed, and licences

The spiders file of the latest run says which spiders still exist.
Features of spiders that ATP removed are dropped, as they are today.
A removed or renamed spider's features are never taken as closed
places. Licences can change, so the latest `dataset_attributes` of a
spider decide whether any of its features may be used for OSM, as
`is_usable_for_osm()` does today.

### 6. Using the history in conflation and edits

- **Matching** uses every feature with
  `missed_complete_runs` below K, a threshold we would start at 3.
  Features that a partial run missed still match their OSM
  counterparts, so these no longer become deletion candidates.
- **Additions and corrections** (creating a missing place, fixing a
  phone number or opening hours) come only from features in the
  spider's latest complete run. Older versions are good evidence that
  a place exists, but not of its current details, and a place that
  closed after week 3 shouldn't be suggested as new.
- **Deletions** can then use the strongest signal we know of: an ATP
  feature that a spider listed for some time and then left out of K
  or more complete runs in a row, and that matched an OSM feature
  while it was listed. A branch that a spider never listed gives no
  deletion. This is "disappearance, not absence" from the
  deletion-signals note. The other safeguards that note proposes,
  such as checks for OSM duplicates and second opinions from other
  open data, still apply on top.

## Plan

Each step is a separate pull request, with its own tests, and each
leaves the pipeline working.

1. **Snapshot format and converter.** Define the features and spiders
   files (documented in `docs/outputs/`), with the version stamps
   above, and write a converter from an ATP `output.zip` to them.
2. **Keep the snapshots in order.** In `fetch_inputs`, list the 20
   newest ATP runs, download their snapshots from the internal S3
   bucket, and convert and upload any run whose snapshot is missing or
   not usable (wrong format, or written by a bad release). After the
   merge, delete snapshots that are no longer needed. If an old ATP
   run can't be fetched, the window gets shorter and a warning is
   logged.
3. **Merge step.** A new step, `merge_atp_history`, does the k-way
   merge and writes the merged features with `first_seen`,
   `last_seen` and `missed_complete_runs`, plus a per-spider table:
   complete or partial for each run, stable or unstable IDs, and ID
   scheme resets.
4. **Feed `import_atp` from the merge** and remove the whole-spider
   fallback (`fallback.rs`), which the merge covers.
   `spider-stats.parquet` gains the per-spider columns from step 3.
5. **Conflate and edits.** Carry `last_seen` and
   `missed_complete_runs` into `conflated.parquet`. Limit additions
   and corrections to the latest complete run. Make deletion
   candidates require a disappeared, previously matched ATP feature.
6. **Evaluate**, then revisit deletion suggestions (milestone 5 of the
   edits plan) on top of this.

## Evaluation

Before step 5 ships, we check on the ten
[eval regions](2026-11-06-eval-regions.md):

- How many deletion candidates disappear compared with today, per
  spider and region, and why.
- For a sample of the remaining candidates, whether the place is
  really gone, as in the earlier hand checks. That gives a first
  precision figure to compare with the 3 out of 11 of the first
  attempt.
- On the 20-week history: how the thresholds (95% for complete runs,
  K = 3, the reset rule) change the counts, and how many weeks a real
  closure takes to show up.

## Costs

- **Storage:** about 1.5 to 3 GB per weekly snapshot, so 30 to 60 GB
  for 20 weeks, in the internal bucket.
- **Time:** converting one run takes a few minutes, and the first
  run converts 20, about an hour; the merge reads
  the 20 snapshots, 30 to 60 GB, in one streaming pass.
- **Size of the merged input:** the merge has 1.18 times as many
  features as the latest week for spiders with stable IDs.
- **Delay:** a real closure becomes a deletion suggestion only after
  K complete runs, about three weeks. For deletions this is a good
  trade: a late suggestion costs little, while a wrong one costs a
  mapper's trust.

## Open questions

- Are 20 weeks, 95% and K = 3 the right numbers? The evaluation should
  tell.
- How should a spider that is renamed keep its history? It is rare,
  so the first version simply starts the new name afresh.
- Some chains reuse branch IDs for new branches. The merge would then
  treat a closed and a new branch as one. A change of position by more
  than some distance between versions could flag this.
- ATP could make partial runs easier to spot, for example with a
  statistic marking runs that lost requests. The deletion-signals note
  lists such suggestions; this design doesn't depend on any of them.
