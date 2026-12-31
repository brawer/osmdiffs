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
//!   ([Change::unapproved]).
//!
//! With the box, the box's own postcode and city, as the wiki asks,
//! but only where they differ from the place's
//! ([brawer/osmdiffs#1414](https://github.com/brawer/osmdiffs/issues/1414)):
//!
//! - `contact:postcode` from a French CEDEX address (*Courrier
//!   d'Entreprise à Distribution Exceptionnelle*), in AllThePlaces'
//!   `addr:postcode` and `addr:city` (`15004`, `AURILLAC CEDEX`) or in
//!   the line (`BP 406, 15004 Aurillac Cedex`). A CEDEX postcode names
//!   a sorting office or a firm, never the place's area, so it is the
//!   box's postcode, unless OSM's `addr:postcode` has it already.
//! - `contact:postcode` from a postcode that the line writes right
//!   after the box, as `Postfach, 8021 Zürich`, if the place's
//!   postcode is known (OSM's `addr:postcode`, else that of the OSM
//!   addresses around) and differs. In `Erlenstrasse 4, Postfach 115,
//!   8001 Zürich`, 8001 is the street's postcode as well, so nothing.
//! - `contact:city` only for CEDEX, as `Aurillac Cedex` or `Perpignan
//!   Cedex 9`, the way OSM's `contact:city` writes it (taginfo,
//!   2026-12-30). The name of the town is spelled as OSM's `addr:city`
//!   or the OSM addresses around spell it, if they name the same town,
//!   else as AllThePlaces does if not in capitals, else left out.
//!   Outside CEDEX, the box's city is the place's.
//! - A postcode in AllThePlaces' `addr:postcode` that differs from the
//!   place's without CEDEX, such as `78702` for a box in Conflans, is
//!   only counted ([Counts]), since it may as well be a mistake.
//! - Never where OSM has `contact:postcode` or `contact:city` already.

use super::{Change, Reason, Source, Tags};
use crate::matchers::address::{PostBox, PostBoxFound, PostBoxKind, post_boxes};
use crate::pipeline::warning::Warning;
use serde::{Deserialize, Serialize};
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

/// The keys of the box's own postcode and city.
const POSTCODE_KEY: &str = "contact:postcode";
const CITY_KEY: &str = "contact:city";

/// Whether the rules need OSM's `key`.
pub(super) fn is_pobox_key(key: &str) -> bool {
    OSM_BOX_KEYS.contains(&key) || key == POSTCODE_KEY || key == CITY_KEY
}

/// Where La Poste's CEDEX postcodes are in use: France, Monaco and
/// the overseas departments and collectivities.
const CEDEX_COUNTRIES: &[&str] = &[
    "FR", "MC", "GP", "MQ", "GF", "RE", "YT", "PM", "BL", "MF", "NC", "PF", "WF",
];

/// Where a [BoxAddress] found its postcode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PostcodeFrom {
    /// A CEDEX address, in AllThePlaces' tags or in the line.
    #[default]
    Cedex,
    /// The line, right after the box: `Postfach, 8021 Zürich`.
    Line,
    /// AllThePlaces' `addr:postcode`, without CEDEX: only counted.
    Tag,
}

/// The postcode and city of a feature's box, and what we know of the
/// place's postcode to tell whether they differ; see the module
/// documentation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BoxAddress {
    /// The box's postcode, in its canonical form: `15004`, `8021`.
    pub postcode: String,
    pub from: PostcodeFrom,
    /// `contact:city` for a CEDEX address: `Aurillac Cedex`.
    pub city: Option<String>,
    /// The place's postcode: OSM's `addr:postcode`, else that of the
    /// OSM addresses around, if known.
    pub place_postcode: Option<String>,
}

/// `Aurillac` and `9` of `AURILLAC CEDEX 9`, or `None` if `city` has
/// no CEDEX at its end.
fn split_cedex(city: &str) -> Option<(&str, Option<&str>)> {
    let city = city.trim().trim_end_matches([',', '.']);
    let lower = city.to_lowercase();
    // `Cedex 9`, `CEDEX 09`, `cedex9`, `Cedex`.
    let digits = lower.chars().rev().take_while(char::is_ascii_digit).count();
    if digits > 2 {
        return None;
    }
    let (head, number) = city.split_at(city.len() - digits);
    let head = head.trim_end();
    let at = head.len().checked_sub("cedex".len())?;
    if !head.get(at..)?.eq_ignore_ascii_case("cedex") {
        return None;
    }
    let name = head[..at].trim_end();
    // `Cedex` alone, or glued to the name, as `ParisCedex`.
    if name.is_empty() || !head[..at].ends_with(char::is_whitespace) {
        return None;
    }
    Some((name, (!number.is_empty()).then_some(number)))
}

/// `contact:city` for the CEDEX town `name` with `number`: spelled as
/// the first of `place_cities` that names the same town, else as
/// `name` if it isn't all in capitals, else `None`.
fn cedex_city(name: &str, number: Option<&str>, place_cities: &[&str]) -> Option<String> {
    use crate::matchers::address::fold_tokens;
    let folded = fold_tokens(name);
    let town = place_cities
        .iter()
        .map(|c| c.trim())
        .find(|c| !c.is_empty() && fold_tokens(c) == folded)
        .or_else(|| name.chars().any(char::is_lowercase).then_some(name))?;
    Some(match number {
        Some(n) => format!("{town} Cedex {n}"),
        None => format!("{town} Cedex"),
    })
}

/// A five-digit postcode, CEDEX's.
fn is_cedex_postcode(s: &str) -> bool {
    s.len() == 5 && s.bytes().all(|b| b.is_ascii_digit())
}

/// The CEDEX postcode and city that `line` writes, as `15004 Aurillac
/// Cedex` in `BP 406, 15004 Aurillac Cedex`: in its last part with a
/// postcode, which must end with CEDEX.
fn cedex_in_line(line: &str) -> Option<(&str, &str, Option<&str>)> {
    line.split([',', ';']).rev().find_map(|part| {
        let part = part.trim();
        let words: Vec<&str> = part.split_whitespace().collect();
        let at = words.iter().rposition(|w| is_cedex_postcode(w))?;
        let postcode = words[at];
        let start = part.find(postcode)? + postcode.len();
        let (name, number) = split_cedex(&part[start..])?;
        Some((postcode, name, number))
    })
}

/// The [BoxAddress] of a feature in `country` whose one-line address
/// `line` has a box we suggest, from the line and from AllThePlaces'
/// `atp_postcode` and `atp_city`. `place_postcode` is the place's
/// postcode, if known; `place_cities` spell the place's town as OSM
/// does. `None` without a box or postcode.
pub(super) fn box_address(
    line: &str,
    country: &str,
    atp_postcode: Option<&str>,
    atp_city: Option<&str>,
    place_postcode: Option<&str>,
    place_cities: &[&str],
) -> Option<BoxAddress> {
    use crate::matchers::address::postcodes;
    box_number(line, country)?;
    let place_postcode = place_postcode
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let atp_postcode = atp_postcode.map(str::trim).filter(|p| !p.is_empty());
    let make = |postcode: &str, from, city| {
        Some(BoxAddress {
            postcode: postcode.to_string(),
            from,
            city,
            place_postcode: place_postcode.clone(),
        })
    };
    if CEDEX_COUNTRIES.contains(&country) {
        if let Some(postcode) = atp_postcode.filter(|p| is_cedex_postcode(p))
            && let Some((name, number)) = atp_city.and_then(split_cedex)
        {
            let city = cedex_city(name, number, place_cities);
            return make(postcode, PostcodeFrom::Cedex, city);
        }
        if let Some((postcode, name, number)) = cedex_in_line(line) {
            let city = cedex_city(name, number, place_cities);
            return make(postcode, PostcodeFrom::Cedex, city);
        }
    }
    // `Postfach, 8021 Zürich`: the first postcode after the last box,
    // with only a comma or spaces between.
    let end = post_boxes(line, || country.to_string())
        .into_iter()
        .filter_map(|f| match f {
            PostBoxFound::Box(b) => {
                Some((b.text.as_ptr() as usize).wrapping_sub(line.as_ptr() as usize) + b.text.len())
            }
            PostBoxFound::LookAlike(_) => None,
        })
        .max()?;
    let rest = &line[end..];
    let skipped = rest.len() - rest.trim_start_matches([' ', ',']).len();
    if let Some(p) = postcodes(rest, &[], country).first()
        && (p.text.as_ptr() as usize).wrapping_sub(rest.as_ptr() as usize) == skipped
    {
        return make(&p.value, PostcodeFrom::Line, None);
    }
    atp_postcode.and_then(|p| make(p, PostcodeFrom::Tag, None))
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
    /// Features with a suggested box that got a `contact:postcode`,
    /// and a `contact:city`.
    postcode: AtomicU64,
    city: AtomicU64,
    /// ... whose box postcode is the place's, so none is needed.
    postcode_same: AtomicU64,
    /// ... whose line gives a postcode after the box, but whose place
    /// postcode is unknown, so we can't tell.
    postcode_place_unknown: AtomicU64,
    /// ... whose AllThePlaces `addr:postcode` differs from the place's
    /// without CEDEX: maybe the box's, maybe a mistake.
    postcode_tag_differs: AtomicU64,
    /// ... where OSM has `contact:postcode` already.
    osm_has_postcode: AtomicU64,
}

impl Counts {
    pub(crate) fn log_counts(&self) {
        let get = |n: &AtomicU64| n.load(Ordering::Relaxed);
        log::info!(
            suggested = get(&self.suggested),
            osm_has_box = get(&self.osm_has_box),
            shared = get(&self.shared),
            disagree = get(&self.disagree),
            postcode = get(&self.postcode),
            city = get(&self.city),
            postcode_same = get(&self.postcode_same),
            postcode_place_unknown = get(&self.postcode_place_unknown),
            postcode_tag_differs = get(&self.postcode_tag_differs),
            osm_has_postcode = get(&self.osm_has_postcode);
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
        .any(|(k, v)| OSM_BOX_KEYS.contains(&k.as_str()) && !v.trim().is_empty())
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
    let mut changes = vec![change];
    changes.extend(address_changes(osm, sources, counts));
    changes
}

/// The `contact:postcode` and `contact:city` changes for `osm`, from
/// the [BoxAddress] of the `sources`, if they agree.
fn address_changes(osm: &Tags, sources: &[&Source], counts: &Counts) -> Vec<Change> {
    let mut found: Option<&BoxAddress> = None;
    for source in sources {
        let Some(address) = source.post_box_address.as_ref() else {
            continue;
        };
        match found {
            None => found = Some(address),
            Some(a) if a.postcode != address.postcode || a.city != address.city => {
                return Vec::new();
            }
            Some(_) => {}
        }
    }
    let Some(address) = found else {
        return Vec::new();
    };
    let has = |key: &str| osm.iter().any(|(k, v)| k == key && !v.trim().is_empty());
    if address.place_postcode.as_deref() == Some(address.postcode.as_str()) {
        counts.postcode_same.fetch_add(1, Ordering::Relaxed);
        return Vec::new();
    }
    match address.from {
        PostcodeFrom::Cedex => {}
        PostcodeFrom::Line if address.place_postcode.is_some() => {}
        PostcodeFrom::Line => {
            counts
                .postcode_place_unknown
                .fetch_add(1, Ordering::Relaxed);
            return Vec::new();
        }
        PostcodeFrom::Tag => {
            if address.place_postcode.is_some() {
                counts.postcode_tag_differs.fetch_add(1, Ordering::Relaxed);
            }
            return Vec::new();
        }
    }
    if has(POSTCODE_KEY) {
        counts.osm_has_postcode.fetch_add(1, Ordering::Relaxed);
        return Vec::new();
    }
    let change = |key: &str, value: &str| {
        let mut c = Change::new(key, None, Some(value.to_string()), Reason::MissingInOsm);
        c.unapproved = true;
        c
    };
    counts.postcode.fetch_add(1, Ordering::Relaxed);
    let mut changes = vec![change(POSTCODE_KEY, &address.postcode)];
    if let Some(city) = &address.city
        && !has(CITY_KEY)
    {
        counts.city.fetch_add(1, Ordering::Relaxed);
        changes.push(change(CITY_KEY, city));
    }
    changes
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
    fn test_split_cedex() {
        assert_eq!(split_cedex("AURILLAC CEDEX"), Some(("AURILLAC", None)));
        assert_eq!(
            split_cedex("Perpignan Cedex 9"),
            Some(("Perpignan", Some("9")))
        );
        assert_eq!(
            split_cedex("Poitiers cedex9"),
            Some(("Poitiers", Some("9")))
        );
        assert_eq!(
            split_cedex("Saint-Denis CEDEX 01"),
            Some(("Saint-Denis", Some("01")))
        );
        assert_eq!(split_cedex("Aurillac"), None);
        assert_eq!(split_cedex("Cedex"), None);
        assert_eq!(split_cedex("Paris Cedex 123"), None);
    }

    #[test]
    fn test_box_address() {
        let a = |line: &str,
                 country: &str,
                 atp: (Option<&str>, Option<&str>),
                 place: Option<&str>,
                 cities: &[&str]| {
            box_address(line, country, atp.0, atp.1, place, cities)
                .map(|b| (b.postcode, b.from, b.city))
        };
        use PostcodeFrom::*;
        let s = |v: &str| v.to_string();
        // CEDEX in AllThePlaces' tags; the town as OSM spells it.
        assert_eq!(
            a(
                "ZAC DE LA JORDANNE BP 406",
                "FR",
                (Some("15004"), Some("AURILLAC CEDEX")),
                Some("15000"),
                &["Aurillac"]
            ),
            Some((s("15004"), Cedex, Some(s("Aurillac Cedex"))))
        );
        assert_eq!(
            a(
                "2130, Avenue du Languedoc BP 19917",
                "FR",
                (Some("66962"), Some("PERPIGNAN CEDEX 9")),
                None,
                &[]
            ),
            Some((s("66962"), Cedex, None))
        );
        assert_eq!(
            a(
                "14b Square Ludovic Trarieux Cs 80702",
                "FR",
                (Some("35207"), Some("Rennes Cedex 2")),
                None,
                &["Saint-Malo"]
            ),
            Some((s("35207"), Cedex, Some(s("Rennes Cedex 2"))))
        );
        assert_eq!(
            a(
                "7 Rue Suffren Reymond Bp 25",
                "MC",
                (Some("98001"), Some("Monaco Cedex")),
                None,
                &["Monaco"]
            ),
            Some((s("98001"), Cedex, Some(s("Monaco Cedex"))))
        );
        // CEDEX in the line.
        assert_eq!(
            a(
                "ZI Nord, BP 406, 15004 AURILLAC CEDEX",
                "FR",
                (None, None),
                None,
                &["Aurillac"]
            ),
            Some((s("15004"), Cedex, Some(s("Aurillac Cedex"))))
        );
        // A postcode right after the box.
        assert_eq!(
            a(
                "Erlenstrasse 4, Postfach, 8021 Zürich",
                "CH",
                (None, None),
                Some("8001"),
                &[]
            ),
            None,
            "no number, no box"
        );
        assert_eq!(
            a(
                "Erlenstrasse 4, Postfach 115, 8021 Zürich",
                "CH",
                (Some("8001"), Some("Zürich")),
                Some("8001"),
                &[]
            ),
            Some((s("8021"), Line, None))
        );
        assert_eq!(
            a("BP 36, 73440 Les Belleville", "FR", (None, None), None, &[]),
            Some((s("73440"), Line, None))
        );
        // Not a postcode after the box, but before it.
        assert_eq!(
            a(
                "8001 Zürich, Postfach 115",
                "CH",
                (None, None),
                Some("8001"),
                &[]
            ),
            None
        );
        // Only AllThePlaces' tag.
        assert_eq!(
            a(
                "1 Rue Charles Bourseul Bp 214",
                "FR",
                (Some("78702"), Some("Conflans Ste Honorine")),
                Some("78700"),
                &[]
            ),
            Some((s("78702"), Tag, None))
        );
        // CEDEX only where La Poste delivers.
        assert_eq!(
            a(
                "Avenue de la Ligue Arabe, B.P. 345",
                "TN",
                (Some("1002"), Some("Tunis Cedex")),
                None,
                &[]
            ),
            Some((s("1002"), Tag, None))
        );
        // No box we suggest, nothing.
        assert_eq!(
            a(
                "1 Rue de Paris",
                "FR",
                (Some("15004"), Some("AURILLAC CEDEX")),
                None,
                &[]
            ),
            None
        );
    }

    fn with_address(spider: &str, address: BoxAddress) -> Source {
        let mut s = source(spider, Some("406"));
        s.post_box_address = Some(address);
        s
    }

    fn address(
        postcode: &str,
        from: PostcodeFrom,
        city: Option<&str>,
        place: Option<&str>,
    ) -> BoxAddress {
        BoxAddress {
            postcode: postcode.to_string(),
            from,
            city: city.map(str::to_string),
            place_postcode: place.map(str::to_string),
        }
    }

    #[test]
    fn test_address_changes() {
        use PostcodeFrom::*;
        let counts = Counts::default();
        let none = |_: &str| false;
        let mut w = Vec::new();
        let shop = tags(&[("shop", "supermarket")]);
        let suggested = |osm: &Tags, sources: &[&Source]| -> Vec<(String, String)> {
            pobox_changes(osm, sources, none, &counts, &mut Vec::new())
                .into_iter()
                .map(|c| {
                    assert!(!c.approved());
                    assert_eq!(c.reason, Reason::MissingInOsm);
                    (c.key, c.new.unwrap_or_default())
                })
                .collect()
        };
        let p = |k: &str, v: &str| (k.to_string(), v.to_string());
        // CEDEX: postcode and city.
        let cedex = with_address(
            "e_leclerc",
            address("15004", Cedex, Some("Aurillac Cedex"), Some("15000")),
        );
        assert_eq!(
            suggested(&shop, &[&cedex]),
            [
                p("contact:pobox", "406"),
                p("contact:postcode", "15004"),
                p("contact:city", "Aurillac Cedex")
            ]
        );
        // Even with the place's postcode unknown.
        let unknown = with_address("e_leclerc", address("15004", Cedex, None, None));
        assert_eq!(
            suggested(&shop, &[&unknown]),
            [p("contact:pobox", "406"), p("contact:postcode", "15004")]
        );
        // OSM has them already.
        let osm = tags(&[
            ("shop", "supermarket"),
            ("contact:postcode", "15004"),
            ("contact:city", "Aurillac"),
        ]);
        assert_eq!(suggested(&osm, &[&cedex]), [p("contact:pobox", "406")]);
        let osm = tags(&[("shop", "supermarket"), ("contact:city", "Aurillac")]);
        assert_eq!(
            suggested(&osm, &[&cedex]),
            [p("contact:pobox", "406"), p("contact:postcode", "15004")]
        );
        // The same as the place's.
        let same = with_address("e_leclerc", address("15004", Cedex, None, Some("15004")));
        assert_eq!(suggested(&shop, &[&same]), [p("contact:pobox", "406")]);
        // From the line: only where the place's postcode is known.
        let line = with_address("renault", address("8021", Line, None, Some("8001")));
        assert_eq!(
            suggested(&shop, &[&line]),
            [p("contact:pobox", "406"), p("contact:postcode", "8021")]
        );
        let line = with_address("renault", address("8021", Line, None, None));
        assert_eq!(suggested(&shop, &[&line]), [p("contact:pobox", "406")]);
        // Only AllThePlaces' tag: counted, never suggested.
        let tag = with_address("axa_fr", address("78702", Tag, None, Some("78700")));
        assert_eq!(suggested(&shop, &[&tag]), [p("contact:pobox", "406")]);
        // Sources that disagree.
        let other = with_address("e_leclerc", address("15005", Cedex, None, None));
        assert_eq!(
            suggested(&shop, &[&cedex, &other]),
            [p("contact:pobox", "406")]
        );
        // No box suggestion, no postcode either.
        let osm = tags(&[("shop", "supermarket"), ("addr:postbox", "406")]);
        assert!(pobox_changes(&osm, &[&cedex], none, &counts, &mut w).is_empty());
        let get = |n: &AtomicU64| n.load(Ordering::Relaxed);
        assert_eq!(get(&counts.postcode), 4);
        assert_eq!(get(&counts.city), 1);
        assert_eq!(get(&counts.postcode_same), 1);
        assert_eq!(get(&counts.postcode_place_unknown), 1);
        assert_eq!(get(&counts.postcode_tag_differs), 1);
        assert_eq!(get(&counts.osm_has_postcode), 1);
        counts.log_counts();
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
