# Running `osmdiffs` in production

`osmdiffs` doesn’t run anywhere permanent yet — see
[`TECHNICAL_DESIGN.md`](TECHNICAL_DESIGN.md)’s “Status” section. This
document isn’t a description of an existing deployment; it’s the
operational knowledge gathered from testing on Hetzner Cloud
([`scripts/test-on-hetzner`](../scripts/test-on-hetzner/README.md),
[#711](https://github.com/brawer/osmdiffs/issues/711),
[#722](https://github.com/brawer/osmdiffs/issues/722)), written
down now so whoever sets up the actual deployment doesn’t have to
re-establish it from scratch.

## Hardware sizing

**CPU**: every number below comes from a fixed `--cpus=6` (a Hetzner
`cpx42`) — CPU count itself hasn’t been swept independently, so “how
many CPUs” is still an open question, not a documented recommendation.

**Memory**: a `--mem-limit` sweep of the released `v0.8.2` container
against the full OpenStreetMap planet, same CPU count throughout,
gave:

| `--mem-limit` | `import_osm` | `conflate` | Total |
|---|---|---|---|
| 12g | 2h24m12s | 10m37s | 2h43m2s |
| 8g | 2h24m24s | 10m18s | 2h43m20s |
| 6g | 2h27m53s | 10m17s | 2h46m28s |
| 4g | 4h02m46s | 10m36s | 4h21m36s |

(Measured before [#830](https://github.com/brawer/osmdiffs/issues/830),
when `import_osm` still included the ~28-minute planet download and a
separate hashing pass; both now happen in `fetch_inputs`, with the hash
computed during the download.)

**6GB is the measured floor** on this CPU count: 8g and 6g are
indistinguishable from a comfortable 12g baseline; 4g still completes
correctly (identical row counts, all `validate` hard checks pass — the
memory pressure costs wall-clock time, not correctness) but takes
~1h40m longer, entirely inside `import_osm`’s node-coordinate
resolution step, not `conflate` — see
[`TECHNICAL_DESIGN.md`](TECHNICAL_DESIGN.md#why-conflate-doesnt-need-its-own-cache)
for why those two steps behave so differently under memory pressure.

**Don’t provision at the measured floor.** 6GB is where the sweep
happened to land this time; it isn’t a target with margin built in, and
the planet only grows over time — a floor measured today gets tighter,
never looser. **8GB is the recommended minimum** in production: the
first config in the sweep with no measurable difference from a
generous limit.

**Disk**: peak usage during a full-planet run was **~172GB**, settling
to **~143GB** once `import_osm` finishes and its temporary files are
cleaned up — consistent across two independent runs on different
hardware (this sweep, and the earlier
[#665](https://github.com/brawer/osmdiffs/issues/665) shakedown,
which saw ~174GB peak / ~148GB settled). At the time, 220–250GB gave
reasonable headroom over that peak; the 400GB default
`scripts/test-on-hetzner/cloud_test.py` uses for testing is itself
generous margin, not a sizing recommendation. The peak has grown since,
see below.

Since v0.9.8 the pipeline logs the disk use of the workdir's filesystem
with every step (`disk_used_bytes`), and samples it every 5 seconds for
the peak (`disk_used_peak_bytes`). The v0.9.8 run of 2026-12-10
(planet 2026-11-30, AllThePlaces 2026-12-05) and the v0.9.9 run of
2026-12-14 (planet 2026-12-07, the same AllThePlaces run) and the
v0.10.0 run of 2026-12-23 (planet 2026-12-14, AllThePlaces
2026-12-19) measured, in GB of 10⁹ bytes:

| Point in the run | v0.9.8 | v0.9.9 | v0.10.0 |
|---|---|---|---|
| after `fetch_inputs` (planet, AllThePlaces, QRank, OSMviews) | 104.5 | 104.6 | 110.4 |
| peak inside `import_osm.prune` | 133.0 | 139.5 | 151.4 |
| after `import_osm.admin` (new in v0.9.9) | – | 125.7 | 138.3 |
| after `import_osm.assemble` | 138.2 | 144.1 | 156.8 |
| **peak inside `import_osm.index`** (its external sort) | **192.2** | **198.1** | **212.6** |
| after `import_osm` | 160.4 | 166.4 | 180.7 |
| after `conflate` | 161.7 | 167.7 | 182.0 |
| after the conflated tiles (`join_conflated_tiles`) | 173.8 | 179.8 | 194.1 |
| after the edits tiles (`join_edits_tiles`) | 182.9 | 189.0 | 204.8 |
| at the end of the run | 183.1 | 189.2 | 205.1 |

The peak is **192GB** (179GiB), 20GB above the ~172GB measured
above, and still inside `import_osm`. Nothing after it comes close:
from `import_osm` on, the workdir only grows by what each step leaves
behind, about 23GB in all, most of it tiles. The street-name index
(v0.9.7) explains only a few GB of the growth; the rest is the planet
and AllThePlaces growing, and the outputs added since the sweep.
AllThePlaces data can jump in a single week: in this run, the older
data for broken spiders took 4.3GB, up from 1.5GB, because two
Australian address spiders fell back to 3.2GB of older data, which
`import_atp` then drops entirely, since their license doesn't allow
use in OSM.

In v0.9.9, the admin-unit table
([#1211](https://github.com/brawer/osmdiffs/pull/1211)) and the
streets mapped as relations
([#1215](https://github.com/brawer/osmdiffs/pull/1215)) added about 6GB to every point from `import_osm`
on, so the peak is now **198GB** (184GiB). The admin-unit table
itself is 1.2GB; most of the rest is what `import_osm.prune` keeps
for it, the IDs and positions of 159 million boundary nodes
(`admin_nodes_bytes` 1.3GB, `admin_coords_bytes` 2.6GB). Its design
note expected less than 10GB.

In v0.10.0 the peak was **213GB** (198GiB), 13GB more than in
v0.9.10 (199.2GB). Most of it came with the inputs: AllThePlaces and
the older data for its broken spiders took 52.8GB after
`fetch_inputs.atp`, against 38.1GB. The AllThePlaces run of
2026-12-19 had 679 broken spiders instead of 446, and their older
data took 10.0GB instead of 4.3GB, mostly addresses, trees and power
poles that `import_atp` drops or doesn't match
([#1182](https://github.com/brawer/osmdiffs/issues/1182)).
`au_vic_addresses` alone is 2.2GB, as before. After the inputs, every
point is 12–15GB higher than in v0.9.10. The new `details.zip`
([#1321](https://github.com/brawer/osmdiffs/issues/1321)) adds 1.1GB
at the end.

**Size the scratch volume at 250–300GiB.** Production uses 300GiB
(316GB usable after formatting), which left about 118GB free at
the peak of v0.9.8 and 103GB in v0.10.0. 250GiB would still leave
about 70GB (v0.9.8), 64GB (v0.9.9) or 51GB (v0.10.0), but the margin over the measured peak is what shrinks as
the planet grows, so check `disk_used_peak_bytes` against
`disk_total_bytes` in the weekly log.

## Container invocation

The published image (`ghcr.io/brawer/osmdiffs:vX.Y.Z` — pin an
exact tag; see
[the releases page](https://github.com/brawer/osmdiffs/releases)
for the current version and its notes) runs as:

```sh
podman run --rm --read-only \
  --memory=8g --cpus=6 \
  -v /path/to/workdir:/workdir \
  --env-file s3.env \
  ghcr.io/brawer/osmdiffs:vX.Y.Z \
  run --workdir /workdir --run_id "$RUN_ID"
```

- `--read-only`: the image ships nothing that needs a writable root
  filesystem — see
  [`SUPPLY_CHAIN_SECURITY.md`](SUPPLY_CHAIN_SECURITY.md#minimal-containers).
  Everything the pipeline writes goes to `/workdir`, the one mounted
  volume.
- `--memory`/`--cpus`: the actual cgroup limits this document’s sizing
  guidance is about — without them, `pipeline.log`’s own `cgroup_*`
  memstats fields read `None` (see
  [`LOGGING.md`](LOGGING.md)), and nothing here has been validated
  running unconstrained.
- The image runs as **UID 1000** (see `USER 1000` in the
  [`Containerfile`](../Containerfile)), not root — a `scratch` base
  with no `/etc/passwd` entry to name it. `/workdir` must be writable
  by that UID on the host: `chown 1000:1000 /path/to/workdir` (or an
  equivalent, e.g. rootless podman's uid mapping) before the first
  run, or `import_osm` fails immediately on its first write.
- `--run_id`: whatever identifier the scheduling system assigns this
  run (a Kubernetes Job name, a cron invocation ID, …). It becomes
  `formulation[].workflows[].uid` in the output’s embedded provenance
  BOM (see
  [`outputs/CONFLATED_PARQUET.md`](outputs/CONFLATED_PARQUET.md)), keys
  the run’s archived `pipeline.log`, and pins the workdir against a
  mismatched restart. Anything outside `[A-Za-z0-9._-]` is normalised
  for those uses (see [`LOGGING.md`](LOGGING.md)); pass a clean value
  and it’s used verbatim. Optional; empty if omitted.

## Required configuration

Uploads go to **two** independent S3 destinations, each with its own
five environment variables, read once at startup (see
[`src/pipeline/upload.rs`](../src/pipeline/upload.rs)):

| Prefix | Holds | Intended backing store |
|---|---|---|
| `PUBLIC_S3_*` | `conflated.parquet`, the PMTiles archives — the public downloads | a Bunny.net S3 instance, so objects replicate to the CDN edge |
| `INTERNAL_S3_*` | `logs/<run-id>.log`, the weekly metrics cubes `metrics/cube-<YYYYMMDD>-<hash8>.parquet` (kept for good), and future intermediates | in-datacenter object storage (e.g. Hetzner Object Storage); never needs CDN replication |

For each prefix:

- `<prefix>_ENDPOINT` — also that bucket's on/off switch: unset it
  entirely to disable those uploads (e.g. a local/dry-run invocation, or
  a run that only needs one of the two buckets) rather than passing
  empty values.
- `<prefix>_BUCKET`, `<prefix>_REGION`, `<prefix>_ACCESS_KEY_ID`,
  `<prefix>_ACCESS_KEY_SECRET` — required once `<prefix>_ENDPOINT` is
  set; genuine S3-compatible buckets for the actual output, never the
  ephemeral per-run test buckets `scripts/test-on-hetzner` creates for
  its own testing.

`*_ACCESS_KEY_ID`/`*_ACCESS_KEY_SECRET` are live credentials — handle
them as secrets, not plain configuration. Keep them out of a command
line (visible to anyone who can `ps` the host, and easy to leak into
shell history or CI logs) and out of any manifest committed to a repo.
The `podman run --env-file` invocation above already does the
minimum right thing for a manual/systemd invocation — the file’s
contents never appear as process arguments. Whatever eventually
schedules this in production should do the equivalent for its own
environment: a Kubernetes `Secret` referenced via `secretKeyRef` (not
a literal value in the `Job`/`CronJob` manifest), or the analogous
mechanism for whatever scheduler ends up being used.

## Scheduling

Nothing in this repository runs on a schedule. A weekly `CronJob`
exists in [`brawer/production`](https://github.com/brawer/production)
(`kube-shim-jobs/`, see "A second real run" below); as of 2026-11 it's
applied but still suspended. The design intent
([`TECHNICAL_DESIGN.md`](TECHNICAL_DESIGN.md#objective)) is a weekly
cadence, matching how often AllThePlaces itself publishes a fresh dump
— whatever wires this up (a Kubernetes `CronJob`, a plain cron job
somewhere, a scheduled GitHub Actions workflow) is future work, not
something this repository provides today.

## A first real run: Infomaniak Kubernetes (2026-09)

On 2026-09-15/16, [`brawer/production`](https://github.com/brawer/production)
(`infomaniak/` + `infomaniak-k8s/`, see that repo's README for the full
OpenTofu setup) ran `osmdiffs:v0.8.5` end-to-end as a Kubernetes `CronJob`
on Infomaniak Public Cloud, against the real planet — not a permanent
deployment (the cluster was torn down again right after, per that repo's
own cost/scope decisions), but a genuine first production-shaped run, worth
recording here since several things differed from the Hetzner numbers above
or aren't covered by them at all.

**Real total runtime: 5h55m** (a `--cpus=6`/`--mem-limit=8g`-equivalent
config, matching this document's own recommended minimum), against this
document's ~2h43m Hetzner figure — more than double. Three plausible,
**unconfirmed** contributors, most to least likely:

1. The node's flavor (`a8-ram16-disk20-perf1`) is Infomaniak's entry-level
   compute tier — the project has no access to their higher performance
   tiers (`perf2`/`perf3`/`perf4`, checked via their API). The physical CPU
   itself is a modern AMD EPYC-Genoa (`/proc/cpuinfo`, read via `kubectl
   debug node/... -- chroot /host`) — not an old/slow chip — so the gap is
   more likely oversubscription/shared-core scheduling at that tier than
   raw silicon age.
2. The workdir volume was Infomaniak's network-attached Cinder block
   storage (`csi-cinder-sc-delete`), not necessarily comparable to whatever
   local/attached storage the Hetzner sweep used - and this pipeline's
   design leans on fast storage for its page-cache-as-scratch-space
   pattern (see "What to watch" below).
3. Compounding (2): the same 8GB config that's "indistinguishable from a
   generous limit" on Hetzner's hardware sat at 97-100% of the cgroup limit
   for multiple steps on this run (see below) - if that pushed more of the
   working set through the (slower, per #2) volume instead of page cache,
   it would compound with #1 rather than being an independent cause.

No CPU/memory/disk sweep was repeated on this hardware - these are
plausible explanations for a single data point, not measurements. Whoever
next benchmarks on non-Hetzner hardware: capturing the same `--mem-limit`
sweep this document's Hardware Sizing section did, on the target hardware,
would turn this from a hypothesis into a number.

**The "page-cache design holding up" signal (see "What to watch") held**,
and is worth citing as a concrete example: `pipeline.log` repeatedly warned
`memory usage at 97-100% of the cgroup limit -- at risk of being
OOM-killed` (at `extract_conflated_layers`, `render_conflated_overview`,
and `render_conflated_detail`), yet `rss_anon_bytes` stayed near-constant
at ~22MB throughout all of them - the pressure was entirely reclaimable
file-backed/page-cache memory, not heap growth, exactly as designed. Ended
up not needed here, but worth knowing before assuming a scary-looking
warning means real trouble: it doesn't distinguish the two, so check
`rss_anon_bytes` vs `rss_bytes`/`cgroup_current_bytes` before reacting to
it. (Since then the warning leaves out reclaimable page cache --
`cgroup_file_bytes` minus `cgroup_shmem_bytes`, from `memory.stat` -- so it
should only fire when the memory an OOM-kill depends on gets close to the
limit.)

**`render_conflated_detail`** (zoom 13-16 vector tiles via `tippecanoe`,
~83 minutes on this run) and **`join_conflated_tiles`** are not swept or
discussed elsewhere in this document. Both completed correctly and within
what this deployment considered a reasonable timeframe; neither needed any
tuning or investigation beyond confirming that. Treat them the same way
this document treats `conflate` versus `import_osm` in the Hardware Sizing
sweep - as long as a step finishes without crashing in reasonable time, its
internals aren't this document's concern.

**Kubernetes-specific gotchas, not covered by the podman invocation above**
(all specific to running under an orchestrator with its own volume
provisioning, not to `osmdiffs` itself):

- The `chown 1000:1000 /path/to/workdir` guidance above assumes a
  bind-mounted host directory. A Kubernetes-provisioned volume (an
  ephemeral CSI PVC, in this deployment) mounts owned by root regardless -
  the orchestrator-level equivalent is a pod-level
  `securityContext.fsGroup` (any fixed value; it doesn't need to match the
  image's actual GID, which this deployment never determined - only the
  `UID 1000` this document already documents was checked). Omitting it
  reproduces the same "fails immediately on its first write" failure mode
  this document already describes for a wrong host-directory `chown`, just
  from a different cause.
- `active_deadline_seconds` (Kubernetes' own job-level timeout, no
  equivalent in the bare `podman run` invocation above) needs real margin,
  not a Hetzner-derived guess: a first attempt at 6h (Hetzner's ~2h43m
  headlined figure plus what looked like generous buffer) killed a run
  that was still legitimately working - actively consuming CPU and memory,
  no crash, no error - deep into `join_conflated_tiles`. Unlike a container
  crash, this failure mode gives no `backoff_limit` retry and no
  indication of how much more time was actually needed: the whole Job
  fails outright and the pod is deleted. Size this deadline off this
  document's real 5h55m figure (on non-Hetzner-`cpx42` hardware) with
  real margin, not the €/hour-focused Hetzner timing this document
  otherwise emphasizes.
- The AWS SDK (used for both `PUBLIC_S3_*`/`INTERNAL_S3_*` destinations,
  see [`upload.rs`](../src/pipeline/upload.rs)) validates `*_REGION`
  client-side and rejects any value with an uppercase character:
  `invalid config: region must contain only lowercase ASCII letters,
  digits, or '-'`. Neither example backing store this document names
  (Bunny.net, Hetzner Object Storage) - nor, for that matter, most
  S3-compatible object storage generally - has a real AWS-style region, so
  it's an easy mistake to pass whatever region code or placeholder string
  the backing store's own docs use verbatim, uppercase and all. Caught
  only at `upload_conflated`/`upload_internal`, i.e. only once a run has
  otherwise fully completed - budget a whole run's wall-clock time to
  discover this the hard way if it's wrong, since nothing validates it
  earlier.

**Cost shape differs from the Hetzner model above, not just the number.**
This deployment's managed-Kubernetes node pool needed `min_instances = 1`
(the provider/API rejected `0`, an unrelated bug specific to that
platform) - one node running continuously, billed by the hour regardless
of whether a job is active, rather than Hetzner's per-run
create-then-destroy model this document's Cost section prices. Whoever
picks the actual production infrastructure should treat "billed
continuously" vs. "billed per run" as a real design axis, not just compare
hourly rates.

## A second real run: UpCloud via kube-shim (2026-11)

On 2026-11-07, [`brawer/production`](https://github.com/brawer/production)
(`kube-shim/` + `kube-shim-jobs/`) ran `osmdiffs:v0.8.12` end to end
against the real planet. It ran as a Kubernetes `Job`, built from a
weekly `CronJob`'s template, on
[kube-shim](https://github.com/brawer/kube-shim). kube-shim is a small
Kubernetes API that runs each job on its own short-lived UpCloud VM and
deletes it afterwards, so billing is per run, not for an always-on node.
It's one data point again, not a sweep. This was also the first run
against the real public bucket and CDN: `data/datapackage.json` on
`osmdiffs.brawer.ch` updated as designed.

Setup, all in UpCloud `de-fra1`:

- **Compute:** `CLOUDNATIVE-6xCPU-16GB` (6 vCPU, 16GB), container
  limits `--cpus=6`/`--memory=8g`, matching this document's
  recommended minimum. The extra RAM on the VM wasn't given to the
  container. UpCloud's own docs don't say whether Cloud Native vCPUs
  are dedicated or shared; third-party listings
  ([VPSBenchmarks](https://www.vpsbenchmarks.com/instance_types/upcloud),
  [Spare Cores](https://sparecores.com/server/upcloud/CLOUDNATIVE-6xCPU-24GB))
  describe them as shared AMD EPYC cores.
- **Scratch:** a fresh 250GB **MaxIOPS** block-storage volume (UpCloud's
  faster SSD tier), formatted per run and deleted afterwards.

**Total runtime: 4h43m** (container start 13:23:05 to exit 18:06:04
UTC). That's faster than Infomaniak's 5h55m, but not directly comparable
to the Hetzner sweep's ~2h43m, which was measured before
[#830](https://github.com/brawer/osmdiffs/issues/830) and covers only
`import_osm` + `conflate`. Per-step wall-clock time from `pipeline.log`:

| Step | UpCloud (6 CPU, 8g) |
|---|---|
| `fetch_inputs` (of which `fetch_inputs.osm`: 15m57s) | 15m57s |
| `import_atp` | 3m56s |
| `import_osm` (`.prune` 32m17s, `.assemble` 22m18s, `.index` 18m15s) | 1h12m59s |
| `collect_wikidata_ids` | 5m18s |
| `conflate` | 24m26s |
| `extract_conflated_layers` | 2m46s |
| `render_conflated_overview` | 20m44s |
| `render_conflated_detail` | 59m51s |
| `join_conflated_tiles` | 1h09m50s |
| uploads, `suggest_edits`, `render_tiles` | ~6m |

Compared with the earlier runs:

- `fetch_inputs.osm` + `import_osm` together took 1h29m. The Hetzner
  sweep's 8g `import_osm`, which still included the ~28-minute
  download, took 2h24m.
- `conflate` took 24m here, against ~10m on Hetzner.
- `render_conflated_detail` took ~1h, against ~83 minutes on Infomaniak.
- `join_conflated_tiles` is now one of the two longest steps, at 1h10m.

**Memory behaved exactly as the page-cache design intends.** The 85%
`WARN` fired at `collect_wikidata_ids`, `compute_qrank_quantiles` and
`conflate` (up to 99% of the 8g limit). Yet the largest anonymous
footprint (`rss_anon_bytes`) over the whole run was **0.85 GiB**, while
file-backed pages (`rss_file_bytes`) reached **7.64 GiB**. At the start
of `conflate`, RSS was 7.66 GiB, of which 7.64 GiB was file-backed and
22 MiB anonymous. As on Infomaniak, the warning reflects reclaimable
cache, not heap growth. The container sits at its limit whatever the
limit is, so a high `cgroup_peak_bytes` alone says nothing about whether
more RAM would help. This document's `--mem-limit` sweep (4g: +1h40m in
`import_osm`) is still the evidence for the 6–8GB floor.

**A first CPU data point: 12 CPUs was slower, not faster.** On UpCloud
the scratch volume costs about two thirds as much per hour as the 6-CPU
server (see Cost below), so a faster run on more CPUs could have been
cheaper overall. A second full run on 2026-11-07/08 tried `--cpus=12`
with `--memory=16g` on `CLOUDNATIVE-12xCPU-24GB` (same image, same
scratch tier, `available_parallelism` 12). It took **5h37m**, against
4h43m at 6 CPUs. Per step (minutes):

| Step | 6 CPU, 8g | 12 CPU, 16g | Change |
|---|---|---|---|
| `fetch_inputs.osm` | 16.0 | 16.0 | ±0% |
| `import_osm` | 73.0 | 84.9 | +16% |
| ↳ `.prune` / `.assemble` / `.index` | 32.3 / 22.3 / 18.3 | 34.7 / 31.4 / 18.7 | +7% / +41% / +2% |
| `collect_wikidata_ids` | 5.3 | 8.5 | +61% |
| `conflate` | 24.4 | 26.0 | +6% |
| `render_conflated_overview` | 20.7 | 29.0 | +40% |
| `render_conflated_detail` | 59.9 | 68.5 | +14% |
| `join_conflated_tiles` | 69.8 | 88.2 | +26% |

Almost every step got slower, including ones that hardly use more than
one core. Only the network-bound download was unchanged. So this isn't
poor parallel scaling alone: each vCPU did less work. With one run per
setting, that can't be pinned down further. Plausible causes are shared
vCPUs, a different host CPU generation behind the larger plan, or a
busier host overnight. A repeat on a different day would tell them
apart. Until then, **6 CPUs stays the recommendation** on this platform.

Doubling the memory alongside didn't make up for it. File-backed pages simply grew to
fill the larger limit (`rss_file_bytes` up to 15.41 GiB, against 7.64 GiB
at 8g), while anonymous memory stayed the same (0.88 GiB against 0.85).
That's consistent with the `--mem-limit` sweep above, which saw nothing
gained beyond 8g. kube-shim's `/metrics`
showed no swapping (`node_vmstat_pswpin`/`pswpout` stayed at 0). Major
page faults rose from about 1,400 in the first 20 minutes to about 279,000
some 4¼ hours in. (These are samples from a poller that had gaps, not a
complete series.)

**Orchestrator-specific gotchas on this platform** (not `osmdiffs`'s
own):

- UpCloud's server firewall is **stateless**. A default-drop inbound
  policy also drops DNS replies unless they're explicitly allowed (UDP
  and TCP from source port 53 on UpCloud's resolvers). The symptom
  inside the container is `failed to lookup address information: Try
  again` at `fetch_inputs`, the first network access, about 20 seconds
  into the run.
- `osmdiffs` writes every `pipeline.log` record to stderr as well, live,
  so `kubectl logs -f` follows a run as it happens; the file itself is
  uploaded to `INTERNAL_S3_*` only at the end. That makes the container
  log the only copy of a run that was killed before reaching the
  upload (an OOM kill, a node going away). On failure, the final error
  also appears on stderr, as a plain-text `Error: …` line after the
  JSON records. Nothing is written to stdout.

## Weekly runs with the edit outputs (2026-11/12)

Since v0.9.0, the weekly run also writes `edits.parquet`, and since
v0.9.3 also `edits.pmtiles` and `edits-by-key.zip`. All runs below
used the same UpCloud setup as above (6 CPUs, `--memory=8g`), with a
250GiB scratch volume until v0.9.6 and 300GiB from v0.9.7 on. v0.9.2
and v0.9.3 used the planet of 2026-11-23, v0.9.5 to v0.9.8 that of
2026-11-30, v0.9.9 and v0.9.10 that of 2026-12-07, v0.10.0 that of
2026-12-14, v0.10.1 and v0.10.2 that of 2026-12-21, and v0.10.3 that of
2026-12-28. Per step, in minutes:

| Step | v0.9.2 (11-28) | v0.9.3 (12-02) | v0.9.5 (12-05) | v0.9.6 (12-06) | v0.9.7 (12-08) | v0.9.8 (12-10) | v0.9.9 (12-14) | v0.9.10 (12-17) | v0.10.0 (12-23) | v0.10.1 (12-27) | v0.10.2 (12-30) | v0.10.3 (01-02) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `fetch_inputs` | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 |
| `import_osm` (`.prune` / `.assemble` / `.index`) | 73 | 68 (29 / 22 / 17) | 84 (38 / 29 / 18) | 86 (38 / 31 / 18) | 92 (38 / 28 / 17) | 81 (32 / 23 / 19) | 189 (50 / 25 / 17) | 129 (57 / 27 / 19) | 112 (46 / 22 / 19) | 122 (47 / 23 / 18) | 62 (23 / 14 / 13) | 55 (22 / 12 / 11) |
| `import_atp` | 10 | 10 | 11 | 12 | 10 | 13 | 11 | 11 | 12 | 11 | 12 | 11 |
| `conflate` | 74 | 68 | 135 | 147 | 118 | 119 | 140 | 181 | 141 | 187 | 46 | 44 |
| `render_conflated_overview` / `_detail` | 25 / 34 | 24 / 42 | 44 / 61 | 41 / 50 | 29 / 45 | 35 / 61 | 38 / 42 | 42 / 57 | 33 / 53 | – | – | – |
| `join_conflated_tiles` | 38 | 30 | 48 | 45 | 42 | 37 | 44 | 45 | 38 | – | – | – |
| `make_edits` | 35 | 36 | 30 | 29 | 29 | 42 | 39 | 36 | 56 | 12 | 8 | 8 |
| edits tiles (`extract_`, `render_`, `join_edits_tiles`) | – | 48 | 89 | 85 | 95 | 86 | 83 | 96 | 76 | 74 | 45 | 44 |
| `write_details` | – | – | – | – | – | – | – | – | 3 | 6 | 2 | 2 |
| `build_edits_by_key` | – | 2 | 8 | 7 | 13 | 14 | 16 | 14 | 14 | 13 | 15 | 15 |
| **Total** | **5h25m** | **6h02m** | **9h29m** | **9h18m** | **8h43m** | **9h08m** | **10h56m** | **11h11m** | **9h40m** | **7h35m** | **3h31m** | **3h22m** |

From v0.9.7 on, `import_osm` also builds the street-name index
(`.streets`, 8–9 minutes; 14–17 from v0.9.9 on), and from v0.9.9 on the
admin-unit table (`.admin`, 84 minutes in v0.9.9, 11 in v0.9.10, 7 in
v0.10.0). The edits tiles include the
per-cell edit counts from v0.9.7 on (`render_edit_count_cells`, 7
minutes).

`conflate` took about 70 minutes in v0.9.2 and v0.9.3, against 24 in
the v0.8.12 run above, since it matches many more kinds. The edits map
added about 50 minutes, and `join_edits_tiles` (18) was the largest
part of that. `import_osm` didn't slow down when it started recording
which features are members of ways and relations
([#1087](https://github.com/brawer/osmdiffs/pull/1087)).

**From v0.9.5 on, runs take about 9 hours instead of 6.** `conflate`
went from 68 to 118–147 minutes, almost all of it in `conflate.match`
(40 minutes in v0.9.3, 106 in v0.9.5, 85 in v0.9.8), for only 5–15%
more AllThePlaces features. But steps whose code and inputs barely
changed slowed down too: `import_osm.prune` from 29 to 38 minutes,
and `render_conflated_overview` from 24 to 44. That points at slower
(shared) vCPUs on the workers rather than at our code. The planet
download, which doesn't depend on the CPU, stayed at 16 minutes. This
is unconfirmed: the logs don't say which machine a run got.

**v0.9.9 took 10h56m, 1h48m longer than v0.9.8.** Almost all of it
is `import_osm`, which went from 81 to 189 minutes:

- `import_osm.admin`, new, took **84 minutes**. Its design note
  ([`2026-12-12-admin-units.md`](notes/2026-12-12-admin-units.md))
  expected about 10. The step logs nothing between its start and
  the finished table, except for the relations it can't build, which
  it reports in its first 25 minutes; so it's not yet clear which part
  is slow.
- `import_osm.prune` went from 32 to 50 minutes. It now also keeps the
  159 million boundary nodes of the admin units, and the streets
  mapped as relations ([#1215](https://github.com/brawer/osmdiffs/pull/1215)).
- `import_osm.streets` went from 8 to 14 minutes, with 10% more
  street nodes and 21% more index rows.
- `conflate` took 20 minutes longer: 6 for learning the `addr:state`
  conventions (`elapsed_ms` 356,203), the rest in `conflate.match`
  (116 minutes, against 104), which now also matches car parks and
  looks up admin units.

The run also used the same AllThePlaces run as v0.9.8, because the
one of 2026-12-12 hadn't finished yet. Since the release version comes
from the newer of the two input dates, it was again `2026-12-09`. So
`spider-stats.parquet` names no predecessor, the weekly comparisons
(`spider_churn`, `spider_hours_contacts`, the jumps in
`spider_creates`) didn't run, and `make_edits` logged "not checking
spider health": the 40 spiders that v0.9.8 left out as unhealthy are
in this release's edits.

**v0.9.10 took 11h11m, 15 minutes longer than v0.9.9, on the same
inputs** (planet 2026-12-07, the same AllThePlaces run, so the
release version was again `2026-12-09`, see
[#1230](https://github.com/brawer/osmdiffs/issues/1230)):

- `import_osm.admin` took **11 minutes** instead of 84, as its design
  note planned
  ([#1229](https://github.com/brawer/osmdiffs/issues/1229); measurements
  in [`2026-12-12-admin-units.md`](notes/2026-12-12-admin-units.md)).
  `import_osm` went from 189 to 129 minutes.
- `conflate` went from 140 to 181 minutes. Matching, from
  `conflate.departments: done` to `conflate.match: ATP features
  without a matcher`, took 141 minutes against 93 (85 in v0.9.8). It
  decoded the same 188 million candidates, and it was about 1.5 times
  slower per feature evenly from start to end. Learning `addr:state`
  and `addr:city` from OSM takes 8.9 minutes in one pass (`elapsed_ms`
  535,322), against 5.9 for `addr:state` alone. Coverage and writing
  took 31 minutes against 40.
- Steps whose code didn't change slowed down as much:
  `render_edits_overview` 10 → 14 minutes, `render_edits_detail`
  10 → 13, `render_edit_count_cells` 5 → 7, `extract_edits_context`
  5 → 7, `compute_spider_stats` 4 → 5. So most of the slower match is
  probably the host again, as in v0.9.5. The log can't tell how much
  is the new address code
  ([#1242](https://github.com/brawer/osmdiffs/pull/1242),
  [#1243](https://github.com/brawer/osmdiffs/pull/1243),
  [#1250](https://github.com/brawer/osmdiffs/pull/1250),
  [#1251](https://github.com/brawer/osmdiffs/pull/1251)), because the
  steps log wall time only. CPU and steal time per step would tell.

The workdir peaked at 199.2GB, 1.1GB more than in v0.9.9, as the
admin-unit table grew from 1.22 to 1.38GB. The largest
`rss_anon_bytes` was 1.5GiB, in `conflate.deletion_candidates`.

**v0.10.0 took 9h40m, 1h31m less than v0.9.10**, on newer inputs
(planet 2026-12-14, AllThePlaces 2026-12-19, so the release is
`2026-12-21`). It's the first run that logs CPU time, CPU steal and
page faults with each step
([#1263](https://github.com/brawer/osmdiffs/pull/1263)):

- Steal was low throughout: under 3% of the host's time in most
  steps, and at most 7%, in `build_edits_by_key`. So the host of this run wasn't much contended. Whether the hosts of
  the slow runs before were can't be told from their logs.
- `conflate` went from 181 to 141 minutes. Matching, from
  `conflate.departments: done` to `conflate.match: ATP features
  without a matcher`, took 94 minutes against 141, back to the 93 of
  v0.9.9, for 193 million candidates (189 million). `conflate` used
  3.6 of the 6 CPUs (CPU time over wall time).
- Steps whose code didn't change got faster again, by as much as they
  had slowed down in v0.9.10: `render_edits_overview` 14 → 9 minutes,
  `render_edits_detail` 13 → 11, `render_edit_count_cells` 7 → 5,
  `extract_edits_context` 7 → 3. That supports the slower host as the
  cause of most of v0.9.10's slowdown.
- `make_edits` is the one step that got much slower, from 36 to 56
  minutes, for 1% more edits. Its main pass, between `make_edits:
  spiders allowed to edit recycling containers` and `make_edits:
  address suggestions`, took 42 minutes against 26, and runs mostly on
  one core (72 minutes of CPU time in 56). This release gave the
  warnings codes and parameters
  ([#1302](https://github.com/brawer/osmdiffs/issues/1302)) and added
  the likely camera shifts
  ([#1297](https://github.com/brawer/osmdiffs/issues/1297)) and the
  position warnings
  ([#1328](https://github.com/brawer/osmdiffs/issues/1328)). The time
  went into checking phone numbers
  ([#1334](https://github.com/brawer/osmdiffs/issues/1334)): the
  `invalid_phone` warnings of
  [#1177](https://github.com/brawer/osmdiffs/issues/1177) parse every
  phone and fax number of every source, and the `phonenumber` crate
  keeps the regular expressions of all threads in one cache of 100
  entries behind one lock. Numbers from many countries keep evicting
  each other's patterns, and each miss compiles one while the other
  threads wait. On the 2.68 million phone numbers of the AllThePlaces
  run of 2026-12-12, in random order, the phone checks of a source
  (`invalid_number_warnings`, `valid_numbers` and `format_phone`) took
  1,525 µs a number on 4 threads. Now each thread has its own
  database (`src/utils/phone.rs`), and `make_edits` decides the OSM
  features in spatial order, by the S2 cell of their position, so a
  thread sees the numbers of one country after another and a cache of
  256 patterns holds them. Sorted by country, the same numbers take
  1.5 µs to parse and validate. On Switzerland, Austria, Belgium and
  Luxembourg with every row twenty times, the decide loop took 13.7
  seconds against 29.5 on `main`, with the same peak memory and the
  same `edits.parquet`.
- The new `write_details` took 3 minutes, for a `details.zip` of
  1.13GB in 185,616 blocks.

The largest `rss_anon_bytes` was 1.3GiB, in `conflate.match`.

**v0.10.1 took 7h35m, 2h05m less than v0.10.0**, on the planet of
2026-12-21 and the same AllThePlaces run as v0.10.0 (2026-12-19). The
release version was again `2026-12-21`, so, as in v0.9.9, the weekly
spider comparisons didn't run and `make_edits` logged "not checking
spider health" ([#1230](https://github.com/brawer/osmdiffs/issues/1230)).
Steal stayed under 1.5% in every step.

- The conflation map is gone
  ([#1339](https://github.com/brawer/osmdiffs/pull/1339)): no
  `render_conflated_*` and `join_conflated_tiles`, which took 128
  minutes in v0.10.0, and no 2.49GB `conflated.pmtiles`. The slimmer
  `edits.pmtiles` is 0.91GB, against 1.98GB.
- `make_edits` took **12 minutes** instead of 56
  ([#1334](https://github.com/brawer/osmdiffs/issues/1334)), with 25
  minutes of CPU time against 71, for 1.6% more edits (2,098,934).
- `conflate` went from 141 to **187 minutes**, and its CPU time from
  510 to 758 minutes, on an equally quiet host. Matching, from
  `conflate.departments: done` to `conflate.match: ATP features
  without a matcher`, took 137 minutes against 94, for the same 7.5
  million ATP features and 194 million candidates (193). It was 1.4–1.5
  times slower evenly from start to end, so it's no one region but
  something every feature pays, most likely the new address code
  (the context's city, neighbourhood and postcode, the street
  lookups). Learning `addr:state`, `addr:city` and now `addr:postcode`
  from OSM took 5.9 minutes against 2.8. See
  [#1368](https://github.com/brawer/osmdiffs/issues/1368).

  Most of the extra time was kernel time, not our code: `conflate`'s
  `cpu_system_seconds` went from 15,596 to 26,990 (260 → 450
  minutes), and `cpu_user_seconds` only from 15,023 to 18,550. Major
  page faults stayed at 1.08 million. The image is a static musl
  binary, and musl's `malloc` hands freed memory back to the kernel
  so eagerly that every allocation can cost page faults, so the new
  address code's extra allocations cost far more in the kernel than
  in the code itself. On Île-de-France with AllThePlaces of
  2026-12-19, a musl build of v0.10.1 took 249 seconds for the match
  loop, with 631 s user and 309 s system time; with mimalloc as the
  global allocator, it took 28 seconds, with 187 s user and 5 s
  system time, and wrote the same `conflated.parquet`. A glibc build
  took 28 seconds too. From v0.10.2 on, the binary uses mimalloc.
- `import_osm.streets` went from 17 to 24 minutes, as it now also
  reads the houses of `associatedStreet` relations and builds the
  house-number index for Japan.
- `write_details` took 6 minutes against 3. `details.zip` grew from
  1.13 to 1.26GB and from 185,616 to 194,920 blocks: the address
  context with city, neighbourhood and postcode made the JSON of a
  block 28% larger (50.9KB against 39.8KB on average), so the 64KB cap
  now cuts 16% of the blocks short of 32 rows. Deflated, a block is
  still small: 6.35KB on average (5.97), p99 9.7KB
  ([#1324](https://github.com/brawer/osmdiffs/issues/1324)).

The workdir peaked at 214.1GB (212.6GB in v0.10.0). The largest
`rss_anon_bytes` was 1.8GiB, in `conflate.deletion_candidates`.

**v0.10.2 took 3h31m, 4h04m less than v0.10.1**, on the same planet
(2026-12-21) and a newer AllThePlaces run (2026-12-26 for most
spiders), so the release is `2026-12-30`. Unlike v0.10.1, it
compared its spiders with last week's (`compared_with_last_week:
true`), and `make_edits` left out 29 unhealthy spiders. The run did more work, not less: 8.00 million ATP
features against 7.55, 2,218,727 edits against 2,098,934 (+5.7%), all
with distinct ids. Steal stayed under 2.2% in every step.

- `conflate` took **46 minutes** instead of 187, with 84 minutes of
  CPU time instead of 759
  ([#1373](https://github.com/brawer/osmdiffs/pull/1373), fixing
  [#1368](https://github.com/brawer/osmdiffs/issues/1368)). With
  mimalloc, its `cpu_system_seconds` fell from 26,990 to 203, and
  `cpu_user_seconds` from 18,550 to 4,859. Matching, from
  `conflate.departments: done` to `conflate.match: ATP features
  without a matcher`, took **9 minutes** against 137, about the ratio
  measured on Île-de-France (249 → 28 seconds). Writing took 19
  minutes, as before, and is now the largest part.
- Every step of our own code got faster: `import_osm` 122 → 62
  minutes (system time 9,653 → 1,749 seconds), `import_osm.streets`
  24 → 9, `make_edits` 12 → 8, `write_details` 6 → 2,
  `collect_wikidata_ids` 5 → 1, `compute_spider_stats` 4 → 1. Steps
  that run tippecanoe, which doesn't link our allocator, didn't:
  `render_edits_overview` 11 → 13, `render_edits_detail` 10 → 11.
- The edits tiles took 45 minutes instead of 74, since `edits.pmtiles`
  lost its `context` layer
  ([#1341](https://github.com/brawer/osmdiffs/pull/1341)): no
  `render_edits_context_overview` and `_detail` (19 minutes), and
  `join_edits_tiles` took 14 minutes against 22. `edits.pmtiles` is
  0.56GB, against 0.91GB, and has only the `edits` and
  `edit_count_cells` layers. `build_edits_by_key` took 15 minutes
  against 13, as it now writes the context points of a key at z12 in
  a pass of their own.
- `details.zip` grew from 1.26 to 1.38GB and from 194,920 to 207,280
  blocks, for 6% more rows. About 9% of its rows now have
  `atp.position` ([#1343](https://github.com/brawer/osmdiffs/issues/1343)).

The workdir peaked at 206.7GB. The largest `rss_anon_bytes` was
1.9GiB, in `conflate.deletion_candidates`, so mimalloc's heap is about
as large as musl's.

**v0.10.3 took 3h22m, 9 minutes less than v0.10.2**, on a newer
planet (2026-12-28) and the same AllThePlaces run as v0.10.2
(2026-12-26, which finished 2026-12-30T07:16Z). So the release was
again `2026-12-30`, for the third time after v0.9.9 and v0.10.1: the
weekly spider comparisons didn't run, `make_edits` logged "not
checking spider health", and `datapackage.json` kept its `version`
([#1230](https://github.com/brawer/osmdiffs/issues/1230)). Of the 29
spiders that v0.10.2 left out as unhealthy, 5 are back with 1,264
modifies (`h_r_block` 844, `systeme_u` 375, `the_coffee_club_au` 43).
Steal stayed under 0.4% in every step. It's the first run that
writes a metrics cube and `metrics-history.zip`.

- The many new address rules cost nothing: `conflate` took 44 minutes
  against 46, with 74 minutes of CPU time against 84, and matching
  took 7 minutes against 9. The street lookups found 3,792,865
  addresses against 3,639,539 (+4.2%), and left 1,161,621 lines
  unsplit against 1,241,108.
- `make_edits` took 8 minutes, as before, for 2,358,943 edits against
  2,218,727 (+6.3%), all with distinct ids. Nearly all of the growth is
  address suggestions, which are now on in Switzerland, Germany,
  France and the UK ([#1419](https://github.com/brawer/osmdiffs/pull/1419)):
  329,600 suggested, the `address` topic 240,244 → 444,096 edits.
  Shared phones, faxes and websites
  ([#1411](https://github.com/brawer/osmdiffs/issues/1411)) add 88,734
  values to modifies and 52,898 to creates, and post office boxes
  1,741 `contact:pobox`, with 172 `contact:postcode` and 148
  `contact:city` ([#1414](https://github.com/brawer/osmdiffs/issues/1414)).
- `compute_metrics` took 27 seconds, for a cube of 55,633 rows and
  602KB, and `build_metrics_history` 3 seconds, for a
  `metrics-history.zip` of 7.3MB (12,605 entries, 82MB inflated). Its
  log line says `cubes: 2`, since the run counts the cube it has just
  uploaded both as fetched and as its own; the history has one
  release.
- `import_osm` took 55 minutes against 62, `details.zip` is 1.38GB in
  207,356 blocks (207,280), and `edits.pmtiles` 0.58GB (0.56GB).

The workdir peaked at 207.1GB. The largest `rss_anon_bytes` was
2.2GiB, in `conflate.deletion_candidates`.

**Memory:** the cgroup sits at its 8GiB limit with page cache in every
run. The largest `rss_anon_bytes`, seen in `conflate.match`'s progress
records rather than at step boundaries, was 1.1–1.2GiB from v0.9.3 to
v0.9.7, and 2.3GiB in v0.9.8, in `conflate.deletion_candidates`. That
run had twice as many coverage radii (161k, against 80k) and a third
more name countries, which may explain it. It's not the Australian
address spiders of the disk section above: their CC-BY-4.0 data is
`not_for_osm`, so `import_atp` drops all of it. It's well below the
limit, but each GiB of heap is a GiB less page cache. In v0.9.9,
after the street-name cache shrank
([#1184](https://github.com/brawer/osmdiffs/pull/1184)), the largest
was 1.4GiB, again in `conflate.deletion_candidates`, and the heap
at the end of `conflate` was 0.4GiB, against 1.5GiB in v0.9.8.

## Serving the outputs (CDN)

Nothing serves the pipeline’s outputs to the public yet. The intent is
to put them behind the same [Bunny](https://bunny.net) CDN that
[`osmviews`](https://github.com/brawer/osmviews) uses, sharing one
account and one OpenTofu config
([`brawer/production`](https://github.com/brawer/production), `bunny/`).
The CDN and its edge-cache rules for `osmdiffs` are **already
provisioned** there, against `osmdiffs.brawer.ch` — so this section is
about the shape the pipeline’s uploads must take, not infra still to
build.

### The `/data/` contract

Bunny serves objects straight from the storage bucket and cannot attach
per-object response headers, so caching is driven entirely by URL
patterns in
[`bunny/cdn.tf`](https://github.com/brawer/production/blob/main/bunny/cdn.tf).
Two rules apply under `https://<host>/data/`:

- **`data/datapackage.json` — 60 s TTL.** The one object allowed to
  change at a stable URL: a
  [Frictionless Data Package](https://datapackage.org/) descriptor,
  overwritten in place every run, listing that run’s files with byte
  sizes and SHA-256 hashes. It is the update-check target — a client
  GETs ~1 KB and compares `version`. 60 s (a little more across cache
  tiers) is then the whole propagation delay of a new run; **the
  pipeline never purges the CDN** and never needs a Bunny account
  credential.

- **everything else under `data/` — long TTL**
  (`local.immutable_max_age` in `cdn.tf`: 600 s today, moving to 30
  days). Matched as a *negative* rule — “under `data/` and not
  `datapackage.json`” — so new file types need no config change.

That negative match is the load-bearing invariant:

> **`data/datapackage.json` is the only object the pipeline may
> overwrite. Every other published file must carry an immutable URL** —
> a date *and* a content hash in the name.

Reusing a name for changed bytes would serve stale data from cache for
up to the long TTL, recoverable only with a manual purge. Upload the
dated files first and `datapackage.json` last, so “the manifest lists
file X” always implies X is already there.

Pruning old runs to save storage is fine — a deleted dated object just
starts returning 404, and the CDN caches that 404 correctly. Replacing
a published object is not.

### Garbage collection

After the manifest is up, the pipeline deletes old files from `data/`
(`collect_garbage`, see
[`gc.rs`](../src/pipeline/gc.rs) and
[#1164](https://github.com/brawer/osmdiffs/issues/1164)). It can't just
delete whatever the new manifest doesn't list: the web app reads the
manifest when a tab opens and keeps reading that release's files for as
long as the tab stays open. It rechecks only about once a day, and shows
a banner rather than reloading while someone is busy, so a tab can stay
on an older release for days. Its spider page also reads the
`spider-stats.parquet` that the current one names as its predecessor.

So just before replacing the manifest, the pipeline adds the release it
replaces to `gc/superseded.json` (outside `data/`), and if it can't read
or write that, the run fails rather than forget a release that people
may have open. Garbage collection then keeps:

- whatever the live manifest lists, and the `spider-stats.parquet` that
  its own file names;
- the release replaced last, however long ago, so a tab opened just
  before a release keeps working at least until the next one;
- any other release replaced within the last 7 days, so a test run or a
  re-run doesn't push the release people have open out of the history;
- for each kept release, the `spider-stats.parquet` it compares with;
- anything uploaded within the last 2 days, which may belong to a run
  that is still uploading.

It deletes the files of releases that drop out of the history, and, if
the bucket can be listed, anything else directly under `data/`, such as
the leftovers of failed or test runs. With weekly releases that keeps
two releases (about 10.5 GB as of December 2026), and three for a week
after a re-run. A failed run never deletes anything, and a failure in
garbage collection itself is logged without failing the run; the next
run tries again. Each deleted file and the totals are logged with a
`gc:` prefix.

Listing is best effort. Our S3 client asks for `encoding-type=url` and
insists that the answer uses it, which Bunny doesn't document for
ListObjectsV2. If listing fails, the log says so (`gc: could not list
the bucket`), and only files named in the history are deleted; the
leftovers from before garbage collection existed then need a one-time
manual `aws s3 rm`.

### What the pipeline publishes

The `PUBLIC_S3_*` bucket, mostly under `data/`:

| Key | Notes |
|---|---|
| `data/conflated-<YYYYMMDD>-<hash8>.parquet` | the data product |
| `data/conflated-<YYYYMMDD>-<hash8>.cdx.json` | its CycloneDX provenance BOM as a standalone sidecar (`<hash8>` is the Parquet's, so the two names pair) |
| `data/spider-stats-<YYYYMMDD>-<hash8>.parquet` | per-spider statistics; debugging aid |
| `data/edits-<YYYYMMDD>-<hash8>.parquet` | suggested edits; experimental format, may change without notice |
| `data/details-<YYYYMMDD>-<hash8>.zip` | what the map of the edits shows after a click, in blocks; see [`DETAILS.md`](outputs/DETAILS.md) |
| `data/edits-<YYYYMMDD>-<hash8>.pmtiles` | map of the suggested edits; visualization aid, see [`EDITS_TILES.md`](outputs/EDITS_TILES.md) |
| `data/edits-by-key-<YYYYMMDD>-<hash8>.zip` | the edits by spider and Wikidata ID, for the map; visualization aid |
| `data/metrics-history-<YYYYMMDD>-<hash8>.zip` | the project metrics of every release, rebuilt from the internal metrics cubes, for the dashboard; see [`METRICS_HISTORY.md`](outputs/METRICS_HISTORY.md) |
| `data/datapackage.json` | the manifest, overwritten each run, uploaded last |
| `gc/superseded.json` | the releases the manifest replaced, for [garbage collection](#garbage-collection); overwritten each run |

`<YYYYMMDD>` is `max(AllThePlaces run end, OSM planet replication)` —
the date the AllThePlaces run *finished*, not when it started, since its
spiders keep scraping until then (often several days) — the same
input-anchored date the provenance BOM uses (see
[`TECHNICAL_DESIGN.md`](TECHNICAL_DESIGN.md#reproducibility-and-restarts)),
so a rebuild from the same inputs produces the same names. `<hash8>` is
the first 8 hex characters of the file's SHA-256: an identical rebuild
re-`PUT`s an identical key (a no-op); a *different* dataset the same day
lands on a different key rather than clobbering the first. The pipeline
logs a `WARN` if it's about to replace an existing dated object — if
that isn't a retry of the day's run, prune that day's `data/` objects
first (pruning is explicitly fine; replacing is not).

`datapackage.json`'s `version` (the anchor date) and its `conflated` /
`bom` resource entries are reproducible; the two PMTiles resource
entries carry per-run hashes (tippecanoe output isn't bit-stable) and so
is the manifest as a whole — acceptable, since the PMTiles are a
debugging aid, not a data product.

**First production run:** do it by hand and check
`https://<host>/data/datapackage.json` on the CDN looks right before
wiring up a cron. The first run against the real public bucket + CDN
(2026-11-07, see "A second real run" above) published as designed.

### Still open

- CORS headers on `/data/*`, needed if a browser reads the outputs
  directly —
  [brawer/production#10](https://github.com/brawer/production/issues/10).

## What to watch

For the checks after each weekly run, including the spiders whose
data likely has a bug, see [`WEEKLY_REVIEW.md`](WEEKLY_REVIEW.md).

Everything below comes straight out of `pipeline.log` (see
[`LOGGING.md`](LOGGING.md)) — no separate monitoring system needed to
get started:

- **OOM**: exit code 137, or an OOM-kill signature in `dmesg`/
  `journalctl -k` — the definitive failure signal. A killed step’s own
  “end” log record is simply missing, not an error entry, so don’t
  rely on `pipeline.log` alone to notice this; check the container’s
  own exit status too.
- **Approaching the limit**: a `WARN` fires automatically once
  `cgroup_current_bytes` crosses 85% of `cgroup_max_bytes`, at any
  step — an early signal ahead of an actual kill.
- **The page-cache design holding up**: during `conflate.match`
  specifically, `rss_file_bytes` should dominate `rss_bytes` (reclaimable
  cache, not heap) — if that ratio drops, something’s changed about the
  access pattern this design depends on.
- **Step timings drifting**: `import_osm`’s own sub-steps
  (`import_osm.open`/`.prune`/`.assemble`/`.index`, logged
  individually as of
  [#761](https://github.com/brawer/osmdiffs/pull/761)) and the planet
  download (`fetch_inputs.osm`, part of `import_osm` as
  `import_osm.fetch` before
  [#830](https://github.com/brawer/osmdiffs/issues/830)) are worth
  watching over time as the planet grows — a slow drift is expected;
  a sudden jump on an otherwise-unchanged config is worth investigating
  the way this document’s own `--mem-limit` sweep did.

## Cost

Real Hetzner Cloud pricing as of 2026-08 (`cpx42`, `fsn1`/`hel1`,
excluding VAT): **€0.1114/hour**. A weekly full-planet run at the
recommended 8GB config takes ~2h43m, so:

- **~€0.30 per run** in compute, plus a few cents of volume cost for
  its few-hour lifetime (volumes bill per GB-month;
  `€0.0572`/GB-month, negligible unless kept around persistently
  between runs).
- **~€1.30/month** at a weekly cadence — compute only. Not included:
  S3-compatible storage for the actual output, egress/traffic, or any
  larger instance chosen for genuine margin beyond this document’s
  bare sizing numbers.

This is Hetzner-specific pricing, from the same provider
`scripts/test-on-hetzner` tests against — an actual production
deployment might land on different infrastructure entirely; treat the
euro figures as an order-of-magnitude anchor, not a quote.

**Infomaniak Public Cloud, one real run (2026-09-16)**: the single clean
full-planet run this document’s “A first real run” section describes above
— one data point, not a sweep, but the only one available so far. In CHF
(tax included), at rates read directly from the account’s own API:

- Compute: `a8-ram16-disk20-perf1` (8 vCPU / 16GB RAM — the smallest
  flavor covering this document’s recommended 6 vCPU / 8GB pod request
  with headroom), `CHF 0.0374`/hour, for the run’s actual 5h55m: **≈ CHF
  0.22**.
- Storage: the 250GB ephemeral scratch volume (Ceph, `perf1` tier — 500
  IOPS / 200MB/s), `CHF 0.00012`/GB/hour, for the same 5h55m: **≈ CHF
  0.18**.
- **≈ CHF 0.40 per run**, compute and scratch storage together — the same
  order of magnitude as the Hetzner figure above.

Not included: the Kubernetes cluster this ran on has a free control plane
at Infomaniak, but needs at least one node running permanently regardless
of whether a job is active — an unavoidable baseline cost this per-run
figure doesn’t capture, and not quantified here since it depends on how
the cluster ends up shared/scheduled, not on this pipeline.

**UpCloud via kube-shim, one real run (2026-11-07)**: the run described
in "A second real run" above, `de-fra1`, at rates from UpCloud's own
price API (EUR):

- Compute: `CLOUDNATIVE-6xCPU-16GB`, €0.1101/hour, plus its separately
  billed 10GB boot disk (standard tier) and IPv4 address: **€0.1161/hour**.
  The worker VM existed for 4h48m, from creation to deletion: **≈ €0.56**.
- Storage: the 250GB MaxIOPS scratch volume, €0.00031/GB/hour, so
  **€0.0775/hour**, for its 4h48m lifetime: **≈ €0.37**. On this
  platform the scratch volume costs about two thirds as much per hour as
  the server, so run time matters as much as the hourly rate.
- **≈ €0.93 per run**, about €4/month at a weekly cadence. kube-shim's own
  FOCUS cost report gives the same figure (€0.928: VM, boot disk, IPv4
  and scratch, each for 4.79 h).
- The 12-CPU run (see above), on `CLOUDNATIVE-12xCPU-24GB` at
  €0.1339/hour plus the same extras and scratch, for 5.67 h: **≈ €1.23**.
  It was slower and more expensive.

Not included: the kube-shim control-plane host itself, which runs
permanently but is shared by every job scheduled on it, not specific to
this pipeline. Today it's on UpCloud's legacy `1xCPU-1GB` plan (≈
€8/month). The current `STARTER-1xCPU-1GB` plan (≈ €3/month) would do
just as well
([brawer/kube-shim#143](https://github.com/brawer/kube-shim/issues/143)).
