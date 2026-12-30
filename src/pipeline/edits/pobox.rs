//! Suggests `contact:pobox`, the post office box of a place, from the
//! box in AllThePlaces' one-line address: `26` for `P.O. Box 26`,
//! `AN 5256` for Ghana's `P.O. Box AN 5256`. Step 4 of
//! [brawer/osmdiffs#1365](https://github.com/brawer/osmdiffs/issues/1365).
//!
//! - Only for an OSM feature matched as `same`, and only if it has no
//!   box yet in any of [OSM_BOX_KEYS]. The deprecated `addr:postbox`
//!   and `addr:pobox` are never rewritten.
//! - The bare number, as
//!   [Key:contact:pobox](https://wiki.openstreetmap.org/wiki/Key:contact:pobox)
//!   asks, and only a number or a short letter code with a number
//!   ([is_plain_number]). Two kinds keep more than the number, since
//!   the number alone would be another box ([value]):
//!   - A box with a zone before it, in Côte d'Ivoire, Benin, Burkina
//!     Faso and Togo, keeps the zone: `01 BP 232` for `01 BP 232
//!     Abidjan 01`. The zone names the post office that holds the box,
//!     and box 232 of zone 01 is not box 232 of zone 08. Elsewhere, two
//!     digits before `BP` may be a house number, so such a box is left
//!     out, except in France, where `BP` never takes a zone.
//!   - France's `CS` (*course spéciale*), a box-like service of La
//!     Poste for firms, keeps its prefix: `CS 60169`, as all its uses
//!     in OSM write it (taginfo, 2026-12-30), since the bare `60169`
//!     would read as `BP 60169`. Only in France and the overseas
//!     departments and collectivities that La Poste serves.
//! - No `PMB` in the US or Canada ([PostBoxKind::PrivateMailbox]): a
//!   private mailbox at a shipping store, which the US Postal Service
//!   counts as a unit of the store's street address, not as a post
//!   office box. Elsewhere `PMB` is a *Private Mail Bag* of the post
//!   office, suggested as its number.
//! - Also a box that a spider gives to more than [MAX_SHARE] of its
//!   matched features, such as its head office's: if a branch gets its
//!   mail there, that is still how one reaches it by post. But such a
//!   change carries the warning [SHARED_PO_BOX], so that a mapper
//!   checks that the branch has no box of its own; see
//!   [shared_box_keys].
//! - Every source with a box must give the same one.
//! - Never pre-approved, for now: a mapper decides
//!   ([Change::unapproved]). `contact:postcode` isn't suggested yet,
//!   since the box's postcode isn't parsed apart from the place's.

use super::{Change, Reason, Source, Tags};
use crate::matchers::address::{PostBox, PostBoxFound, PostBoxKind, post_boxes};
use crate::pipeline::warning::Warning;
use std::sync::atomic::{AtomicU64, Ordering};

/// The key we suggest.
pub(super) const KEY: &str = "contact:pobox";

/// Keys in which OSM holds the box of a feature: the documented one,
/// the deprecated ones, and the misspellings that taginfo lists. A
/// feature with any of them gets no suggestion.
const OSM_BOX_KEYS: &[&str] = &[
    "contact:pobox",
    "addr:postbox",
    "addr:pobox",
    "contact:postbox",
    "addr:po_box",
    "addr:post_box",
    "po_box",
];

/// How many features of one spider may carry one box before we warn
/// that it may be the brand's head office's.
const MAX_SHARE: u64 = 2;

/// Warning: the suggested `contact:pobox` is one that the spider gives
/// to many of its places, likely the head office's. Its params are the
/// box number.
pub(super) const SHARED_PO_BOX: &str = "shared_po_box";

/// Whether the rules need OSM's `key`.
pub(super) fn is_pobox_key(key: &str) -> bool {
    OSM_BOX_KEYS.contains(&key)
}

/// Whether `number` is a box number that `contact:pobox` can take as
/// is: digits (`26`), a letter glued to digits (`X5890`), or a code of
/// up to three capitals, a space and digits (`AN 5256`).
fn is_plain_number(number: &str) -> bool {
    let (code, digits) = match number.split_once(' ') {
        Some((code, digits)) => (code, digits),
        None => {
            let at = number
                .find(|c: char| !c.is_ascii_uppercase())
                .unwrap_or(number.len());
            number.split_at(at)
        }
    };
    code.len() <= 3
        && code.bytes().all(|b| b.is_ascii_uppercase())
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Where La Poste delivers `CS` boxes: France and its overseas
/// departments and collectivities.
const CS_COUNTRIES: &[&str] = &["FR", "GP", "MQ", "GF", "RE", "YT", "PM", "BL", "MF"];

/// The `contact:pobox` value for box `b` in `country`, or `None` if
/// we don't suggest it: the bare number, but `01 BP 232` with a zone
/// and `CS 60169` for a *course spéciale*.
fn value(b: &PostBox, line: &str, country: &str) -> Option<String> {
    let number = b.number?;
    if !is_plain_number(number) {
        return None;
    }
    match b.kind {
        PostBoxKind::PrivateMailbox => None,
        PostBoxKind::Cs if CS_COUNTRIES.contains(&country) => Some(format!("CS {number}")),
        PostBoxKind::Cs => None,
        PostBoxKind::Bp => match b.zone {
            Some(zone) => Some(format!("{zone} BP {number}")),
            // `12 BP 82`, outside France and the zone countries: maybe
            // a zone, maybe a house number.
            None if country != "FR" && after_two_digits(b, line) => None,
            None => Some(number.to_string()),
        },
        _ => Some(number.to_string()),
    }
}

/// Whether the word before box `b` in `line` is two digits.
fn after_two_digits(b: &PostBox, line: &str) -> bool {
    let at = (b.text.as_ptr() as usize).wrapping_sub(line.as_ptr() as usize);
    let before = line.get(..at).unwrap_or_default().trim_end();
    let last = before
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or_default();
    last.len() == 2 && last.bytes().all(|c| c.is_ascii_digit())
}

/// The box value to suggest from `line`, the one-line address of a
/// feature in `country` (ISO 3166-1 alpha-2), or `None` if the line
/// has no box we suggest, or boxes that differ. See [value].
pub(super) fn box_number(line: &str, country: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for f in post_boxes(line, || country.to_string()) {
        let PostBoxFound::Box(b) = f else {
            continue;
        };
        let number = value(&b, line, country)?;
        match &found {
            None => found = Some(number),
            Some(n) if *n != number => return None,
            Some(_) => {}
        }
    }
    found
}

/// The key that [shared_box_keys] counts for the box `number` of a
/// feature of `spider`.
fn shared_key(spider: &str, number: &str) -> String {
    format!("pobox\t{spider}\t{number}")
}

/// The keys that one source counts for the head-office test: its
/// spider and box, if it is a business matched as `same` with a box.
pub(super) fn shared_box_keys(source: &Source) -> Option<String> {
    if source.relation != "same" || source.service_tags.is_some() {
        return None;
    }
    let number = source.post_box.as_deref()?;
    Some(shared_key(&source.spider, number))
}

/// Whether a key of [shared_box_keys], counted `count` times, is a
/// box that many places share.
pub(super) fn is_shared_count(count: u64) -> bool {
    count > MAX_SHARE
}

/// What the rules did, for the run log.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    /// Features that got a `contact:pobox` suggestion.
    suggested: AtomicU64,
    /// ... that already had a box in OSM.
    osm_has_box: AtomicU64,
    /// ... of which the box is one that the spider shares among many
    /// places, with [SHARED_PO_BOX].
    shared: AtomicU64,
    /// ... whose sources gave different boxes.
    disagree: AtomicU64,
}

impl Counts {
    pub(crate) fn log_counts(&self) {
        let get = |n: &AtomicU64| n.load(Ordering::Relaxed);
        log::info!(
            suggested = get(&self.suggested),
            osm_has_box = get(&self.osm_has_box),
            shared = get(&self.shared),
            disagree = get(&self.disagree);
            "make_edits: post office boxes"
        );
    }
}

/// The `contact:pobox` change for `osm`, from the box of the `same`
/// `sources`, if they agree. A box that `is_shared` says many places
/// share, by its key of [shared_box_keys], adds [SHARED_PO_BOX] to
/// `warnings`.
pub(super) fn pobox_changes(
    osm: &Tags,
    sources: &[&Source],
    is_shared: impl Fn(&str) -> bool,
    counts: &Counts,
    warnings: &mut Vec<Warning>,
) -> Vec<Change> {
    let mut found: Option<&str> = None;
    let mut any_shared = false;
    for source in sources {
        let Some(number) = source.post_box.as_deref() else {
            continue;
        };
        any_shared |= is_shared(&shared_key(&source.spider, number));
        match found {
            None => found = Some(number),
            Some(n) if n != number => {
                counts.disagree.fetch_add(1, Ordering::Relaxed);
                return Vec::new();
            }
            Some(_) => {}
        }
    }
    let Some(number) = found else {
        return Vec::new();
    };
    if osm
        .iter()
        .any(|(k, v)| is_pobox_key(k) && !v.trim().is_empty())
    {
        counts.osm_has_box.fetch_add(1, Ordering::Relaxed);
        return Vec::new();
    }
    counts.suggested.fetch_add(1, Ordering::Relaxed);
    if any_shared {
        counts.shared.fetch_add(1, Ordering::Relaxed);
        warnings.push(Warning::with_param(SHARED_PO_BOX, number));
    }
    let mut change = Change::new(KEY, None, Some(number.to_string()), Reason::MissingInOsm);
    change.unapproved = true;
    vec![change]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[(&str, &str)]) -> Tags {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn source(spider: &str, post_box: Option<&str>) -> Source {
        Source {
            spider: spider.to_string(),
            relation: "same".to_string(),
            post_box: post_box.map(str::to_string),
            ..Source::default()
        }
    }

    #[test]
    fn test_box_number() {
        let n = |line: &str, country: &str| box_number(line, country);
        assert_eq!(n("P.O. Box 26", "CA").as_deref(), Some("26"));
        assert_eq!(n("1 Main St, PO Box 12", "US").as_deref(), Some("12"));
        assert_eq!(
            n("P.O. Box AN 5256, Accra", "GH").as_deref(),
            Some("AN 5256")
        );
        assert_eq!(
            n("Private Bag X5890, Polokwane", "ZA").as_deref(),
            Some("X5890")
        );
        assert_eq!(
            n("ERLENSTRASSE 4 POSTFACH 115", "CH").as_deref(),
            Some("115")
        );
        assert_eq!(n("12 rue de la Paix BP 82", "FR").as_deref(), Some("82"));
        assert_eq!(n("Rua X 5, Caixa Postal 15", "BR").as_deref(), Some("15"));
        // No number, no box.
        assert_eq!(n("BADENERSTRASSE 330 POSTFACH", "CH"), None);
        assert_eq!(n("Bahnhofstrasse 1", "CH"), None);
        // A zone before the box keeps it.
        assert_eq!(
            n("01 BP 232 Abidjan 01", "CI").as_deref(),
            Some("01 BP 232")
        );
        assert_eq!(
            n("Haie Vive, 03 B.P. 1000 Cotonou", "BJ").as_deref(),
            Some("03 BP 1000")
        );
        assert_eq!(n("BP 232 Abidjan", "CI").as_deref(), Some("232"));
        // Two digits before `BP` elsewhere: a zone or a house number.
        assert_eq!(n("12 BP 82 Dakar", "SN"), None);
        assert_eq!(
            n("Route de Ouakam, BP 82 Dakar", "SN").as_deref(),
            Some("82")
        );
        // `CS` keeps its prefix, only where La Poste delivers.
        assert_eq!(
            n("1 avenue Foch CS 60169", "FR").as_deref(),
            Some("CS 60169")
        );
        assert_eq!(n("ZI Nord, CS41037", "RE").as_deref(), Some("CS 41037"));
        assert_eq!(n("Main St CS 60169", "US"), None);
        // `BP` and `CS` of one place differ.
        assert_eq!(n("BP 107 MONTELIMAR Cedex, CS 30667", "FR"), None);
        // `PMB` in the US is a private mailbox.
        assert_eq!(n("123 Main St PMB 36", "US"), None);
        assert_eq!(n("PMB 263 UU-1 C/39", "PR"), None);
        assert_eq!(n("PMB456", "CA"), None);
        assert_eq!(n("PMB 36, Kumasi", "GH").as_deref(), Some("36"));
        // Look-alikes: a postcode in Mexico, a stall in Brazil.
        assert_eq!(n("Av. Insurgentes Sur 1, CP 03100", "MX"), None);
        assert_eq!(n("RUA CENTRO COMERCIAL S/N, BOX 09", "BR"), None);
        // Two different boxes.
        assert_eq!(n("PO Box 1, PO Box 2", "AU"), None);
    }

    #[test]
    fn test_is_plain_number() {
        for ok in ["26", "X5890", "AN 5256", "AB12"] {
            assert!(is_plain_number(ok), "{ok}");
        }
        for bad in ["10-1045", "175R", "ABCD 12", "AN", "12/3"] {
            assert!(!is_plain_number(bad), "{bad}");
        }
    }

    #[test]
    fn test_pobox_changes() {
        let counts = Counts::default();
        let none = |_: &str| false;
        let mut w = Vec::new();
        let shop = tags(&[("shop", "car")]);
        let ford = source("ford", Some("26"));
        let c = pobox_changes(&shop, &[&ford], none, &counts, &mut w);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].key, "contact:pobox");
        assert_eq!(c[0].new.as_deref(), Some("26"));
        assert_eq!(c[0].reason, Reason::MissingInOsm);
        assert!(!c[0].approved());
        // OSM already has a box, even in a deprecated key.
        for key in ["contact:pobox", "addr:postbox", "addr:pobox"] {
            let osm = tags(&[("shop", "car"), (key, "12")]);
            assert!(pobox_changes(&osm, &[&ford], none, &counts, &mut w).is_empty());
        }
        // Sources must agree; one without a box doesn't count.
        let other = source("ford", Some("27"));
        let without = source("ford", None);
        assert!(pobox_changes(&shop, &[&ford, &other], none, &counts, &mut w).is_empty());
        assert_eq!(
            pobox_changes(&shop, &[&without, &ford], none, &counts, &mut w).len(),
            1
        );
        assert!(w.is_empty());
        // A box that many places share: suggested, with a warning.
        let shared = |k: &str| k == "pobox\tford\t26";
        let c = pobox_changes(&shop, &[&ford], shared, &counts, &mut w);
        assert_eq!(c.len(), 1);
        assert_eq!(w, [Warning::with_param(SHARED_PO_BOX, "26")]);
        let get = |n: &AtomicU64| n.load(Ordering::Relaxed);
        assert_eq!(get(&counts.suggested), 3);
        assert_eq!(get(&counts.osm_has_box), 3);
        assert_eq!(get(&counts.disagree), 1);
        assert_eq!(get(&counts.shared), 1);
        counts.log_counts();
    }

    #[test]
    fn test_shared_box_keys() {
        let ford = source("ford", Some("26"));
        assert_eq!(shared_box_keys(&ford).as_deref(), Some("pobox\tford\t26"));
        let mut located = ford.clone();
        located.relation = "located_in".to_string();
        assert_eq!(shared_box_keys(&located), None);
        assert!(!is_shared_count(2));
        assert!(is_shared_count(3));
    }
}
