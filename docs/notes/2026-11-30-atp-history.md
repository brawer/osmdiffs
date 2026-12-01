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

We propose to keep the AllThePlaces runs of the last six months in a
compact, sorted form, and to merge them on every pipeline run. A
branch then counts as present if any recent run listed it, and as
gone only after its scraper has stopped listing it for some weeks, in
runs that we know to be complete. We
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

### 1. A snapshot of each ATP run

ATP gives every feature an `id`, which is the base64 SHA-1 hash of the
feature's `ref` (the chain's own branch ID) followed by the spider's
name. For example, REWE branch 540594 has the ID
`b64(sha1("540594rewe_de"))`. So the ID is exactly as stable as the
chain's branch IDs.

For each ATP run, we write two files:

- **Features**, sorted by (spider, ID): one row per feature with the
  ID, all of ATP's tags and the geometry, as GeoParquet. We keep every
  tag, not just the ones osmdiffs uses today, so that a change to our
  matching or edits never forces us to convert old runs again.
  Measured on 29 million of the 40 million features of the run of
  2026-11-21, with all tags as a Parquet map and zstd compression, this
  takes about 65 bytes per feature, so about 2.6 GB per run, a little
  less than ATP's zip.
- **Spiders**: one row per spider in the run, including those that
  crashed or produced nothing. It holds the spider's feature count,
  ATP's reported errors, and `dataset_attributes` (the licence and
  attribution the spider declares), the time ATP collected it, and
  where the spider's rows start and end in the features file, so that
  a reader can jump straight to one spider. Under 1 MB per run.

We store these files in our internal S3 bucket (`INTERNAL_S3_*`, see
[PRODUCTION.md](../PRODUCTION.md)), named by ATP's run ID. In our
experiment, converting a run took about 2.5 minutes on 4 cores.

**The pipeline keeps the snapshots in order by itself.** There is no
separate backfill tool. Each pipeline run lists the ATP runs of the
last six months in ATP's `history.json`, which goes back to 2021, and
converts every one that has no usable snapshot in the bucket. Usually
that is just the newest run. The very first run, or a run after a
format change, converts all of them, about 26 today, which costs about
an hour once. A run that fails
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
bad release, and the next pipeline run repairs the history. We stamp a
separate format number, instead of rebuilding on every new release,
because most releases don't touch the snapshots, and rebuilding all
of them on every run would waste an hour.

**Old snapshots are deleted.** After a successful merge, the pipeline
deletes the snapshots in the bucket that are no longer needed: those
of ATP runs older than the six-month window, those it just replaced, and
leftovers of interrupted uploads. It deletes only after the merge has
succeeded, so a failed run never loses data that the next run needs.

### 2. Merging the runs of the last six months

Because every snapshot is sorted the same way, the pipeline can read
all snapshots in the window side by side and merge them in one streaming
pass, like merging sorted card decks (a *k-way merge*). Memory stays
small, whatever the size of the files. For each (spider, ID), the
merge keeps the newest version of the feature, and adds:

- `first_seen`, `last_seen`: the start times of the ATP runs in which
  the feature first and last appeared;
- `complete_runs_since_last_seen`: how many *complete* runs of the
  spider (see below) have not listed the feature since then.

The merge is a pipeline step of its own, which runs while the OSM
planet downloads and writes one merged file (see
[The merge step](#7-the-merge-step)).

The window is defined in days (183, half a year), not in a number of
runs, because ATP might not always run weekly. It only needs to be
long enough to span outages: of the outages up to 2026-11-14 that
ended within 26 weeks, 88% ended within 4 weeks (#1010).

### Time, not run counts

Every rule in this design is stated in days, with one exception: a
minimum number of complete runs that must agree before we believe a
feature is gone. That number is not an assumption about ATP's
schedule but an amount of evidence. One complete run that lacks a
branch could still be an accident; two independent ones are much less
likely to be. If ATP ran daily, the time rule would dominate; if it
ran monthly, the run count would. Either way the rule stays
meaningful.

### 3. Telling complete runs from partial ones

A run of a spider counts as **complete** if it lists at least 95% of
the spider's *live* IDs: those that some run in the window listed and
that haven't gone by the rule in section 6. Runs that fail this test
still contribute the features they have, but they say nothing about
the features they lack: they neither confirm nor count against them.

We compare with all live IDs, not with the previous complete run,
because a spider whose first run in the window happened to be
partial would otherwise set a low bar that every later partial run
clears.

This needs nothing from ATP beyond the IDs themselves, and it catches
the silent partial runs above. The threshold is a starting point, to
be tuned on the history (see [Evaluation](#evaluation)).

### Spiders that never complete a run

Some spiders return a different part of the chain every week, and
never all of it. In the 10 runs we measured, 225 of the 3,500 spiders
with stable IDs and at least 50 features never listed 95% of the IDs
they listed across the 10 runs, and 115 more did so in only one to
three runs. Examples are `moneygram` (17 to 80% per run), `fedex` (33
to 93%), `credit_agricole` (1 to 50%), `timpson_group` (13 to 86%) and
`avis` (21 to 51%). These are typically spiders for large networks
that query a store locator around many points, and lose a different
share of the queries each week.

The design handles them safely: a spider without complete runs never
lets a feature count as gone, so it produces no deletion suggestions.
Its features still benefit from the merge, since the union of its
partial runs is much closer to the whole chain than any single run.

We flag such spiders, because they are worth fixing upstream: a spider
whose runs were complete in less than a quarter of the window gets
`thrashing` in its spider counts and in `spider-stats.parquet`, and a
WARN line in `summarize_spider_churn`. The list is also a ready-made
set of bug reports for ATP.

Some spiders in that count have a constant share across runs, for
example `seven_eleven_ph` at 20% every week. That pattern points to
IDs that change every few weeks, not to partial runs; the rule for
ID scheme changes in section 4 handles these, and they should not be
flagged as thrashing once it does.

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
every run. We traced two causes in ATP's code and data:

- **No branch ID.** ATP computes a feature's ID from its `ref`, and
  when a spider has no `ref`, it uses a random UUID instead
  (`compute_hash` in `locations/exporters/geojson.py`). Such spiders
  set `no_refs = True`; 86 of the unstable spiders in the latest run
  are of this kind, among them `sok_tr`, `dino_pl`, `ampm_us` and
  `omniva`.
- **Branch IDs that the source renumbers.** 38 spiders take `ref` from
  a record ID that the chain's website regenerates on every import.
  `cumberland_farms_us` and `eg_america_us`, for example, shift all
  their IDs by exactly 12,394 each week.

These spiders are easy to recognize: the size of the run stays the
same, but almost no IDs carry over. Rather than ask ATP to change its
IDs, the merge gives such spiders a key of its own:

- **A key from position and category.** For a spider whose IDs don't
  carry over, the merge identifies a feature by its position, rounded
  to 5 decimal places (about 1 m), and its main category, such as
  `amenity=bank` or `amenity=atm`. A bank and an ATM of the same
  spider at the same place stay apart, while the same bank seen in two
  runs becomes one feature.
- **It works.** Between the runs of 2026-11-14 and 2026-11-21, 96.5% of
  the features of unstable spiders found their counterpart by this
  key. As a check on spiders with stable IDs, two features with the
  same ATP ID also had the same key 99.0% of the time. Over all 10
  runs, a similar key of position and name made 122 of 124 unstable
  spiders stable (at least 95% of features kept from week to week).
- **Several features with one key.** Within one run, some features
  share position and category: antennas at one radio site
  (`rsm_rrf_nz`), graves, the charge points of a charging station, or
  ATMs at a branch. The merge numbers them within their key, so that
  three ATMs in one run match three in the next. If the number goes
  down, the merge can't tell which one went, so such a group never
  produces a deletion suggestion, only a smaller count.
- **Decided per spider, in the first pass.** The first pass of the
  merge counts the overlap between runs both by ATP ID and by the
  position key. A spider uses the position key if its IDs carry over
  poorly (less than 80% between runs of similar size) and the
  position key does clearly better. Its rows are then sorted by the
  new key before the second pass; unstable spiders are small (all of
  them together have about half a million features), but the
  external sorter keeps even a large one within bounded memory.

The position key also covers spiders that switch to a new ID scheme
once. `japan_post_jp` kept only 43,696 of its 128,340 IDs from one
week to the next; without care, the old IDs would linger for six
months as copies of the same post offices (the 10-week merge has
275,800 IDs for it, against 167,322 in its latest run). As a
fallback for spiders whose positions move as well, the merge drops a
spider's older history and starts afresh when a run lists at least
80% as many features as the spider has live IDs, but shares less than
half of them, by either key.

### 5. Spiders that were removed, and licences

The spiders file of the latest run says which spiders still exist.
Features of spiders that ATP removed are dropped, as they are today.
A removed or renamed spider's features are never taken as closed
places. Licences can change, so the latest `dataset_attributes` of a
spider decide whether any of its features may be used for OSM, as
`is_usable_for_osm()` does today.

### 6. Using the history in conflation and edits

- **A feature counts as gone** when it has been missing for at least
  D days (we would start at 21), and at least 2 complete runs of its
  spider have left it out since it was last seen. Both conditions
  must hold.
- **Matching** uses every feature in the window that hasn't gone.
  Features that a partial run missed still match their OSM
  counterparts, so these no longer become deletion candidates.
- **Additions and corrections** (creating a missing place, fixing a
  phone number or opening hours) come only from features in the
  spider's latest complete run. Older versions are good evidence that
  a place exists, but not of its current details, and a place that
  closed in the meantime shouldn't be suggested as new.
- **Deletions** can then use the strongest signal we know of: an ATP
  feature that a spider listed for some time, that has since gone by
  the rule above, and that matched an OSM feature
  while it was listed. A branch that a spider never listed gives no
  deletion. This is "disappearance, not absence" from the
  deletion-signals note. The other safeguards that note proposes,
  such as checks for OSM duplicates and second opinions from other
  open data, still apply on top.

### 7. The merge step

The merge doesn't need anything from OpenStreetMap: complete runs, ID
scheme resets and thrashing spiders are all decided from ATP's IDs.
So it can run at the very start of the pipeline, in `fetch_inputs`,
while the OSM planet downloads, which takes about 28 minutes today.
In that time, a sub-step `fetch_inputs.atp_history`:

1. lists the ATP runs of the last six months, and downloads their
   snapshots from the internal bucket into the workdir;
2. converts any run whose snapshot is missing or not usable, usually
   just the newest one, and uploads it;
3. merges the snapshots into a single file,
   `alltheplaces.merged.parquet`, still sorted by spider and ID;
4. deletes the snapshots and ATP's zip from the workdir, and the
   snapshots that are no longer needed from the bucket.

The merged file has the same layout as a snapshot, with the history
columns added (`first_seen`, `last_seen`,
`complete_runs_since_last_seen`), and a spiders file with each
spider's history: which runs were complete, whether it is keyed
by ATP's IDs or by position and category, when it was last reset, and whether it is thrashing. It is
about 3 to 3.5 GB, and handy for debugging: one can open it and see
exactly what the pipeline believed about a spider.

The merge works one spider at a time, with a thread pool:

- **One task per spider.** Because the snapshots are sorted by spider
  first, each spider's rows form one contiguous range in every
  snapshot, and the spiders file says where. A task opens a Parquet
  reader on that range in each snapshot, and merges them by ID. The
  readers work in batches of about 1,000 rows, so a task holds one
  batch per snapshot, however large the spider is. The largest
  spiders have close to 4 million features (`best_vlg_addresses_be`,
  `fi_ryhti_addresses`); none of them is ever held in memory at once.
  Each task writes its spider to a temporary file, and the files are
  joined in spider order.
- **Two passes per spider.** Deciding which runs were complete, and
  whether the spider changed its ID scheme, needs statistics over all
  of the spider's runs before any feature can be judged. So each task
  merges twice. The first pass reads only the ID column and counts,
  for every pair of runs, how many IDs both have: about 26 × 26
  counters, from which the complete runs and any reset follow. The
  second pass reads all columns, applies the rules and writes the
  result. Reading the ID column alone is cheap, since Parquet stores
  columns separately.
- **Spiders decided up front.** Whether a spider still exists, may be
  used for OSM (`dataset_attributes`), or is held back comes from the
  newest spiders file. A spider that is out gets a row in the spiders
  file, with its counts, but no features.

### 8. What changes in `import_atp`

Today, `import_atp` reads the spiders' GeoJSON files out of ATP's zip
with a Rayon thread pool, one spider per task. Each task reads its
file line by line, turns each feature into a `Place`, and sends it
down a channel to a single writer thread. The writer external-sorts
all places by location and writes `alltheplaces.parquet`, along with
the side files for nondescript phones, emails and websites, brand
domains and spider counts. Only two things look at a whole spider
before its features are sent on: the test for Google Maps camera
positions, which only tallies counts, and the datum check for
mainland China, which holds back the spider's features in China in
memory until it has seen them all.

The new design keeps that shape, and only the source changes:

- **One task per spider, as today**, but each task reads one
  contiguous range of the merged file instead of a GeoJSON file in
  the zip. That is a single Parquet reader per task.
- **The China buffer can go.** The datum check needs OSM, so it stays
  in `import_atp`. It votes one feature at a time: for each feature in
  mainland China, it looks for OSM features of the same brand near
  each of the three possible positions. So a task can read its
  spider's range twice: first to cast the votes, reading only the
  position and brand tags, then to convert positions while it sends
  the features on. Today's in-memory buffer for a spider's features
  in mainland China then disappears. Spiders without features in
  China need only one pass.
- **Everything after the channel stays.** The writer thread, the
  external sort by location, `alltheplaces.parquet` and the side files
  work as before. `alltheplaces.parquet` gains the history columns,
  and the spider counts gain each spider's history.
- **Parsing moves to the converter.** Today `make_place` parses a line
  of GeoJSON. In the new design the converter parses GeoJSON once per
  ATP run, and `import_atp` builds a `Place` from a row of tags and a
  geometry. The rules in `make_place` (which features have a usable
  kind and geometry) stay, but take their input from the row.
- **The fallback goes away.** The fallback files of
  `alltheplaces.fallbacks/`, and the code that fetches them, are no
  longer needed: an older run of a broken spider is simply one of the
  snapshots in the window.

The converter works like today's `import_atp`: one task per spider,
reading the zip. Each task sorts its spider's features by ID with the
existing external sorter, so that large spiders spill to disk instead
of filling memory, and writes them to a temporary file; the files are
then joined in spider order into the snapshot.

### 9. Disk, memory and file layout

**Disk.** The snapshots are read from local files, not straight from
S3. Reading from S3 would mean a range request per Parquet page, about
a million requests per pass, or several megabytes of read-ahead per
column and reader, which would cost gigabytes of memory. According to
[PRODUCTION.md](../PRODUCTION.md), a run peaks at about 172 GB of disk
during `import_osm`, on a volume of 220 to 250 GB. While the planet
(about 90 GB) and the snapshots (about 70 GB) download side by side,
the workdir holds about 160 GB, below that peak. By the time
`import_osm` starts, the snapshots are deleted and only the merged
file is left.

**Memory.** The Parquet files are read with the synchronous reader of
the `parquet` crate (`ParquetRecordBatchReader`), which pulls one page
at a time from the file. For each column it reads, it holds about one
compressed and one decompressed page, plus the current batch. The
asynchronous reader would instead load whole column chunks of a row
group, which with 26 snapshots and several threads would quickly
exhaust memory. So the layout below keeps pages small, and lets row
groups be large:

| setting | value | why |
| --- | --- | --- |
| rows per row group | about 1 million (about 65 MB) | small footer, good compression; readers find a spider through the page index, not through row groups |
| data page size | 64 KiB, at most about 20,000 rows | the setting that bounds a reader's memory |
| dictionary encoding | only for `spider` and tag keys | a dictionary page stays in memory for a whole column chunk; for IDs, tag values and geometry it would be large and useless |
| page index | on (the writer's default) | lets a reader skip to a spider's first page |
| batch size when reading | about 1,000 rows | |

With about five leaf columns, a reader then needs about 2 MB: 64 KB
compressed and about 256 KB decompressed per column, plus a batch of
about 0.6 MB. A merge task with 26 snapshots needs about 50 to 60 MB,
and 8 tasks at once about 450 MB, whatever the size of the spiders.
The first pass, which reads only IDs, needs a fraction of that, and
`import_atp`, with one reader per task, needs very little. These
figures are estimates from how the reader works; step 1 of the plan
measures them.

## Plan

Each step is a separate pull request, with its own tests, and each
leaves the pipeline working.

1. **Snapshot format and converter.** Define the features and spiders
   files (documented in `docs/outputs/`), with the version stamps and
   the layout above, and write a converter from an ATP `output.zip` to
   them. Measure the peak memory of reading the largest spider from
   26 snapshots at once.
2. **Keep the snapshots in order.** In `fetch_inputs`, alongside the
   planet download, list the ATP runs of the last six months, download
   their snapshots from the internal S3 bucket, and convert and upload
   any run whose snapshot is missing or not usable (wrong format, or
   written by a bad release). If an old ATP run can't be fetched, the
   window gets shorter and a warning is logged.
3. **Merge.** Merge the snapshots, one task per spider in two passes,
   into `alltheplaces.merged.parquet`, with the rules for complete
   runs, the position key for spiders with unstable IDs, ID scheme
   resets and thrashing spiders. Then
   delete the local snapshots and the unneeded ones in the bucket. The
   rules are tested on their own, with small hand-made snapshots.
4. **Feed `import_atp` from the merged file.** Replace the reading of
   the zip with one task per spider over the merged file, build
   `Place`s from its rows, replace the China buffer with two passes,
   and add the history columns to `alltheplaces.parquet` and the spider
   counts. Remove the whole-spider fallback (`fallback.rs`).
   `spider-stats.parquet` gains each spider's history.
5. **Conflate and edits.** Carry `last_seen` and
   `complete_runs_since_last_seen` into `conflated.parquet`. Limit additions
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
- On the six-month history: how the thresholds (95% for complete runs,
  D = 21 days and 2 complete runs, the reset rule) change the counts,
  and how long a real closure takes to show up.

## Costs

- **Storage:** about 2.6 GB per snapshot with all tags, so about
  70 GB for six months of weekly runs, in the internal bucket.
- **Disk during a run:** about 160 GB while the planet and the
  snapshots download, below today's peak of 172 GB; afterwards only
  the merged file, about 3 to 3.5 GB.
- **Time:** converting one run takes a few minutes, and the first
  run converts about 26, about an hour. The download, conversion and
  merge run while the planet downloads, so in a normal week they
  shouldn't make the pipeline slower.
- **Size of the merged input:** the merge has 1.18 times as many
  features as the latest week for spiders with stable IDs.
- **Delay:** a real closure becomes a deletion suggestion only after
  D days and two complete runs, about three weeks with today's weekly
  schedule. For deletions this is a good
  trade: a late suggestion costs little, while a wrong one costs a
  mapper's trust.

## Open questions

- Are six months, 95%, 21 days and 2 complete runs the right numbers? The evaluation should
  tell.
- Is a quarter of the window the right bar for flagging a spider as
  thrashing?
- How should a spider that is renamed keep its history? It is rare,
  so the first version simply starts the new name afresh.
- Some chains reuse branch IDs for new branches. The merge would then
  treat a closed and a new branch as one. A change of position by more
  than some distance between versions could flag this.
- ATP could make partial runs easier to spot, for example with a
  statistic marking runs that lost requests. The deletion-signals note
  lists such suggestions; this design doesn't depend on any of them.
