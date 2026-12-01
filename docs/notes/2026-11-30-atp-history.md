# Tentative design: remembering AllThePlaces across weeks

**Status:** tentative design, open for discussion; nothing is
implemented yet. Tracking issue:
[#1093](https://github.com/brawer/osmdiffs/issues/1093).

## Summary

Each week, AllThePlaces runs thousands of scrapers, and each scraper
publishes a list of a chain's branches. Many of these lists come out
incomplete in a given week, usually without any error being reported.
Today osmdiffs looks only at the latest week, so a branch that a
scraper happened to miss looks as if it had closed. This is the main
reason why our first attempt at suggesting deletions for
OpenStreetMap was too imprecise to publish.

We propose to keep the AllThePlaces runs of the last six months, and
to merge them on every run of the osmdiffs pipeline. A branch then counts as present
if any recent run listed it. It counts as gone only after its scraper
has stopped listing it for some weeks, in runs that we know to be
complete. Branches that have gone are remembered for a while longer,
so that a deletion suggestion doesn't vanish just because nobody has
acted on it yet.

We tested the idea on 10 real weekly runs. The IDs that AllThePlaces
gives its features stay the same from week to week for about 96% of
scrapers, and for most of the rest we can build a stable key of our
own. Merging the runs recovers most of what partial runs drop.

## Background

### What osmdiffs does

[OpenStreetMap](https://www.openstreetmap.org/) (OSM) is a map that
volunteers edit. It has tens of millions of shops, restaurants, bank
branches, post boxes and other places, and no automatic way of
learning when one of them closes, moves or changes its opening hours.

[AllThePlaces](https://www.alltheplaces.xyz/) (ATP) is an open data
project that runs a scraper, called a *spider*, for each chain's store
locator: one for REWE supermarkets in Germany, one for Walgreens
pharmacies in the US, one for Japan Post, and some 5,800 more. Once a
week, ATP runs all spiders and publishes their output as one zip file
of GeoJSON: about 3 GB compressed, with 40 million features.

osmdiffs compares the two each week. It pairs each ATP feature with
the OSM feature that describes the same place (*conflation*), and
from the differences it suggests edits to OSM: a phone number that
OSM lacks, opening hours that changed, a branch that is missing from
the map. People review these suggestions before anything reaches OSM;
see the [edits.parquet plan](2026-11-23-edits-parquet.md).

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
explains what went wrong.

### The problem: partial runs

The core of the problem is a base rate. Perhaps 2 to 5% of shops
close in a year, so in any one week only a tiny fraction of a chain's
branches has closed. If a spider misses even a few percent of the
branches in a week, the branches it missed far outnumber the ones
that closed, and most "missing" branches are mistakes.

Spiders miss branches often. A chain's website may answer some
requests with HTTP 503 errors (server overloaded) and others
normally; a spider that searches a grid of locations may time out in
some cells; a site may block the scraper halfway through. The result
is output that looks plausible but lacks part of the chain.

osmdiffs already handles the extreme case. When a spider crashes, or
returns fewer than half the features of its last healthy run, we use
that older run's file instead
([#1010](https://github.com/brawer/osmdiffs/issues/1010),
[`fallback.rs`](../../src/pipeline/atp/fallback.rs)). That decision is
all or nothing for the whole spider, and it misses the common case of
a run that lost 10 to 60% of its features.

### How common partial runs are

We converted the 10 weekly ATP runs from 2026-09-19 to 2026-11-21, and
followed each feature across them by its ID.

- **Partial runs are common, and mostly silent.** Of the spiders whose
  IDs are stable (see [section 4](#4-spiders-whose-ids-arent-stable)),
  342 had at least one week with fewer than 80% of their highest
  weekly count. Of those 1,058 short weeks, 696 reported **zero
  errors** in ATP's own statistics (`_results.json`).
- **Examples:**

  | spider | features per week | errors reported | features seen in any of the 10 weeks |
  | --- | --- | --- | ---: |
  | `walgreens` | 2,714 to 7,986 | 0 every week | 7,988 |
  | `rewe_de` | 1,514 to 4,031 | 0 to 1,255 | 4,233 |
  | `inditex` | 1,006 to 3,892 | 4 to 702 | 3,956 |

  The latest run of `walgreens` has 2,714 features. Taken alone, it
  would make about 5,000 open Walgreens look closed.
- **So ATP's error counts can't tell a complete run from a partial
  one.** The spider's own features, compared with its recent history,
  can.

## Why this matters for osmdiffs

- **Deletion suggestions depend on it.** Without a way to tell "the
  spider missed it this week" from "the chain stopped listing it",
  every deletion suggestion is a guess. The deletion-signals note
  lists "disappearance, not absence" as the second most useful signal,
  and this design provides it.
- **Conflation becomes steadier.** Today, every partial run turns
  thousands of matched OSM features into deletion candidates, and back
  the week after. `conflated.parquet`, the maps and
  `spider-stats.parquet` swing with it, and so do the warnings of
  `summarize_spider_churn`.
- **A general mechanism replaces a special case.** The whole-spider
  fallback becomes one instance of the same rule.

## The design

### Overview and terms

Every week, the osmdiffs pipeline will:

1. convert the newest ATP run into a compact, sorted **snapshot**,
   and keep the snapshots of the last six months in our internal S3
   bucket;
2. **merge** all snapshots into one file, which holds every feature
   seen in the six months, in its newest version, with the dates it
   was first and last seen;
3. use that file, instead of ATP's zip, as the input of conflation.

All of this happens in osmdiffs, after ATP has published its run.
Nothing changes in the AllThePlaces pipeline, and no ATP spider needs
to change. Wherever this note says "the pipeline", it means the
osmdiffs pipeline.

Terms used below:

- A run of a spider is **complete** if it lists nearly all the
  features the spider is known to have
  ([section 3](#3-complete-and-partial-runs)).
- A feature has **gone** if complete runs have stopped listing it for
  some time ([section 5](#5-when-a-feature-has-gone)).
- A feature is **live** if some run in the window listed it, and it
  hasn't gone.
- A **tombstone** is the record that the merge keeps of a feature
  that has gone ([section 5](#5-when-a-feature-has-gone)).

### 1. A snapshot of each ATP run

ATP gives every feature an `id`: the base64 SHA-1 hash of the
feature's `ref` (the chain's own branch ID) followed by the spider's
name. For example, REWE branch 540594 has the ID
`b64(sha1("540594rewe_de"))`. So the ID is exactly as stable as the
chain's branch IDs. [Section 4](#4-spiders-whose-ids-arent-stable)
deals with spiders where that isn't enough.

For each ATP run, we write two files:

- **Features**, sorted by spider and then by ID: one row per feature,
  with the ID, all of ATP's tags and the geometry, as GeoParquet. We
  keep every tag, not only those osmdiffs uses today, so that a change
  to our matching or edits never forces us to convert old runs again.
  On 29 million of the 40 million features of the run of 2026-11-21,
  with all tags in a Parquet map and zstd compression, this took
  about 65 bytes per feature: about 2.6 GB per run, a little less than
  ATP's zip.
- **Spiders**: one row per spider in the run, including those that
  crashed or produced nothing. It holds the spider's feature count,
  ATP's reported errors, its `dataset_attributes` (the licence and
  attribution it declares), the time ATP collected it, and where its
  rows start and end in the features file, so that a reader can jump
  straight to one spider. Under 1 MB per run.

The files are stored in our internal S3 bucket (`INTERNAL_S3_*`, see
[PRODUCTION.md](../PRODUCTION.md)), named by ATP's run ID. In our
experiment, converting a run took about 2.5 minutes on 4 cores.

**The osmdiffs pipeline keeps the snapshots in order by itself.**
There is no separate backfill tool. Each run of the osmdiffs pipeline
lists the ATP runs of the
last six months in ATP's `history.json`, which goes back to 2021, and
converts every run that has no usable snapshot in the bucket. Usually
that is just the newest one. The very first run, or a run after a
format change, converts all of them (about 26 today), which takes
about an hour once. A run that fails partway keeps the snapshots it
finished, so the next one picks up where it stopped.

**Every snapshot says what made it.** Each file carries, in its
Parquet key-value metadata:

- `osmdiffs_version`: the release and git commit of osmdiffs that
  wrote it, for debugging;
- `snapshot_format`: a number that we raise whenever the content or
  layout of the files changes;
- the ATP run ID, and the size and SHA-256 of the `output.zip` it
  came from.

A snapshot is usable only if its `snapshot_format` is the current one
and its `osmdiffs_version` isn't on a short list, kept in the code, of
releases known to have written bad snapshots. Otherwise osmdiffs
converts that run again and replaces the file. So fixing a bug in the
converter means raising the format number or listing the bad release;
the next osmdiffs run then repairs the history. A separate format
number is better than rebuilding on every new release, because most
releases don't touch the snapshots, and rebuilding all of them on
every run would waste an hour.

**Old snapshots are deleted.** After a successful merge, osmdiffs
deletes the snapshots that are no longer needed from the bucket:
those of ATP runs older than six months, those it just replaced, and
leftovers of interrupted uploads. Deleting only after the merge has
succeeded means that a failed run never loses data that the next run
needs.

### 2. Merging the snapshots

Every snapshot is sorted the same way, so osmdiffs can read them
all side by side and merge them in one streaming pass, like merging
sorted card decks (a *k-way merge*). Memory stays small, however large
the files are. For each feature, the merge keeps its newest version
and adds:

- `first_seen` and `last_seen`: the start times of the ATP runs in
  which the feature first and last appeared;
- `complete_runs_since_last_seen`: how many complete runs of the
  spider have not listed the feature since then.

The window is defined in days (183, half a year), not as a number of
runs, because ATP might not always run weekly. It only needs to span
outages and partial runs: of the outages up to 2026-11-14 that ended
within 26 weeks, 88% ended within 4 weeks (#1010). How long a
deletion suggestion can wait for review doesn't depend on the window,
thanks to tombstones ([section 5](#5-when-a-feature-has-gone)).

**Time, not run counts.** Every rule in this design is stated in days,
with one exception: a minimum number of complete runs that must agree
before we believe that a feature has gone. That number isn't an
assumption about ATP's schedule, but an amount of evidence. One
complete run that lacks a branch could still be an accident; two
independent ones are much less likely to be. If ATP ran daily, the
rule in days would decide; if it ran monthly, the run count would.
Either way, the rule stays meaningful.

[Where the merge runs](#where-the-merge-runs) describes how it fits
into the osmdiffs pipeline.

### 3. Complete and partial runs

A run of a spider is **complete** if it lists at least 95% of the
spider's live features. Runs that aren't complete still contribute
the features they have, but they say nothing about the features they
lack: they neither confirm those features nor count against them.

The comparison is with all live features, not with the previous
complete run. Otherwise, a spider whose first run in the window
happened to be partial would set a low bar that every later partial
run clears.

This needs nothing from ATP beyond the features themselves, and it
catches the silent partial runs above. The threshold of 95% is a
starting point, to be tuned (see [Evaluation](#evaluation)).

**Spiders that never complete a run.** Some spiders return a
different part of the chain every week, and never all of it. In our
10 runs, 225 of the 3,500 spiders with stable IDs and at least 50
features never listed 95% of what they listed across the 10 runs, and
115 more managed it in only one to three runs. Examples:

| spider | share of its features listed per run |
| --- | --- |
| `moneygram` | 17 to 80% |
| `fedex` | 33 to 93% |
| `credit_agricole` | 1 to 50% |
| `timpson_group` | 13 to 86% |
| `avis` | 21 to 51% |

These are typically spiders for large networks that query a store
locator around many points, and lose a different share of the queries
each week. The design handles them safely: without complete runs, no
feature of the spider ever counts as gone, so it produces no deletion
suggestions. Its features still benefit from the merge, because the
union of its partial runs is much closer to the whole chain than any
single run.

Such spiders are worth fixing upstream, so we flag them. A spider
whose runs were complete in less than a quarter of the window gets
`thrashing` in its spider counts and in `spider-stats.parquet`, and a
warning in `summarize_spider_churn`.

Some spiders in that count list the same share in every run, for
example `seven_eleven_ph` at 20%. That points to IDs that change
every few weeks, not to partial runs; the position key of
[section 4](#4-spiders-whose-ids-arent-stable) handles these, and they
shouldn't be flagged as thrashing once it does.

### 4. Spiders whose IDs aren't stable

The merge only works if a feature keeps its ID from one run to the
next. We measured how many IDs a spider keeps from one week to the
next, on pairs of weeks in which its size changed by at most 5%:

| median share of IDs kept | spiders | features |
| --- | ---: | ---: |
| 99% or more | 4,731 | 39.7 million |
| 95 to 99% | 97 | 0.65 million |
| 80 to 95% | 27 | 0.10 million |
| 20 to 80% | 21 | 0.19 million |
| under 20% | 162 | 0.64 million |

The spiders at the bottom give their features new IDs in nearly every
run. We found two causes in ATP's code and data:

- **No branch ID.** When a feature has no `ref`, ATP uses a random
  UUID in its place (`compute_hash` in
  `locations/exporters/geojson.py`), so the ID changes on every run.
  Spiders without refs declare `no_refs = True`; 86 of the unstable
  spiders in the latest run are of this kind, among them `sok_tr`,
  `dino_pl`, `ampm_us` and `omniva`.
- **Branch IDs that the source renumbers.** 38 spiders take `ref` from
  a record ID that the chain's website regenerates on every import.
  `cumberland_farms_us` and `eg_america_us`, for example, shift all
  their IDs by exactly 12,394 each week.

Such spiders are easy to recognize: the size of their runs stays the
same, but almost no IDs carry over. So that osmdiffs doesn't depend on any
change in ATP (but see [Ideas for AllThePlaces](#ideas-for-alltheplaces)),
the merge gives these spiders a key of its own:

- **A key from position and category.** The merge identifies such a
  spider's features by position, rounded to 5 decimal places (about
  1 m), and main category, such as `amenity=bank` or `amenity=atm`. A
  bank and an ATM of the same spider at the same place stay apart,
  while the same bank in two runs becomes one feature.
- **It works.** Between the runs of 2026-11-14 and 2026-11-21, 96.5%
  of the features of unstable spiders found their counterpart by this
  key. As a check on spiders with stable IDs: two features with the
  same ATP ID in both weeks also had the same key 99.0% of the time.
  Over all 10 runs, a similar key of position and name made 122 of 124
  unstable spiders stable (at least 95% of features kept from week to
  week).
- **Several features with one key.** Within one run, some features
  share position and category: antennas at one radio site
  (`rsm_rrf_nz`), graves, the charge points of a charging station, or
  ATMs at a bank branch. The merge numbers them within their key, so
  that three ATMs in one run match three in the next. If the number
  goes down, the merge can't tell which one went, so such a group
  never produces a deletion suggestion, only a smaller count.
- **Decided per spider.** The merge counts the overlap between runs
  both by ATP ID and by position key. A spider uses the position key
  if fewer than 80% of its IDs carry over between runs of similar size
  and the position key does clearly better.

The position key also covers spiders that switch to a new ID scheme
once. `japan_post_jp` kept only 43,696 of its 128,340 IDs from one
week to the next. Without care, the old IDs would linger for six
months as copies of the same post offices: the 10-week merge has
275,800 IDs for it, against 167,322 in its latest run. As a fallback
for spiders whose positions change too, the merge drops a spider's
older history and starts afresh when a run has at least 80% as many
features as the spider has live ones, but shares less than half of
them by either key.

### 5. When a feature has gone

A feature has **gone** when both of these hold:

- it has been missing for at least D days (we would start at 21);
- at least 2 complete runs of its spider have left it out since it
  was last seen.

**Tombstones.** A deletion suggestion may wait months for a mapper. If
the merge forgot a gone feature as soon as its `last_seen` left the
six-month window, the OSM place would turn back into one the spider
never listed, and its deletion suggestion would silently disappear,
although the evidence only grows stronger with time. So the merge
keeps a **tombstone** for every gone feature: a row in the merged
file, marked `gone`, with its key, position, category, brand tags,
`first_seen` and `last_seen`.

The next week, the merge reads the tombstones of the previous merged
file as one more input. They are sorted the same way as the
snapshots, so they are simply one more deck in the k-way merge. A
tombstone is dropped when:

- the feature appears again in a run, which also undoes a mistaken
  "gone";
- ATP removes the spider;
- it reaches an age limit, for example two years after `last_seen`,
  so that the tombstones can't grow forever.

Tombstones are stored in the internal bucket, with the same version
stamps as the snapshots. If they are missing or unusable, the merge
logs a warning and starts without them; it then forgets only the
features that went more than six months ago.

### 6. Spiders that were removed, and licences

The newest spiders file says which spiders still exist. Features and
tombstones of spiders that ATP removed are dropped, as today. A
removed or renamed spider's features never count as closed places.
Licences can change, so a spider's newest `dataset_attributes` decide
whether any of its features may be used for OSM, as
`is_usable_for_osm()` does today.

### 7. Using the history in conflation and edits

- **Matching** uses every live feature. Features that a partial run
  missed still match their OSM counterparts, so these no longer become
  deletion candidates.
- **Additions and corrections**, such as creating a missing place or
  fixing a phone number or opening hours, come only from features in
  the spider's latest complete run. Older versions are good evidence
  that a place exists, but not of its current details, and a place
  that closed in the meantime shouldn't be suggested as new.
- **Deletions** can use the strongest signal we know of: a feature
  that a spider listed for some time, that has since gone, and that
  matched an OSM feature while it was listed. Conflation matches
  tombstones to OSM like other features, so this holds for as long as
  the tombstone lasts. A branch that a spider never listed gives no
  deletion; this is "disappearance, not absence" from the
  deletion-signals note. The other safeguards proposed there, such as
  checks for OSM duplicates and second opinions from other open data,
  still apply on top, and each suggestion can say since when the
  branch has been gone.

## Implementation

### Where the merge runs

The merge doesn't need anything from OpenStreetMap: complete runs,
keys, resets, thrashing spiders and tombstones are all decided from
ATP's data. So it can run at the very start of the osmdiffs pipeline, in
`fetch_inputs`, while the OSM planet downloads (about 28 minutes
today). In that time, a sub-step `fetch_inputs.atp_history`:

1. lists the ATP runs of the last six months, and downloads their
   snapshots and the latest tombstones from the internal bucket into
   the workdir;
2. converts any run whose snapshot is missing or not usable (usually
   just the newest one), and uploads it;
3. merges snapshots and tombstones into one file,
   `alltheplaces.merged.parquet`, still sorted by spider and key, and
   uploads the new tombstones;
4. deletes the snapshots and ATP's zip from the workdir, and the
   snapshots that are no longer needed from the bucket.

The merged file has the same layout as a snapshot, with the history
columns added. Its spiders file holds each spider's history: which
runs were complete, whether it is keyed by ATP's IDs or by position
and category, when its history was last reset, and whether it is
thrashing. The file is about 3 to 3.5 GB, and handy for debugging:
it shows exactly what osmdiffs believed about each spider.

The merge works one spider at a time, with a thread pool:

- **One task per spider.** Each spider's rows form one contiguous
  range in every snapshot, and the spiders file says where. A task
  opens a Parquet reader on that range in each snapshot and in the
  tombstones, and merges them. The readers work in batches of about
  1,000 rows, so a task holds one batch per input, however large the
  spider is. The largest spiders have close to 4 million features
  (`best_vlg_addresses_be`, `fi_ryhti_addresses`); none of them is ever
  held in memory at once. Each task writes its spider to a temporary
  file, and the files are then joined in spider order.
- **Two passes per spider.** Which runs were complete, which key to
  use, and whether to reset all depend on statistics over all of the
  spider's runs, so they must be known before any feature can be
  judged. The first pass reads only the ID, position and category
  columns, and counts for every pair of runs how many features both
  have, by ATP ID and by position key: two tables of about 26 × 26
  counters. The second pass reads all columns, applies the rules and
  writes the result. If the spider uses the position key, its rows
  are first sorted by that key with the existing external sorter.
  Spiders that need this are small (about half a million features
  together), but the external sorter keeps even a large one within
  bounded memory.
- **Spiders decided up front.** Whether a spider still exists, may be
  used for OSM (`dataset_attributes`), or is held back comes from the
  newest spiders file. A spider that is out gets a row in the spiders
  file, with its counts, but no features.

### What changes in `import_atp`

Today, `import_atp` reads the spiders' GeoJSON files out of ATP's zip
with a Rayon thread pool, one spider per task. Each task reads its
file line by line, turns each feature into a `Place`, and sends it
down a channel to a single writer thread. The writer external-sorts
all places by location and writes `alltheplaces.parquet`, along with
side files for nondescript phones, emails and websites, brand domains
and spider counts. Only two things look at a whole spider before its
features are sent on: the test for Google Maps camera positions,
which only tallies counts, and the datum check for mainland China,
which holds back the spider's features in China in memory until it
has seen them all.

The new design keeps that shape; only the source changes:

- **One task per spider, as today**, but each task reads one
  contiguous range of the merged file instead of a GeoJSON file in the
  zip: a single Parquet reader per task.
- **The China buffer can go.** The datum check needs OSM, so it stays
  in `import_atp`. It votes one feature at a time: for each feature in
  mainland China, it looks for OSM features of the same brand near
  each of the three possible positions. So a task can read its
  spider's range twice: first to cast the votes, reading only the
  position and brand tags, then to convert positions while it sends
  the features on. Spiders without features in China need only one
  pass.
- **Everything after the channel stays.** The writer thread, the
  external sort by location, `alltheplaces.parquet` and the side files
  work as before. `alltheplaces.parquet` gains the history columns and
  the `gone` flag, and the spider counts gain each spider's history.
- **Parsing moves to the converter.** Today `make_place` parses a line
  of GeoJSON. In the new design, the converter parses GeoJSON once per
  ATP run, and `import_atp` builds a `Place` from a row of tags and a
  geometry. The rules in `make_place` (which features have a usable
  kind and geometry) stay, but take their input from the row.
- **The fallback goes away.** The fallback files in
  `alltheplaces.fallbacks/`, and the code that fetches them, are no
  longer needed: an older run of a broken spider is simply one of the
  snapshots.

The converter works like today's `import_atp`: one task per spider,
reading the zip. Each task sorts its spider's features by ID with the
existing external sorter, so that large spiders spill to disk instead
of filling memory, and writes them to a temporary file. The files are
then joined in spider order into the snapshot.

### Disk, memory and file layout

**Disk.** The snapshots are read from local files, not straight from
S3. Reading from S3 would take a range request per Parquet page,
about a million requests per pass, or several megabytes of read-ahead
per column and reader, which would cost gigabytes of memory. According
to [PRODUCTION.md](../PRODUCTION.md), a run peaks at about 172 GB of
disk during `import_osm`, on a volume of 220 to 250 GB. While the
planet (about 90 GB) and the snapshots (about 70 GB) download side by
side, the workdir holds about 160 GB, below that peak. By the time
`import_osm` starts, the snapshots are gone and only the merged file
is left.

**Memory.** The Parquet files are read with the synchronous reader of
the `parquet` crate (`ParquetRecordBatchReader`), which pulls one page
at a time from the file. For each column it reads, it holds about one
compressed and one decompressed page, plus the current batch. The
asynchronous reader would instead load whole column chunks of a row
group, which with 26 snapshots and several threads would soon exhaust
memory. So the layout keeps pages small, and lets row groups be large:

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
The first pass, which reads only a few columns, needs a fraction of
that, and `import_atp`, with one reader per task, needs very little.
These figures are estimates from how the reader works; step 1 of the
plan measures them.

## Plan

Each step is a separate pull request, with its own tests, and each
leaves the osmdiffs pipeline working.

1. **Snapshot format and converter.** Define the features and spiders
   files (documented in `docs/outputs/`), with the version stamps and
   the layout above, and write a converter from an ATP `output.zip` to
   them. Measure the peak memory of reading the largest spider from
   26 snapshots at once.
2. **Keep the snapshots in order.** In `fetch_inputs`, alongside the
   planet download, list the ATP runs of the last six months, download
   their snapshots from the internal bucket, and convert and upload
   any run whose snapshot is missing or not usable. If an old ATP run
   can't be fetched, the window gets shorter and a warning is logged.
3. **Merge.** Merge snapshots and tombstones, one task per spider in
   two passes, into `alltheplaces.merged.parquet`, with the rules for
   complete runs, the position key, resets, thrashing spiders and
   tombstones. Upload the new tombstones, then delete the local
   snapshots and the unneeded ones in the bucket. The rules are tested
   on their own, with small hand-made snapshots.
4. **Feed `import_atp` from the merged file.** Replace the reading of
   the zip with one task per spider over the merged file, build
   `Place`s from its rows, replace the China buffer with two passes,
   and add the history columns to `alltheplaces.parquet` and the
   spider counts. Remove the whole-spider fallback (`fallback.rs`).
   `spider-stats.parquet` gains each spider's history.
5. **Conflate and edits.** Carry `last_seen`, `gone` and
   `complete_runs_since_last_seen` into `conflated.parquet`. Limit
   additions and corrections to the latest complete run. Make
   deletion candidates require a gone, previously matched ATP feature.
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
- On the six-month history: how the thresholds (95% for complete
  runs, 21 days and 2 complete runs, the reset rule) change the
  counts, and how long a real closure takes to show up.

## Costs

- **Storage:** about 2.6 GB per snapshot with all tags, so about
  70 GB for six months of weekly runs, plus the tombstones, in the
  internal bucket.
- **Disk during a run:** about 160 GB while the planet and the
  snapshots download, below today's peak of 172 GB; afterwards only
  the merged file, about 3 to 3.5 GB.
- **Time:** converting one run takes a few minutes, and the very
  first run converts about 26, about an hour. Download, conversion
  and merge run while the planet downloads, so in a normal week they
  shouldn't make the osmdiffs pipeline slower.
- **Size of the merged input:** for spiders with stable IDs, the
  merge has 1.18 times as many features as the latest week.
- **Tombstones:** over our 10 weeks, a few million features of spiders
  with stable IDs went unseen for three weeks or more. Most belong to
  datasets of trees, poles and addresses, which never lead to
  deletions of shops or other places. If tombstones turn out too
  large, we could keep them only for features that matched an OSM
  element; that would need conflation to pass its matches on to the
  next week's merge.
- **Delay:** a real closure becomes a deletion suggestion only after
  21 days and two complete runs, about three weeks with today's
  weekly schedule. For deletions this is a good trade: a late
  suggestion costs little, while a wrong one costs a mapper's trust.

## Open questions

- Are six months, 95%, 21 days and 2 complete runs the right numbers?
  The evaluation should tell.
- With tombstones, the window only has to cover outages and partial
  runs. Could it be shorter, for example three months, to halve the
  storage?
- How long should tombstones last: two years, or until the OSM
  feature they match is gone?
- Is a quarter of the window the right bar for flagging a spider as
  thrashing?
- How should a renamed spider keep its history? Renames are rare, so
  the first version simply starts the new name afresh.
- Some chains reuse branch IDs for new branches. The merge would then
  treat a closed branch and a new one as the same. A change of
  position by more than some distance between versions could flag
  this.
- **Should this live in osmdiffs or in AllThePlaces?** The
  stabilization could also be done within ATP, and then every user of
  ATP's data would benefit, not just osmdiffs. On the other hand, it
  would bring a fairly big chunk of somewhat experimental code into
  ATP, whose pipeline doesn't do large-scale post-processing of this
  kind today. We think it's better to build it in osmdiffs, at least
  for now. If the design works in practice, which at this stage is a
  big if, it could later be reimplemented as a stabilization step in
  the ATP pipeline.

## Ideas for AllThePlaces

This design works with ATP's data as it is, and depends on no change
in ATP. While measuring, though, we noticed a few places where small
changes in ATP might make its IDs and runs easier to use for anyone
who follows features over time. These are tentative ideas for
discussion, not requests; ATP's maintainers know the trade-offs far
better than we do.

- **Stable IDs for features without a `ref`.** Today, `compute_hash`
  in `locations/exporters/geojson.py` falls back to a random UUID when
  a feature has no `ref`, so the feature's ID changes on every run.
  One option would be to derive the ID from the feature itself, for
  example from its position rounded to a few metres, its main
  category, and perhaps its name and address. The ID would then
  change only when the place moves or is renamed. In our 10 runs,
  this would have made about 85 spiders keep their IDs. A downside is
  that every such ID would change once, when the scheme is switched,
  and that two features with the same position, category and name
  would need some way to be told apart.
- **Branch IDs that the source renumbers.** About 38 spiders take
  their `ref` from a record ID that the chain's website seems to
  regenerate on every import; `cumberland_farms_us` and
  `eg_america_us`, for example, shift all their refs by exactly 12,394
  each week. Where the source also offers a store number or a stable
  URL slug, using that as `ref` would keep the IDs stable. Where it
  doesn't, there may be nothing to do.
- **A hint that a run was partial.** Most partial runs we saw reported
  no errors in `_results.json`. A statistic in the run's stats, for
  example the share of requests that failed or were retried until
  giving up, would help consumers tell a partial run from a complete
  one, even if it can't catch every case.
- **A note on ID stability in the documentation.** It may help
  consumers to know which spiders are expected to keep their IDs from
  run to run, for example because they set `no_refs`.

We are happy to share the measurements and the lists of affected
spiders.
