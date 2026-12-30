//! Counts of the post office boxes in ATP's one-line addresses, for
//! the run log, so that each weekly run measures them on the planet
//! ([brawer/osmdiffs#1365](https://github.com/brawer/osmdiffs/issues/1365)).
//! Only counts go to the log, never a box number or a line. The boxes
//! themselves count as understood, so they stay out of
//! `address.unparsed`, and `make_edits` suggests them as
//! `contact:pobox`.

use super::state_conventions::top_string;
use crate::matchers::address::{PostBoxFound, post_boxes};
use std::collections::HashMap;
use std::sync::Mutex;

/// How many spiders and countries the log names.
const TOP: usize = 20;

#[derive(Default)]
struct Inner {
    /// Lines with at least one box.
    lines: u64,
    /// ... of which none has a number, as `Postfach` alone.
    without_number: u64,
    /// Boxes by [kind](crate::matchers::address::pobox::Kind).
    kinds: HashMap<&'static str, u64>,
    /// Lines with a box, by the lookup outcome of their address.
    outcomes: HashMap<&'static str, u64>,
    /// Lines with a box, by country and by spider.
    countries: HashMap<String, u64>,
    spiders: HashMap<String, u64>,
    /// Words that only look like a box, by kind.
    look_alikes: HashMap<&'static str, u64>,
}

/// Counts of post office boxes, shared by the threads of `conflate`.
#[derive(Default)]
pub(super) struct PostBoxCounts {
    inner: Mutex<Inner>,
}

impl PostBoxCounts {
    /// Counts the boxes in `line`, the one-line address of a feature of
    /// `spider`. `country` gives the feature's ISO 3166-1 code; it is
    /// only called if the line has a box word. `outcome` names the
    /// lookup outcome of the address, as `found` or `unsplit`.
    pub(super) fn observe(
        &self,
        line: &str,
        spider: &str,
        country: impl FnOnce() -> String,
        outcome: &'static str,
    ) {
        let mut code = None;
        let found = post_boxes(line, || {
            let c = country();
            code = Some(c.clone());
            c
        });
        if found.is_empty() {
            return;
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut boxes = 0;
        let mut numbered = false;
        for f in &found {
            match f {
                PostBoxFound::Box(b) => {
                    boxes += 1;
                    numbered |= b.number.is_some();
                    *inner.kinds.entry(b.kind.name()).or_default() += 1;
                }
                PostBoxFound::LookAlike(l) => {
                    *inner.look_alikes.entry(l.name()).or_default() += 1;
                }
            }
        }
        if boxes == 0 {
            return;
        }
        inner.lines += 1;
        if !numbered {
            inner.without_number += 1;
        }
        *inner.outcomes.entry(outcome).or_default() += 1;
        let code = code
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| "??".into());
        *inner.countries.entry(code).or_default() += 1;
        *inner.spiders.entry(spider.to_string()).or_default() += 1;
    }

    /// Logs the counts, as one line of the run log.
    pub(super) fn log_counts(&self) {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let top =
            |m: &HashMap<String, u64>| top_string(m.iter().map(|(k, n)| (k.clone(), *n)), TOP);
        let all = |m: &HashMap<&'static str, u64>| {
            top_string(m.iter().map(|(k, n)| (k.to_string(), *n)), usize::MAX)
        };
        log::info!(
            lines = inner.lines,
            without_number = inner.without_number,
            kinds = all(&inner.kinds).as_str(),
            outcomes = all(&inner.outcomes).as_str(),
            look_alikes = all(&inner.look_alikes).as_str(),
            top_countries = top(&inner.countries).as_str(),
            top_spiders = top(&inner.spiders).as_str();
            "conflate.address: post office boxes"
        );
    }

    #[cfg(test)]
    fn snapshot(&self) -> (u64, u64, String, String, String, String, String) {
        let inner = self.inner.lock().unwrap();
        let all = |m: &HashMap<&'static str, u64>| {
            top_string(m.iter().map(|(k, n)| (k.to_string(), *n)), usize::MAX)
        };
        let top =
            |m: &HashMap<String, u64>| top_string(m.iter().map(|(k, n)| (k.clone(), *n)), TOP);
        (
            inner.lines,
            inner.without_number,
            all(&inner.kinds),
            all(&inner.outcomes),
            all(&inner.look_alikes),
            top(&inner.countries),
            top(&inner.spiders),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_observe() {
        let counts = PostBoxCounts::default();
        let ch = || "CH".to_string();
        counts.observe("ERLENSTRASSE 4 POSTFACH 115", "renault", ch, "found");
        counts.observe("BADENERSTRASSE 330 POSTFACH", "renault", ch, "found");
        counts.observe("P.O. Box 26", "ford", || "CA".to_string(), "unsplit");
        counts.observe(
            "Av. Insurgentes Sur 1, CP 03100",
            "liverpool_mx",
            || "MX".to_string(),
            "found",
        );
        counts.observe(
            "Bahnhofstrasse 1",
            "migros",
            || panic!("not needed"),
            "found",
        );
        assert_eq!(
            counts.snapshot(),
            (
                3,
                1,
                "postfach:2,po_box:1".to_string(),
                "found:2,unsplit:1".to_string(),
                "cp_postcode:1".to_string(),
                "CH:2,CA:1".to_string(),
                "renault:2,ford:1".to_string(),
            )
        );
        counts.log_counts();
    }
}
