//! Logs warnings about spiders whose opening hours or contacts changed
//! since last week in a way that usually means a broken spider, so
//! that whoever reviews a weekly run sees them in `pipeline.log`
//! instead of only in the edits; see `docs/WEEKLY_REVIEW.md` and
//! brawer/osmdiffs#1042.
//!
//! Compares this week's `spider-stats.parquet` with last week's, which
//! `fetch_inputs.previous` downloads into the workdir, like
//! `spider_churn`. For `opening_hours`, `phone`, `email` and `website`,
//! it warns about a spider whose share of features with the tag halved,
//! whose share of values that don't parse jumped, whose agreement with
//! OSM on matched pairs dropped (`opening_hours` and `phone` only), or
//! whose most common value took over; and about a spider that passed
//! the opening-hours gate of the edits step last week and fails it this
//! week. Contacts have no such gate; the warnings are how a broken
//! spider's contacts get noticed (see "Modify: contact tags" in
//! `docs/notes/2026-11-23-edits-parquet.md`). A spider
//! new this week has nothing to compare with, and one that broke at its
//! source is `spider_churn`'s.
//!
//! The thresholds are starting points. On the 2026-11-16 and 2026-11-23
//! files they give 12 warnings and 2 gate failures, such as
//! `amplifon`, whose phone numbers went from 8% to 56% one number, and
//! `staples`, whose new features lack hours and websites.
//!
//! Like `spider_churn`, this never fails the pipeline.

use super::edits::{Verdict, gate_verdicts};
use anyhow::{Context, Result};
use arrow::array::{Array, ListArray, RecordBatch, StringArray, StructArray, UInt64Array};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;

/// The `values` keys whose coverage, unparsed share and most common
/// value we compare.
const VALUE_KEYS: [&str; 4] = ["opening_hours", "phone", "email", "website"];

/// The `tags` whose agreement with OSM we compare. Websites differ
/// whenever ATP gives a store page and OSM the brand's home page, and
/// few spiders have enough emails on both sides.
const AGREEMENT_TAGS: [&str; 2] = ["opening_hours", "phone"];

/// The fewest features with a tag, last week and for the shares of
/// unparsed and most common values also this week, for a spider to be
/// compared on that tag.
const MIN_FEATURES: u64 = 100;

/// The share of last week's share of features with a tag that a
/// spider may keep this week before its coverage counts as dropped.
const COVERAGE_FACTOR: f64 = 0.5;

/// How far the share of unparsed values must rise, as a fraction.
const MIN_UNPARSED_JUMP: f64 = 0.2;

/// The fewest matched pairs with a tag on both sides, in both weeks,
/// for a spider's agreement with OSM to be compared, and how far it
/// must drop. Over a few pairs, 20 points are chance.
const MIN_PAIRS: u64 = 50;
const MIN_AGREEMENT_DROP: f64 = 0.2;

/// How far the share of the most common value must rise, or the share
/// above which it counts when the spider crosses it this week.
const MIN_TOP_JUMP: f64 = 0.2;
const MAX_TOP_SHARE: f64 = 0.9;

/// What [review] reads of one spider in one week.
#[derive(Clone, Debug, Default, PartialEq)]
struct Week {
    rows: u64,
    /// By key of [VALUE_KEYS].
    values: BTreeMap<&'static str, Values>,
    /// By tag of [AGREEMENT_TAGS]: agreeing and differing pairs.
    pairs: BTreeMap<&'static str, (u64, u64)>,
    /// By gate; so far only `opening_hours`.
    gates: BTreeMap<&'static str, Verdict>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Values {
    features: u64,
    unparsed: Option<u64>,
    top: u64,
}

impl Values {
    fn unparsed_share(&self) -> Option<f64> {
        Some(self.unparsed? as f64 / self.features as f64)
    }

    fn top_share(&self) -> f64 {
        self.top as f64 / self.features as f64
    }
}

/// What changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Signal {
    Coverage,
    Unparsed,
    Agreement,
    TopValue,
}

impl Signal {
    const ALL: [Signal; 4] = [
        Signal::Coverage,
        Signal::Unparsed,
        Signal::Agreement,
        Signal::TopValue,
    ];

    fn message(self) -> &'static str {
        match self {
            Signal::Coverage => "spider_hours_contacts: share of features with the tag dropped",
            Signal::Unparsed => "spider_hours_contacts: share of unparsed values jumped",
            Signal::Agreement => "spider_hours_contacts: agreement with OSM dropped",
            Signal::TopValue => "spider_hours_contacts: most common value took over",
        }
    }
}

/// A share that changed since last week, over `previous_n` and
/// `current_n` features or pairs.
#[derive(Debug, PartialEq)]
struct Finding<'a> {
    spider: &'a str,
    tag: &'static str,
    signal: Signal,
    previous: f64,
    current: f64,
    previous_n: u64,
    current_n: u64,
}

/// A spider that passed a gate of the edits step last week and doesn't
/// this week.
#[derive(Debug, PartialEq)]
struct GateFailure<'a> {
    spider: &'a str,
    gate: &'static str,
    verdict: Verdict,
}

fn findings<'a>(
    previous: &'a BTreeMap<String, Week>,
    current: &'a BTreeMap<String, Week>,
) -> (Vec<Finding<'a>>, Vec<GateFailure<'a>>) {
    let mut found = Vec::new();
    let mut gates = Vec::new();
    for (spider, c) in current {
        let Some(p) = previous.get(spider) else {
            continue;
        };
        for key in VALUE_KEYS {
            let (Some(pv), cv) = (p.values.get(key), c.values.get(key).copied()) else {
                continue;
            };
            let cv = cv.unwrap_or_default();
            if pv.features < MIN_FEATURES || p.rows == 0 {
                continue;
            }
            let mut push = |signal, previous, current, previous_n, current_n| {
                found.push(Finding {
                    spider,
                    tag: key,
                    signal,
                    previous,
                    current,
                    previous_n,
                    current_n,
                });
            };
            let before = pv.features as f64 / p.rows as f64;
            if c.rows > 0 {
                let now = cv.features as f64 / c.rows as f64;
                if now <= COVERAGE_FACTOR * before {
                    push(Signal::Coverage, before, now, p.rows, c.rows);
                }
            }
            if cv.features < MIN_FEATURES {
                continue;
            }
            if let (Some(before), Some(now)) = (pv.unparsed_share(), cv.unparsed_share())
                && now - before >= MIN_UNPARSED_JUMP
            {
                push(Signal::Unparsed, before, now, pv.features, cv.features);
            }
            let (before, now) = (pv.top_share(), cv.top_share());
            if now - before >= MIN_TOP_JUMP || (now > MAX_TOP_SHARE && before <= MAX_TOP_SHARE) {
                push(Signal::TopValue, before, now, pv.features, cv.features);
            }
        }
        for tag in AGREEMENT_TAGS {
            let (Some(&(pa, pd)), Some(&(ca, cd))) = (p.pairs.get(tag), c.pairs.get(tag)) else {
                continue;
            };
            if pa + pd < MIN_PAIRS || ca + cd < MIN_PAIRS {
                continue;
            }
            let before = pa as f64 / (pa + pd) as f64;
            let now = ca as f64 / (ca + cd) as f64;
            if before - now >= MIN_AGREEMENT_DROP {
                found.push(Finding {
                    spider,
                    tag,
                    signal: Signal::Agreement,
                    previous: before,
                    current: now,
                    previous_n: pa + pd,
                    current_n: ca + cd,
                });
            }
        }
        for (&gate, &verdict) in &c.gates {
            // Too few pairs this week is a smaller spider, which
            // `spider_churn` reports if it lost features.
            if matches!(verdict, Verdict::Fail | Verdict::Template)
                && p.gates.get(gate) == Some(&Verdict::Pass)
            {
                gates.push(GateFailure {
                    spider,
                    gate,
                    verdict,
                });
            }
        }
    }
    found.sort_by_key(|f| (f.signal, f.tag, f.spider));
    (found, gates)
}

/// A fraction rounded to three digits, for the log.
fn rounded(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Reads what [findings] needs of each spider in `path`, a
/// `spider-stats.parquet` file.
fn read(path: &Path) -> Result<BTreeMap<String, Week>> {
    let file = File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(file)
        .with_context(|| format!("could not read {path:?}"))?
        .build()?;
    let mut weeks = BTreeMap::new();
    for batch in reader {
        let batch = batch.with_context(|| format!("could not read {path:?}"))?;
        let spiders = column::<StringArray>(&batch, "spider")?;
        let rows = column::<UInt64Array>(&batch, "rows")?;
        let values = column::<ListArray>(&batch, "values")?;
        let tags = column::<ListArray>(&batch, "tags")?;
        for i in 0..batch.num_rows() {
            let mut week = Week {
                rows: rows.value(i),
                ..Week::default()
            };
            let v = values.value(i);
            let v = v
                .as_any()
                .downcast_ref::<StructArray>()
                .context("values items are not structs")?;
            let (key, atp, unparsed, top) = (
                field::<StringArray>(v, "key")?,
                field::<UInt64Array>(v, "atp")?,
                field::<UInt64Array>(v, "unparsed")?,
                field::<UInt64Array>(v, "top_value_atp")?,
            );
            for j in 0..v.len() {
                if let Some(&k) = VALUE_KEYS.iter().find(|k| **k == key.value(j)) {
                    week.values.insert(
                        k,
                        Values {
                            features: atp.value(j),
                            unparsed: unparsed.is_valid(j).then(|| unparsed.value(j)),
                            top: top.value(j),
                        },
                    );
                }
            }
            let t = tags.value(i);
            let t = t
                .as_any()
                .downcast_ref::<StructArray>()
                .context("tags items are not structs")?;
            let (tag, agreeing, differing) = (
                field::<StringArray>(t, "tag")?,
                field::<UInt64Array>(t, "agreeing")?,
                field::<UInt64Array>(t, "differing")?,
            );
            for j in 0..t.len() {
                if let Some(&k) = AGREEMENT_TAGS.iter().find(|k| **k == tag.value(j)) {
                    week.pairs
                        .insert(k, (agreeing.value(j), differing.value(j)));
                }
            }
            weeks.insert(spiders.value(i).to_string(), week);
        }
    }
    for ((spider, gate), verdict) in gate_verdicts(path)? {
        if let Some(week) = weeks.get_mut(&spider) {
            week.gates.insert(gate, verdict);
        }
    }
    Ok(weeks)
}

fn column<'a, T: 'static>(batch: &'a RecordBatch, name: &str) -> Result<&'a T> {
    batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref::<T>())
        .with_context(|| format!("no column {name:?} of the expected type"))
}

fn field<'a, T: 'static>(s: &'a StructArray, name: &str) -> Result<&'a T> {
    s.column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref::<T>())
        .with_context(|| format!("no field {name:?} of the expected type"))
}

/// Logs warnings about the spiders in `current`, this week's
/// `spider-stats.parquet`, compared with `previous`, the basename of
/// last week's, which `fetch_inputs.previous` put into `workdir`.
pub fn review(current: &Path, previous: Option<&str>, workdir: &Path) {
    let Some(previous) = previous else {
        log::info!(
            compared_with_last_week = false;
            "spider_hours_contacts: review"
        );
        return;
    };
    if let Err(err) = try_review(current, previous, workdir) {
        log::warn!(
            previous = previous,
            error = format!("{err:#}").as_str();
            "spider_hours_contacts: could not compare spiders with last week"
        );
    }
}

fn try_review(current: &Path, previous: &str, workdir: &Path) -> Result<()> {
    let old = read(&workdir.join(previous))?;
    let new = read(current)?;
    let (found, gates) = findings(&old, &new);
    for f in &found {
        log::warn!(
            spider = f.spider,
            tag = f.tag,
            previous = rounded(f.previous),
            current = rounded(f.current),
            previous_of = f.previous_n,
            current_of = f.current_n;
            "{}", f.signal.message()
        );
    }
    for g in &gates {
        log::warn!(
            spider = g.spider,
            gate = g.gate,
            verdict = g.verdict.as_str();
            "spider_hours_contacts: spider no longer passes the opening_hours gate"
        );
    }
    let count = |s: Signal| found.iter().filter(|f| f.signal == s).count();
    let [coverage, unparsed, agreement, top] = Signal::ALL.map(count);
    log::info!(
        previous = previous,
        spiders = new.len(),
        coverage_drops = coverage,
        unparsed_jumps = unparsed,
        agreement_drops = agreement,
        top_value_jumps = top,
        gate_failures = gates.len(),
        compared_with_last_week = true;
        "spider_hours_contacts: review"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(features: u64, unparsed: u64, top: u64) -> Values {
        Values {
            features,
            unparsed: Some(unparsed),
            top,
        }
    }

    fn week(rows: u64, key: &'static str, v: Values) -> Week {
        Week {
            rows,
            values: BTreeMap::from([(key, v)]),
            ..Week::default()
        }
    }

    fn signals(previous: Week, current: Week) -> Vec<(Signal, f64, f64)> {
        let p = BTreeMap::from([("s".to_string(), previous)]);
        let c = BTreeMap::from([("s".to_string(), current)]);
        findings(&p, &c)
            .0
            .iter()
            .map(|f| (f.signal, rounded(f.previous), rounded(f.current)))
            .collect()
    }

    #[test]
    fn coverage() {
        // `staples`: many new features, few of them with hours.
        assert_eq!(
            signals(
                week(893, "opening_hours", values(892, 0, 125)),
                week(6463, "opening_hours", values(2888, 0, 404)),
            ),
            [(Signal::Coverage, 0.999, 0.447)]
        );
        // Gone altogether.
        assert_eq!(
            signals(
                week(1000, "phone", values(800, 0, 1)),
                Week {
                    rows: 1000,
                    ..Week::default()
                },
            ),
            [(Signal::Coverage, 0.8, 0.0)]
        );
        // Small spiders, and spiders without rows, aren't compared.
        assert!(
            signals(
                week(99, "phone", values(99, 0, 1)),
                week(99, "phone", values(1, 0, 1))
            )
            .is_empty()
        );
        assert!(signals(week(1000, "phone", values(800, 0, 1)), Week::default()).is_empty());
        // A third less is no warning.
        assert!(
            signals(
                week(1000, "phone", values(900, 0, 1)),
                week(1000, "phone", values(600, 0, 1))
            )
            .is_empty()
        );
    }

    #[test]
    fn unparsed_and_top_value() {
        assert_eq!(
            signals(
                week(1000, "phone", values(1000, 50, 10)),
                week(1000, "phone", values(1000, 300, 10)),
            ),
            [(Signal::Unparsed, 0.05, 0.3)]
        );
        // `amplifon`: one number for more than half of its places.
        assert_eq!(
            signals(
                week(2288, "phone", values(2288, 0, 183)),
                week(5204, "phone", values(5204, 0, 2914)),
            ),
            [(Signal::TopValue, 0.08, 0.56)]
        );
        // Crossing 0.9 counts, staying above it doesn't.
        assert_eq!(
            signals(
                week(1000, "website", values(1000, 0, 850)),
                week(1000, "website", values(1000, 0, 950)),
            ),
            [(Signal::TopValue, 0.85, 0.95)]
        );
        assert!(
            signals(
                week(1000, "website", values(1000, 0, 950)),
                week(1000, "website", values(1000, 0, 990)),
            )
            .is_empty()
        );
        // Too few features this week to tell.
        assert!(
            signals(
                week(1000, "phone", values(200, 0, 1)),
                week(150, "phone", values(90, 80, 80)),
            )
            .is_empty()
        );
    }

    #[test]
    fn agreement() {
        let pairs = |agreeing, differing| Week {
            rows: 1000,
            pairs: BTreeMap::from([("phone", (agreeing, differing))]),
            ..Week::default()
        };
        assert_eq!(
            signals(pairs(80, 20), pairs(50, 50)),
            [(Signal::Agreement, 0.8, 0.5)]
        );
        assert!(signals(pairs(80, 20), pairs(65, 35)).is_empty());
        assert!(signals(pairs(40, 0), pairs(0, 40)).is_empty());
    }

    #[test]
    fn gates() {
        let gate = |hours| Week {
            gates: BTreeMap::from([("opening_hours", hours)]),
            ..Week::default()
        };
        let p = BTreeMap::from([
            ("a".to_string(), gate(Verdict::Pass)),
            ("b".to_string(), gate(Verdict::Pass)),
            ("c".to_string(), gate(Verdict::Pass)),
            ("d".to_string(), gate(Verdict::Fail)),
        ]);
        let c = BTreeMap::from([
            ("a".to_string(), gate(Verdict::Template)),
            ("b".to_string(), gate(Verdict::Fail)),
            // Too few pairs this week is `spider_churn`'s.
            ("c".to_string(), gate(Verdict::TooFew)),
            ("d".to_string(), gate(Verdict::Fail)),
            ("new".to_string(), gate(Verdict::Fail)),
        ]);
        assert_eq!(
            findings(&p, &c).1,
            [
                GateFailure {
                    spider: "a",
                    gate: "opening_hours",
                    verdict: Verdict::Template
                },
                GateFailure {
                    spider: "b",
                    gate: "opening_hours",
                    verdict: Verdict::Fail
                },
            ]
        );
    }
}
