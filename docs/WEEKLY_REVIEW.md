# After a weekly run

What to check after each weekly production run, in this order, and
what to do about it. It takes about half an hour when nothing is
wrong. Most of it reads `pipeline.log`, which every run uploads to
`logs/<run-id>.log` in the internal bucket (see
[`LOGGING.md`](LOGGING.md)); the rest reads the published
[`spider-stats.parquet`](outputs/SPIDER_STATS.md) and
[`edits.parquet`](outputs/EDITS_PARQUET.md).

## Getting the log and the outputs

The internal bucket of the production runs, `osmdiffs-internal` at
Infomaniak, can be read without credentials over its Swift URL. The
S3 API with access keys doesn't work for reading it here; use `curl`:

```sh
U=https://s3.pub1.infomaniak.cloud/object/v1/AUTH_94641c761a454e58b221b309701db850/osmdiffs-internal
curl -s "$U?prefix=logs/osmdiffs-weekly-1"    # list the weekly logs, oldest first
curl -s -o pipeline.log "$U/logs/osmdiffs-weekly-1798414200.log"
head -1 pipeline.log | jq -r .fields.version  # v0.10.1
```

A weekly run's id is `osmdiffs-weekly-<Unix time of the schedule>`, so
the last entry of the list is the latest run, and the one before it
last week's. Manual reruns are named `osmdiffs-weekly-rerun-<date>`, and
the prefix above leaves them out. The first record of each log names the pipeline version.
For example, v0.10.0 is `osmdiffs-weekly-1798043400` and v0.10.1 is
`osmdiffs-weekly-1798414200`.

The published files are on the CDN. `datapackage.json` names the
current ones:

```sh
curl -s https://osmdiffs.brawer.ch/data/datapackage.json | jq -r '.resources[].path'
curl -s -O https://osmdiffs.brawer.ch/data/spider-stats-20261221-7989b8cb.parquet
```

The files of the releases that garbage collection keeps stay there
too, under their own names. The `upload_file: done` records of a run's
log give the names that run published:

```sh
jq -r 'select(.message == "upload_file: done") | .fields.s3_url' pipeline.log
```

The commands below assume the log as `pipeline.log` and the files of
this week and last week as `spider-stats.parquet` and
`spider-stats.last.parquet`, with [jq](https://jqlang.org/) and
[DuckDB](https://duckdb.org/).

## 1. Did the run finish?

- The container exited with status 0. Status 137, or an OOM kill in
  `dmesg`, means it ran out of memory; see
  [What to watch](PRODUCTION.md#what-to-watch). A killed step has no
  `end` record, so the log alone doesn't tell.
- `data/datapackage.json` on the CDN carries this week's date and
  lists `conflated`, `edits` and `spider-stats`.
- No `ERROR` records:

  ```sh
  jq -c 'select(.level == "ERROR")' pipeline.log
  ```

- The run compared its spiders with last week's: `spider_creates:
  review` and `spider_hours_contacts: review` say
  `compared_with_last_week: true`. If not, the unhealthy-spider filter
  of the edits step and the checks in step 2 did nothing this week
  ([#1124](https://github.com/brawer/osmdiffs/issues/1124)), so look
  at the spiders by hand (step 3). The warning `make_edits: not
  checking spider health` then says why in its `error` field:

  ```sh
  jq -c 'select(.fields.compared_with_last_week != null) | [.message, .fields.compared_with_last_week]' pipeline.log
  jq -c 'select(.message == "make_edits: not checking spider health") | .fields.error' pipeline.log
  ```

- Step timings are close to last week's. A step that takes twice as
  long on unchanged code is worth a look:

  ```sh
  jq -c 'select(.fields.phase == "end") | [.fields.step, .fields.elapsed_seconds]' pipeline.log
  ```

  If a step is slower, check whether it did more work or ran on a
  slower machine. More CPU time per wall second than last week means
  more work. A higher `host_steal_fraction` means the host was busier
  with its other guests. Many more `major_page_faults` mean the page
  cache was too small for the mmap'd tables:

  ```sh
  jq -c 'select(.fields.phase == "end") | [.fields.step, .fields.elapsed_seconds, ((.fields.cpu_user_seconds // 0) + (.fields.cpu_system_seconds // 0) + (.fields.children_cpu_seconds // 0)), .fields.host_steal_fraction, .fields.major_page_faults]' pipeline.log
  ```

## 2. Read the warnings

All warnings, grouped by message:

```sh
jq -r 'select(.level == "WARN") | .message' pipeline.log | sort | uniq -c | sort -rn
```

Then the ones below, with their fields:

```sh
jq -c 'select(.level == "WARN" and (.message | startswith("spider_"))) | [.message, .fields]' pipeline.log
```

| message | likely cause | what to do |
|---|---|---|
| `spider_churn: spider lost features since last week` | the spider broke at its source, or AllThePlaces fell back to an older run | Nothing for the pipeline: the edits step already leaves out such spiders (`make_edits: leaving out unhealthy spiders`). If it lasts several weeks, check whether AllThePlaces has an issue for it. |
| `spider_churn: spider's match rate dropped since last week` | positions or kinds changed in the spider | As above. Look at a few of its `missing_in_osm` rows on the map. |
| `spider_creates: brand ID that OSM doesn't use in these countries` | the spider gives its features another brand's Wikidata ID, as `standard_chartered_bank` gave its Kenyan branches the ID of Standard Chartered Taiwan. Logged only for brands new since last week; `foreign_brands` in `spider_creates: review` counts all of them | Look up the ID on Wikidata. If it is wrong, file an issue at AllThePlaces, and leave the spider out of creates (`excluded_spider` in `src/pipeline/edits/create.rs`) until it is fixed. Many are fine: brands that OpenStreetMap lacks in most countries, such as fashion brands with a few stores each in many countries. |
| `spider_creates: spider lists places twice` | the spider writes some features twice, a few meters apart, as `bp` did in Switzerland | Its doubles are already left out of creates (`twin`). File an issue at AllThePlaces if there is none. |
| `spider_creates: spider's creates jumped since last week` | the spider gained features, changed its kinds, or its positions got good enough; or conflate stopped matching them | Look at five of its new places (step 4). If conflate stopped matching, the spider's `same` count in `spider-stats.parquet` dropped too. |
| `spider_creates: spider's names changed since last week` | the spider switched between real names and internal labels | Look at a few of its names in `conflated.parquet`. |
| `spider_hours_contacts: share of features with the tag dropped` | for `tag`, the share of the spider's rows with a value is half of last week's or less (`previous`, `current`, over `previous_of` and `current_of` rows): the parser broke at the source or the page layout changed, or the spider gained many features without the tag, as `staples` did | Look at a few of its features without the tag on their source pages. If the source has the values, file an issue at AllThePlaces. |
| `spider_hours_contacts: share of unparsed values jumped` | the share of `tag` values that don't parse rose by 20 points or more: the output format changed, such as local phone numbers or a new hours syntax | Look at a few unparsed values (`values` in `spider-stats.parquet`, or the features in `conflated.parquet`), and file an issue at AllThePlaces. |
| `spider_hours_contacts: agreement with OSM dropped` | on matched pairs, the share of `opening_hours` or `phone` values that agree with OpenStreetMap dropped by 20 points or more (over `previous_of` and `current_of` pairs): days or time zones shifted, the hours of a drive-through for the restaurant, as `wendys` gives, or phones swapped between branches | Compare five of its differing pairs with the source pages. For hours, the gate of the edits step may already leave the spider out (next row); contacts have no gate, so if the spider's values are wrong, hold it back (`src/pipeline/held_back.rs`) and file an issue at AllThePlaces. |
| `spider_hours_contacts: most common value took over` | the share of `tag` values that are the spider's most common one rose by 20 points or more, or past 90%: one schedule or one head-office phone on every branch, as `amplifon` did | Look up the most common value; if the source gives it only as a fallback, file an issue at AllThePlaces. |
| `spider_hours_contacts: spider no longer passes the opening_hours gate` | the spider's opening hours passed the gate of the edits step last week and fail it this week (`verdict` `fail`, or `template` for one schedule nearly everywhere), so it makes no hours edits this week | Nothing for the pipeline. Find the cause as for the rows above; the gate is in `src/pipeline/edits/opening_hours.rs`. |

In a holiday week, many spiders give that week's special hours as
their schedule, and their agreement with OpenStreetMap drops all at
once, mostly as `other_days`. Around Thanksgiving 2026, about 65
spiders did, from `target_us` to `rossmann_hu`. The gate then holds
them back, and the opening_hours edits drop by a tenth. That's no
reason to file anything at AllThePlaces: look at a few values for a
closed or short Thursday, or the like, and check that the dates of
`atp.fetched` fall in the holiday week. See
[#1123](https://github.com/brawer/osmdiffs/issues/1123).

The `spider_creates: review` record sums them up, with `compared_with_last_week`
false if last week's file had no create counts. The
`spider_hours_contacts: review` record does the same for the
`spider_hours_contacts` warnings, and `make_edits: spiders allowed to
edit opening_hours` counts how many spiders pass the hours gate.
Contacts have no such gate; see "Why contacts have no per-spider gate"
in [`notes/2026-11-23-edits-parquet.md`](notes/2026-11-23-edits-parquet.md).

## 3. Compare the edits with last week

The edits step logs its totals in `make_edits: creates` and
`make_edits: done`:

```sh
jq -c 'select(.message | startswith("make_edits")) | [.message, .fields]' pipeline.log
```

Compare `edits`, the topic counts (`contact`, `wikidata`,
`opening_hours`, `post_partner`, `atm`, `money_transfer`, `new_poi`) and the `skipped_*` counts
with last week's log. They change by a few percent from week to week.
A change by a quarter or more, on any of them, needs an explanation:
a code change, a new spider, or a spider that broke.

The spiders whose new places changed most:

```sql
SELECT n.spider, o.creates.creates AS last_week, n.creates.creates AS this_week
FROM 'spider-stats.parquet' n
LEFT JOIN 'spider-stats.last.parquet' o USING (spider)
WHERE n.creates IS NOT NULL
ORDER BY abs(coalesce(n.creates.creates, 0) - coalesce(o.creates.creates, 0)) DESC
LIMIT 20;
```

## 4. Look at a sample

Precision matters more than the number of edits, so look at some by
hand every week, against the live OpenStreetMap map:

- Ten new places, from the spiders whose creates jumped or that are
  new this week, else at random:

  ```sql
  INSTALL spatial; LOAD spatial;
  SELECT id, sources[1].spider AS spider,
         ST_AsText(ST_GeomFromWKB(geometry)) AS point, changes
  FROM (SELECT * FROM 'edits.parquet' WHERE action = 'create')
  USING SAMPLE 10;
  ```

- Ten modifies, at random across the topics.

A new place is wrong if OpenStreetMap has it already (under another
kind or name), if it is part of another feature (the shop of a fuel
station), if its kind or name is wrong, or if it is somewhere else.
When one is wrong, find the cause before counting it as noise: most
come from one spider, and a rule or an upstream fix handles all of
them.

## 5. Spiders that conflate matches badly

`creates.similar_name_30m` counts a spider's candidates that have an
OpenStreetMap feature within 30 m with a similar name. Many of them
mean that the spider's kinds differ from OpenStreetMap's, so conflate
doesn't match them:

```sql
SELECT spider, creates.candidates, creates.similar_name_30m
FROM 'spider-stats.parquet'
WHERE creates.similar_name_30m >= 50
ORDER BY creates.similar_name_30m DESC
LIMIT 20;
```

Look at a few rows of the top spiders. If AllThePlaces tags them
wrongly, file an issue there; if OpenStreetMap maps such places with
another kind that should agree, it belongs in `category.rs`.

## 6. File what you found

- Data problems of a spider go to
  [AllThePlaces](https://github.com/alltheplaces/alltheplaces/issues),
  framed as problems for any consumer of its data, with a few example
  features and their source pages. Until a fix ships, hold the spider
  back (`src/pipeline/held_back.rs`) if it harms all its rows, or
  leave it out of creates if only its new places are wrong.
- Problems of the pipeline go to
  [brawer/osmdiffs](https://github.com/brawer/osmdiffs/issues).
- A check that should have caught a problem, but didn't, belongs in
  this document, and if it can be automated, in `spider_churn.rs` or
  `spider_creates.rs`.
