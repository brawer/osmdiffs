//! Edits of `collection_times`: when post is collected from a post box
//! or parcel locker. See `docs/notes/2026-12-07-collection-times.md`.
//!
//! In AllThePlaces (ATP), nearly every `collection_times` is on a post
//! box of a national postal service; the others are on Deutsche Post's
//! Packstation parcel lockers and on An Post's post offices. So edits
//! go only to OSM post boxes and parcel lockers that an ATP feature of
//! the same kind matched as `same`. Post offices are left out: An Post
//! gives a time without weekdays (`17:00`), which in OSM's syntax would
//! mean every day, and on a post office the key may be about the
//! counter or about the box outside; its values agree with OSM's on 3
//! of 16 compared offices.
//!
//! Values are compared as weekly schedules of points in time, so `Mo-Fr
//! 17:00; Sa 17:00` agrees with `Mo-Sa 17:00`. Edits follow those of
//! [super::opening_hours]:
//!
//! - OSM's public-holiday rule (`PH off`, `Su,PH 10:00`) is kept when
//!   ATP has none of its own. ATP's `PH` rule counts only if it
//!   differs from its Sunday, as Japan Post's `Su,PH 10:00` does not.
//! - An OSM value with syntax beyond weekdays, times and `PH`, such as
//!   week numbers, school holidays or comments, gets no machine-made
//!   value: the change has the reason `needs_review`.
//! - An ATP value with such syntax, such as PostNord's alternating
//!   weeks (`week 01-53/2 Mo,We,Fr 09:00; week 02-52/2 Tu,Th 09:00`) or
//!   PostNL's Dutch weekdays (`Ma t/m Za 09:00`), makes no edit.
//!
//! Collection times change more often than mappers check them, so a
//! spider needs less agreement with OSM than for opening hours; see
//! [MIN_AGREEMENT] and [Gate].

use super::{Change, Reason, Tags, Verdict};
use crate::pipeline::warning::Warning;
use crate::utils::opening_hours::Difference;
use std::collections::{BTreeMap, HashSet};

/// The key, and the topic of these edits in `edits.parquet`.
pub(super) const TOPIC: &str = "collection_times";
const KEY: &str = TOPIC;

/// The kinds of features whose `collection_times` we edit, by their
/// `amenity`.
const KINDS: &[&str] = &["post_box", "parcel_locker"];

/// The fewest matched features with collection times on both sides,
/// ignoring OSM values that don't parse, on which a spider must be
/// judged before it makes edits. As for opening hours.
pub(super) const MIN_COMPARED: u64 = 10;

/// The smallest share of those features that must agree, in schedule
/// or within an hour a day ([Difference::Small]). Lower than the 0.7
/// for opening hours, since postal services move their collection
/// times and OSM lags behind: on the planet file of 2026-12-02, ATP's
/// post boxes agree with 90% of the OSM values whose
/// `check_date:collection_times` is from 2025 or later, but with 69%
/// of those without a check date. Of the post box spiders with enough
/// pairs, the lowest are `ctt_pt` (0.61), `royal_mail_gb` (0.62) and
/// `post_lu` (0.57), whose values agree more often where OSM was
/// edited recently. Far below are `guernsey_post_gg` (0.15) and
/// `omniva_letter_boxes_ee` (0.10), which disagree with recently
/// edited OSM values too.
pub(super) const MIN_AGREEMENT: f64 = 0.5;

/// The most minutes by which a collection may move for the change to
/// count as [Reason::Small], as for opening hours.
const SMALL_MINUTES: u16 = 60;

const DAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

/// A `collection_times` value: the times of collection on each day
/// from Monday to Sunday, in minutes since midnight, sorted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Times {
    week: [Vec<u16>; 7],
    /// The times on public holidays, from the last rule that names `PH`.
    public_holidays: Option<Vec<u16>>,
    /// For a rule that names weekdays and `PH`, such as `Su,PH 10:00`:
    /// those weekdays, which the holidays follow.
    ph_days: Option<[bool; 7]>,
}

/// Parses `value`, or `None` if it has syntax beyond weekdays, times
/// and `PH`, or no times for any weekday. Rules separated by `;`
/// replace earlier ones for their days, and rules after a `,` add to
/// them, as in OSM's `opening_hours` syntax.
fn parse(value: &str) -> Option<Times> {
    let mut times = Times::default();
    let mut any_week_rule = false;
    let rules = value
        .split(';')
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .flat_map(|r| additional_rules(r).into_iter().enumerate());
    for (k, rule) in rules {
        let additive = k > 0;
        let (selector, rest) = split_rule(rule);
        let points = parse_points(rest?)?;
        let (days, names_ph) = match selector {
            Some(s) => parse_selector(s)?,
            None => (Some([true; 7]), false),
        };
        if names_ph {
            times.public_holidays = Some(points.clone());
            times.ph_days = days;
        }
        let Some(days) = days else {
            continue;
        };
        any_week_rule = true;
        for (d, chosen) in days.iter().enumerate() {
            if *chosen {
                let day = &mut times.week[d];
                if !additive {
                    day.clear();
                }
                day.extend_from_slice(&points);
                day.sort_unstable();
                day.dedup();
            }
        }
    }
    any_week_rule.then_some(times)
}

/// Splits a rule at the commas that start an additional rule, as in
/// `Mo-Fr 17:00, Sa 10:00`: those after a time and before a day.
fn additional_rules(rule: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (i, _) in rule.match_indices(',') {
        let before = rule[start..i].trim_end();
        let after = rule[i + 1..].trim_start();
        let ends_with_time = before.ends_with(|c: char| c.is_ascii_digit())
            || before.ends_with("off")
            || before.ends_with("closed");
        if ends_with_time && after.starts_with(|c: char| c.is_ascii_uppercase()) {
            parts.push(before.trim());
            start = i + 1;
        }
    }
    parts.push(rule[start..].trim());
    parts
}

/// Splits a rule into its selector, if it starts with one, and the
/// rest. The selector ends at the first space that isn't next to a
/// comma.
fn split_rule(rule: &str) -> (Option<&str>, Option<&str>) {
    if !rule.starts_with(|c: char| c.is_ascii_uppercase()) {
        return (None, Some(rule));
    }
    for (i, b) in rule.bytes().enumerate() {
        if b == b' ' {
            let prev = rule[..i].trim_end();
            let next = rule[i..].trim_start();
            if prev.ends_with(',') || next.starts_with(',') {
                continue;
            }
            return (Some(prev), Some(next));
        }
    }
    (Some(rule), None)
}

/// Parses a selector such as `Mo-Fr`, `Su,PH` or `PH` into its
/// weekdays, `None` if it names none, and whether it names `PH`.
fn parse_selector(selector: &str) -> Option<(Option<[bool; 7]>, bool)> {
    let mut days = [false; 7];
    let (mut any_day, mut names_ph) = (false, false);
    for part in selector.split(',').map(str::trim) {
        if part == "PH" {
            names_ph = true;
            continue;
        }
        let (from, to) = match part.split_once('-') {
            Some((from, to)) => (day_index(from)?, day_index(to)?),
            None => (day_index(part)?, day_index(part)?),
        };
        let mut d = from;
        loop {
            days[d] = true;
            if d == to {
                break;
            }
            d = (d + 1) % 7;
        }
        any_day = true;
    }
    Some((any_day.then_some(days), names_ph))
}

fn day_index(day: &str) -> Option<usize> {
    DAYS.iter().position(|d| *d == day.trim())
}

/// Parses `09:00,16:00`, `off` or `closed`.
fn parse_points(value: &str) -> Option<Vec<u16>> {
    let value = value.trim();
    if value == "off" || value == "closed" {
        return Some(Vec::new());
    }
    let mut points = value
        .split(',')
        .map(parse_time)
        .collect::<Option<Vec<u16>>>()?;
    points.sort_unstable();
    points.dedup();
    Some(points)
}

/// Parses `09:00` or `9:00` into minutes since midnight, up to `24:00`.
fn parse_time(time: &str) -> Option<u16> {
    let (h, m) = time.trim().split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    let h: u16 = h.parse().ok()?;
    let m: u16 = m.parse().ok()?;
    (m < 60 && (h < 24 || (h == 24 && m == 0))).then_some(h * 60 + m)
}

fn format_points(points: &[u16]) -> String {
    if points.is_empty() {
        return "off".to_string();
    }
    points
        .iter()
        .map(|m| format!("{:02}:{:02}", m / 60, m % 60))
        .collect::<Vec<_>>()
        .join(",")
}

/// Writes a week as one rule per set of days with the same times, such
/// as `Mo-Fr 17:00; Sa 10:00`. Days without collection are left out.
fn format_week(week: &[Vec<u16>; 7]) -> String {
    let mut rules: Vec<(Vec<usize>, String)> = Vec::new();
    for (d, points) in week.iter().enumerate() {
        if points.is_empty() {
            continue;
        }
        let t = format_points(points);
        match rules.iter_mut().find(|(_, other)| *other == t) {
            Some((ds, _)) => ds.push(d),
            None => rules.push((vec![d], t)),
        }
    }
    rules
        .iter()
        .map(|(ds, t)| {
            let mut parts = Vec::new();
            let mut i = 0;
            while i < ds.len() {
                let mut j = i;
                while j + 1 < ds.len() && ds[j + 1] == ds[j] + 1 {
                    j += 1;
                }
                match j - i {
                    0 => parts.push(DAYS[ds[i]].to_string()),
                    1 => {
                        parts.push(DAYS[ds[i]].to_string());
                        parts.push(DAYS[ds[j]].to_string());
                    }
                    _ => parts.push(format!("{}-{}", DAYS[ds[i]], DAYS[ds[j]])),
                }
                i = j + 1;
            }
            format!("{} {t}", parts.join(","))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Writes a week and the times on public holidays. Holidays with the
/// times of the week's last rule join it, as in `Mo-Fr 17:00; Sa,PH
/// 10:00`; since no later rule names weekdays, none overrides them.
fn format_value(week: &[Vec<u16>; 7], public_holidays: Option<&[u16]>) -> String {
    let week = format_week(week);
    let Some(ph) = public_holidays else {
        return week;
    };
    let ph = format_points(ph);
    let mut rules: Vec<String> = week.split("; ").map(str::to_string).collect();
    let joined = rules
        .last()
        .and_then(|r| r.split_once(' '))
        .filter(|(_, times)| *times == ph)
        .map(|(days, times)| format!("{days},PH {times}"));
    match joined {
        Some(rule) => *rules.last_mut().unwrap() = rule,
        None => rules.push(format!("PH {ph}")),
    }
    rules.join("; ")
}

/// How two weeks differ, or `None` if they are the same. A collection
/// more or fewer on some day counts as [Difference::Over60Min].
fn week_difference(a: &[Vec<u16>; 7], b: &[Vec<u16>; 7]) -> Option<Difference> {
    if a == b {
        return None;
    }
    if (0..7).any(|d| a[d].is_empty() != b[d].is_empty()) {
        return Some(Difference::OtherDays);
    }
    let small = (0..7).all(|d| {
        a[d].len() == b[d].len()
            && a[d]
                .iter()
                .zip(&b[d])
                .all(|(x, y)| x.abs_diff(*y) <= SMALL_MINUTES)
    });
    Some(if small {
        Difference::Small
    } else {
        Difference::Over60Min
    })
}

fn get<'a>(tags: &'a Tags, key: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

/// The kind of feature that `tags` describe, if it is one whose
/// collection times we edit.
fn kind(tags: &Tags) -> Option<&'static str> {
    let amenity = get(tags, "amenity")?;
    KINDS.iter().copied().find(|k| *k == amenity)
}

/// ATP's collection times as an edit uses them, or `None` if they
/// don't parse or say there is no collection on any day, which is for
/// a person to look at. The holidays count only if they differ from
/// Sunday: many sources write `Su,PH` for both.
fn atp_times(value: &str) -> Option<(Times, Option<Vec<u16>>)> {
    let times = parse(value)?;
    if times.week.iter().all(Vec::is_empty) {
        return None;
    }
    let ph = times
        .public_holidays
        .clone()
        .filter(|ph| *ph != times.week[6]);
    Some((times, ph))
}

/// AllThePlaces' `collection_times` `value` as the edits write it when
/// they take it as it is, or `None` if they never would; see
/// [super::osm_ready].
pub(super) fn osm_ready(value: &str) -> Option<String> {
    let (times, ph) = atp_times(value.trim())?;
    Some(format_value(&times.week, ph.as_deref()))
}

/// What the [Gate] counts for one spider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub agreeing: u64,
    pub small: u64,
    pub differing: u64,
    /// OSM values that don't parse; they don't count for or against.
    pub unparsed: u64,
}

impl Counts {
    pub(super) fn verdict(&self) -> Verdict {
        let compared = self.agreeing + self.small + self.differing;
        if compared < MIN_COMPARED {
            return Verdict::TooFew;
        }
        if (self.agreeing + self.small) as f64 >= MIN_AGREEMENT * compared as f64 {
            Verdict::Pass
        } else {
            Verdict::Fail
        }
    }
}

/// Which spiders may edit collection times, from how their values
/// agree with OSM's on the post boxes and parcel lockers that they
/// matched as `same`. Built from the matched features of the same run,
/// like [super::fuel::Gate], since `spider-stats` doesn't compare
/// collection times.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    counts: BTreeMap<String, Counts>,
    trusted: HashSet<String>,
}

impl Gate {
    /// Counts the collection times of one OSM feature with `osm` tags
    /// against those of `sources`, the (spider, tags) of the ATP
    /// features that matched it as `same`.
    pub(super) fn add(&mut self, osm: &Tags, sources: &[(&str, &Tags)]) {
        let Some(kind) = kind(osm) else {
            return;
        };
        let Some(theirs) = get(osm, KEY) else {
            return;
        };
        let theirs = parse(theirs);
        for (spider, atp) in sources {
            if self::kind(atp) != Some(kind) {
                continue;
            }
            let Some((ours, _)) = get(atp, KEY).and_then(atp_times) else {
                continue;
            };
            let counts = self.counts.entry(spider.to_string()).or_default();
            match &theirs {
                None => counts.unparsed += 1,
                Some(theirs) => match week_difference(&theirs.week, &ours.week) {
                    None => counts.agreeing += 1,
                    Some(Difference::Small) => counts.small += 1,
                    Some(_) => counts.differing += 1,
                },
            }
        }
    }

    /// Decides which spiders pass, once every feature is counted.
    pub(super) fn finish(&mut self) {
        let (mut passed, mut failed, mut too_few) = (0u64, 0u64, 0u64);
        for (spider, counts) in &self.counts {
            match counts.verdict() {
                Verdict::Pass => {
                    passed += 1;
                    self.trusted.insert(spider.clone());
                }
                Verdict::Fail => failed += 1,
                _ => too_few += 1,
            }
        }
        log::info!(
            passed = passed,
            failed = failed,
            too_few = too_few;
            "make_edits: spiders allowed to edit collection_times"
        );
    }

    pub(super) fn allows(&self, spider: &str) -> bool {
        self.trusted.contains(spider)
    }

    #[cfg(test)]
    pub(crate) fn trusting(spiders: &[&str]) -> Gate {
        Gate {
            counts: BTreeMap::new(),
            trusted: spiders.iter().map(|s| s.to_string()).collect(),
        }
    }
}

fn squash(value: &str) -> String {
    value.chars().filter(|c| !c.is_whitespace()).collect()
}

/// OSM's times on public holidays as they go into the edit. A rule
/// that names weekdays too, as in `Su,PH 10:00`, says "as on those
/// days": when ATP gives those days other times, the holidays follow,
/// if the days all have the same times, or else Sunday's if the rule
/// names Sunday.
fn follow_week(osm: &Times, atp: &Times) -> Option<Vec<u16>> {
    let ph = osm.public_holidays.clone()?;
    let Some(selected) = osm.ph_days else {
        return Some(ph);
    };
    let days: Vec<usize> = (0..7).filter(|&d| selected[d]).collect();
    if days.iter().all(|&d| osm.week[d] == atp.week[d]) {
        return Some(ph);
    }
    let first = &atp.week[days[0]];
    if !first.is_empty() && days.iter().all(|&d| atp.week[d] == *first) {
        Some(first.clone())
    } else if selected[6] && !atp.week[6].is_empty() {
        Some(atp.week[6].clone())
    } else {
        Some(ph)
    }
}

/// The `collection_times` change for an OSM post box or parcel locker
/// with tags `osm`, from the (spider, tags) of the ATP features that
/// matched it as `same`. Sources of another kind, or whose spider the
/// [Gate] doesn't allow, are left out, as are values that don't parse.
pub(super) fn collection_times_changes(
    osm: &Tags,
    sources: &[(&str, &Tags)],
    gate: &Gate,
    warnings: &mut Vec<Warning>,
) -> Vec<Change> {
    let Some(kind) = kind(osm) else {
        return Vec::new();
    };
    let mut atp: Option<(&str, Times, Option<Vec<u16>>)> = None;
    for (spider, tags) in sources {
        if self::kind(tags) != Some(kind) || !gate.allows(spider) {
            continue;
        }
        let Some(value) = get(tags, KEY) else {
            continue;
        };
        let Some((times, ph)) = atp_times(value) else {
            continue;
        };
        match &atp {
            None => atp = Some((value, times, ph)),
            Some((_, first, first_ph)) if first.week == times.week && *first_ph == ph => {}
            Some(_) => {
                warnings.push(Warning::with_param("sources_disagree", KEY));
                return Vec::new();
            }
        }
    }
    let Some((atp_value, atp, atp_ph)) = atp else {
        return Vec::new();
    };

    let Some(old) = get(osm, KEY) else {
        let value = format_value(&atp.week, atp_ph.as_deref());
        return vec![Change::new(KEY, None, Some(value), Reason::MissingInOsm)];
    };
    if squash(old) == squash(atp_value) {
        return Vec::new();
    }
    let Some(osm_times) = parse(old) else {
        let mut change = Change::new(KEY, Some(old), Some(old.to_string()), Reason::NeedsReview);
        change.atp = Some(atp_value.to_string());
        return vec![change];
    };
    let ph = match atp_ph {
        Some(ph) => Some(ph),
        None => follow_week(&osm_times, &atp),
    };
    let reason = match week_difference(&osm_times.week, &atp.week) {
        None if ph == osm_times.public_holidays => return Vec::new(),
        None => Reason::PublicHolidays,
        Some(Difference::Small) => Reason::Small,
        Some(Difference::OtherDays) => Reason::OtherDays,
        Some(_) => Reason::Over60Min,
    };
    let value = format_value(&atp.week, ph.as_deref());
    vec![Change::new(KEY, Some(old), Some(value), reason)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[(&str, &str)]) -> Tags {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn post_box(times: Option<&str>) -> Tags {
        let mut t = tags(&[("amenity", "post_box")]);
        if let Some(v) = times {
            t.push((KEY.to_string(), v.to_string()));
        }
        t
    }

    /// The change for OSM's value and ATP's on a post box, with spider
    /// `s` trusted.
    fn change(osm: Option<&str>, atp: &str) -> Option<Change> {
        let atp = post_box(Some(atp));
        let mut warnings = Vec::new();
        let mut changes = collection_times_changes(
            &post_box(osm),
            &[("s", &atp)],
            &Gate::trusting(&["s"]),
            &mut warnings,
        );
        assert!(warnings.is_empty());
        assert!(changes.len() <= 1);
        changes.pop()
    }

    fn new_value(osm: Option<&str>, atp: &str) -> Option<String> {
        change(osm, atp).and_then(|c| c.new)
    }

    #[test]
    fn test_parse() {
        let week = |v: &str| parse(v).map(|t| format_value(&t.week, t.public_holidays.as_deref()));
        assert_eq!(
            week("Mo-Fr 17:00; Sa 10:00").as_deref(),
            Some("Mo-Fr 17:00; Sa 10:00")
        );
        assert_eq!(
            week("Mo-Fr 17:00; Sa 17:00").as_deref(),
            Some("Mo-Sa 17:00")
        );
        assert_eq!(week("10:00").as_deref(), Some("Mo-Su 10:00"));
        assert_eq!(
            week("Mo-Fr 16:00,9:00").as_deref(),
            Some("Mo-Fr 09:00,16:00")
        );
        assert_eq!(
            week("Mo-Fr 17:00, Sa 10:00").as_deref(),
            Some("Mo-Fr 17:00; Sa 10:00")
        );
        assert_eq!(week("Mo-Sa 17:00; Sa off").as_deref(), Some("Mo-Fr 17:00"));
        assert_eq!(
            week("Mo-Fr 10:00; Sa 10:00; Su,PH 10:00").as_deref(),
            Some("Mo-Su,PH 10:00")
        );
        assert_eq!(
            week("Mo-Fr 17:00; PH off").as_deref(),
            Some("Mo-Fr 17:00; PH off")
        );
        for bad in [
            "Ma t/m Za 09:00",
            "week 01-53/2 Mo,We,Fr 08:00; week 02-52/2 Tu,Th 08:00",
            "Mo-Fr 17:00; SH off",
            "Mo-Fr 17:00 \"letzte Leerung\"",
            "Mo-Fr 08:00-17:00",
            "Mo-Fr 25:00",
            "PH off",
            "",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn test_week_difference() {
        let diff =
            |a: &str, b: &str| week_difference(&parse(a).unwrap().week, &parse(b).unwrap().week);
        assert_eq!(diff("Mo-Sa 17:00", "Mo-Fr 17:00; Sa 17:00"), None);
        assert_eq!(diff("Mo-Fr 17:00", "Mo-Fr 17:45"), Some(Difference::Small));
        assert_eq!(
            diff("Mo-Fr 17:00", "Mo-Fr 09:00"),
            Some(Difference::Over60Min)
        );
        assert_eq!(
            diff("Mo-Fr 09:00,17:00", "Mo-Fr 17:00"),
            Some(Difference::Over60Min)
        );
        assert_eq!(
            diff("Mo-Fr 17:00", "Mo-Sa 17:00"),
            Some(Difference::OtherDays)
        );
    }

    #[test]
    fn missing_in_osm() {
        let c = change(None, "Mo-Fr 09:00; Sa 07:00").unwrap();
        assert_eq!(c.reason, Reason::MissingInOsm);
        assert_eq!(c.new.as_deref(), Some("Mo-Fr 09:00; Sa 07:00"));
        // Holidays as on Sunday are a summary, not a rule of their own.
        assert_eq!(
            new_value(None, "Mo-Fr 10:00; Sa 09:00; Su,PH 09:00").as_deref(),
            Some("Mo-Fr 10:00; Sa,Su 09:00")
        );
        assert_eq!(
            new_value(None, "Mo-Su 17:00; PH off").as_deref(),
            Some("Mo-Su 17:00; PH off")
        );
        assert_eq!(
            new_value(None, "Mo-Fr 17:00; PH off").as_deref(),
            Some("Mo-Fr 17:00")
        );
        // Nothing for values we can't read, or no collection at all.
        assert_eq!(change(None, "Ma t/m Za 09:00"), None);
        assert_eq!(change(None, "Mo-Su off"), None);
    }

    #[test]
    fn same_schedule_makes_no_edit() {
        assert_eq!(change(Some("Mo-Fr 17:00; Sa 17:00"), "Mo-Sa 17:00"), None);
        assert_eq!(change(Some("Mo-Sa 9:30"), "Mo-Sa 09:30"), None);
        // OSM has holidays and ATP doesn't: kept, so no edit.
        assert_eq!(
            change(Some("Mo-Fr 17:00; Sa,PH 10:00"), "Mo-Fr 17:00; Sa 10:00"),
            None
        );
        assert_eq!(change(Some("Mo-Fr 17:00; PH off"), "Mo-Fr 17:00"), None);
    }

    #[test]
    fn reasons() {
        let reason = |osm, atp| change(Some(osm), atp).map(|c| c.reason);
        assert_eq!(reason("Mo-Fr 17:00", "Mo-Fr 17:30"), Some(Reason::Small));
        assert_eq!(
            reason("Mo-Fr 16:45; Sa 09:00", "Mo-Fr 09:00; Sa 07:00"),
            Some(Reason::Over60Min)
        );
        assert_eq!(
            reason("Mo-Fr 17:00", "Mo-Sa 17:00"),
            Some(Reason::OtherDays)
        );
        assert_eq!(
            reason("Mo-Su 17:00", "Mo-Su 17:00; PH off"),
            Some(Reason::PublicHolidays)
        );
    }

    #[test]
    fn keeps_osm_holidays() {
        assert_eq!(
            new_value(Some("Mo-Fr 17:00; PH off"), "Mo-Fr 09:00").as_deref(),
            Some("Mo-Fr 09:00; PH off")
        );
        // Holidays as on Saturday follow Saturday's new time.
        assert_eq!(
            new_value(Some("Mo-Fr 17:00; Sa,PH 10:00"), "Mo-Fr 17:00; Sa 09:00").as_deref(),
            Some("Mo-Fr 17:00; Sa,PH 09:00")
        );
        // ATP's own holiday rule replaces OSM's.
        assert_eq!(
            new_value(Some("Mo-Su 17:00; PH 10:00"), "Mo-Su 17:00; PH off").as_deref(),
            Some("Mo-Su 17:00; PH off")
        );
    }

    #[test]
    fn unparsed_osm_needs_review() {
        let osm = "week 01-53/2 Mo,We,Fr 09:00; week 02-52/2 Tu,Th 09:00";
        let c = change(Some(osm), "Mo-Fr 09:00").unwrap();
        assert_eq!(c.reason, Reason::NeedsReview);
        assert_eq!(c.new.as_deref(), Some(osm), "a no-op if applied");
        assert_eq!(c.atp.as_deref(), Some("Mo-Fr 09:00"));
    }

    #[test]
    fn only_post_boxes_and_parcel_lockers() {
        let gate = Gate::trusting(&["s"]);
        let mut warnings = Vec::new();
        let atp_office = tags(&[("amenity", "post_office"), (KEY, "17:00")]);
        let osm_office = tags(&[("amenity", "post_office")]);
        assert!(
            collection_times_changes(&osm_office, &[("s", &atp_office)], &gate, &mut warnings)
                .is_empty()
        );
        // A parcel locker from a post box, or the other way round: no.
        let atp_box = post_box(Some("Mo-Fr 17:00"));
        let osm_locker = tags(&[("amenity", "parcel_locker")]);
        assert!(
            collection_times_changes(&osm_locker, &[("s", &atp_box)], &gate, &mut warnings)
                .is_empty()
        );
        let atp_locker = tags(&[("amenity", "parcel_locker"), (KEY, "Mo-Sa 09:00")]);
        assert_eq!(
            collection_times_changes(&osm_locker, &[("s", &atp_locker)], &gate, &mut warnings),
            vec![Change::new(
                KEY,
                None,
                Some("Mo-Sa 09:00".into()),
                Reason::MissingInOsm
            )]
        );
    }

    #[test]
    fn untrusted_spiders_and_disagreeing_sources() {
        let osm = post_box(Some("Mo-Fr 17:00"));
        let a = post_box(Some("Mo-Fr 09:00"));
        let b = post_box(Some("Mo-Fr 10:00"));
        let mut warnings = Vec::new();
        let gate = Gate::trusting(&["a", "b"]);
        assert!(collection_times_changes(&osm, &[("c", &a)], &gate, &mut warnings).is_empty());
        assert!(
            collection_times_changes(&osm, &[("a", &a), ("b", &b)], &gate, &mut warnings)
                .is_empty()
        );
        assert_eq!(
            warnings,
            [Warning::with_param("sources_disagree", "collection_times")]
        );
    }

    #[test]
    fn test_gate() {
        let mut gate = Gate::default();
        let add = |gate: &mut Gate, spider: &str, osm: &str, atp: &str, n: usize| {
            for _ in 0..n {
                gate.add(&post_box(Some(osm)), &[(spider, &post_box(Some(atp)))]);
            }
        };
        // 5 agree, 1 within the hour, 4 differ: passes with 0.6.
        add(
            &mut gate,
            "royal_mail_gb",
            "Mo-Fr 09:00; Sa 07:00",
            "Mo-Fr 09:00; Sa 07:00",
            5,
        );
        add(&mut gate, "royal_mail_gb", "Mo-Fr 17:00", "Mo-Fr 17:30", 1);
        add(&mut gate, "royal_mail_gb", "Mo-Fr 17:00", "Mo-Fr 09:00", 4);
        // OSM values we can't read don't count.
        add(
            &mut gate,
            "royal_mail_gb",
            "Mo-Fr 17:00 \"x\"",
            "Mo-Fr 09:00",
            50,
        );
        // 1 of 10 agrees.
        add(
            &mut gate,
            "omniva_letter_boxes_ee",
            "Tu,Th,Fr 08:00",
            "Mo-Sa 06:00",
            9,
        );
        add(
            &mut gate,
            "omniva_letter_boxes_ee",
            "Mo-Sa 06:00",
            "Mo-Sa 06:00",
            1,
        );
        // Too few.
        add(&mut gate, "aland_post_ax", "Mo-Fr 10:30", "Mo-Fr 10:30", 9);
        // Without OSM value, or on other kinds of features: not counted.
        gate.add(
            &post_box(None),
            &[("aland_post_ax", &post_box(Some("Mo-Fr 10:30")))],
        );
        let office = tags(&[("amenity", "post_office"), (KEY, "Mo-Fr 10:30")]);
        gate.add(&office, &[("aland_post_ax", &office)]);
        gate.finish();
        assert_eq!(
            gate.counts["royal_mail_gb"],
            Counts {
                agreeing: 5,
                small: 1,
                differing: 4,
                unparsed: 50
            }
        );
        assert!(gate.allows("royal_mail_gb"));
        assert!(!gate.allows("omniva_letter_boxes_ee"));
        assert!(!gate.allows("aland_post_ax"));
        assert_eq!(gate.counts["aland_post_ax"].agreeing, 9);
    }

    #[test]
    fn test_format_value() {
        let week = parse("Mo-Fr 17:00; Sa 10:00").unwrap().week;
        assert_eq!(
            format_value(&week, Some(&[600])),
            "Mo-Fr 17:00; Sa,PH 10:00"
        );
        assert_eq!(
            format_value(&week, Some(&[1020])),
            "Mo-Fr 17:00; Sa 10:00; PH 17:00"
        );
        assert_eq!(
            format_value(&week, Some(&[])),
            "Mo-Fr 17:00; Sa 10:00; PH off"
        );
    }
}
