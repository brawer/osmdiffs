//! Turns `conflated.parquet` into `edits.parquet`: one row per proposed
//! OpenStreetMap edit, with everything needed to turn it into an
//! OSMChange element or a MapRoulette task. See
//! `docs/notes/2026-11-23-edits-parquet.md` for the plan and
//! `docs/outputs/EDITS_PARQUET.md` for the format.
//!
//! So far, the step proposes modifies of OSM features that AllThePlaces
//! matched: contact tags ([contact]) and post office boxes
//! ([pobox]), the Wikidata IDs of brands,
//! operators and networks ([wikidata]), opening hours
//! ([opening_hours]), the fuels and amenities of fuel stations
//! ([fuel]), the materials and numbers of fountains
//! ([fountain]), the collection times of post boxes
//! ([collection_times]), the materials and operators of recycling
//! containers ([recycling]), the brand of a feature that still has a
//! former brand ([rebrand]), and the service tags of postal partners
//! ([post_partner]), ATMs and money transfer agents ([host_service])
//! on their hosts.
//!
//! It reads `conflated.parquet` twice, and keeps in memory only the
//! statistics over all rows that the rules need, not the rows
//! themselves, so that the planet fits (#1059):
//!
//! 1. The first pass spills the rows that matched OSM features, and
//!    the ATP features that may become creates, to disk ([spill]), and
//!    collects the positions and sites that the create rules check.
//! 2. The matched rows come back sorted by OSM feature, so the rows of
//!    one feature are next to each other; they are grouped into a
//!    spool file. From it, the contact values that several features
//!    share are counted on disk, and then each feature is decided.
//! 3. The create candidates come back sorted by latitude, and are
//!    decided in clusters of nearby candidates; see
//!    [create::make_creates_sorted].
//! 4. The second pass picks up the full OSM side of the features that
//!    get an edit, from the first row that matched each, in the order
//!    of the rows.
//! 5. All edits come back sorted as in `edits.parquet`, and are written
//!    a row group at a time.
//!
//! Memory grows with the statistics (positions, matched sites,
//! deletion candidates, per-spider counts), not with the number of
//! matched rows or edits.

mod address;
mod agreement;
mod collection_times;
mod contact;
pub(crate) mod create;
mod fountain;
mod fuel;
mod host_service;
mod opening_hours;
mod pobox;
mod post_partner;
mod read;
mod rebrand;
mod recycling;
pub(crate) mod spill;
mod wikidata;
mod writer;

pub(crate) use writer::DISCLAIMER;

use crate::make_progress_bar;
use crate::matchers::brand_names::NsiNames;
use crate::matchers::contact::Nondescript;
use crate::pipeline::warning::Warning;
use anyhow::{Context, Result};
use indicatif::MultiProgress;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Tags as key-value pairs.
type Tags = Vec<(String, String)>;

/// Why a tag changes; written as `changes.reason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Reason {
    /// OSM has no such tag.
    MissingInOsm,
    /// OSM's value says something else.
    Differs,
    /// OSM's value is generic, such as a brand's home page, and ours
    /// is the page of this one place.
    GenericValue,
    /// OSM lists several values; ours is added to them.
    AddedValue,
    /// OSM's Wikidata IDs don't line up with its names.
    Misaligned,
    /// The edit only touches Wikidata IDs.
    WikidataOnly,
    /// Opening hours on the same days, differing by at most an hour a
    /// day.
    Small,
    /// Opening hours on the same days, differing by more than an hour
    /// on some day.
    Over60Min,
    /// Open on some day in one value and closed in the other.
    OtherDays,
    /// The same week, but other hours on public holidays.
    PublicHolidays,
    /// OSM's value has rules we don't edit by machine, such as
    /// seasons or comments; `new` is the same as `old`, and `atp` says
    /// what AllThePlaces has, for a person to decide.
    NeedsReview,
}

impl Reason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Reason::MissingInOsm => "missing_in_osm",
            Reason::Differs => "differs",
            Reason::GenericValue => "generic_value",
            Reason::AddedValue => "added_value",
            Reason::Misaligned => "misaligned",
            Reason::WikidataOnly => "wikidata_only",
            Reason::Small => "small",
            Reason::Over60Min => "over_60_min",
            Reason::OtherDays => "other_days",
            Reason::PublicHolidays => "public_holidays",
            Reason::NeedsReview => "needs_review",
        }
    }
}

/// One tag change: `old` is OSM's value, `None` if OSM has no such
/// tag; `new` is the value to set, `None` to remove the tag. `atp` is
/// AllThePlaces' value as written, for changes that a person must
/// decide ([Reason::NeedsReview]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Change {
    pub key: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub reason: Reason,
    pub atp: Option<String>,
    /// Whether the pipeline leaves the change for a mapper to decide,
    /// though it is no [Reason::NeedsReview]; see [Change::approved].
    #[serde(default)]
    pub unapproved: bool,
}

impl Change {
    /// Whether the web app should start the change as *edited*,
    /// rather than show it as *different* for a mapper to decide;
    /// written as `changes.approved`. Everything but
    /// [Reason::NeedsReview], whose `new` is only OSM's value, and
    /// changes that a rule marks [Change::unapproved], such as an
    /// `object:street` outside Germany ([address]).
    pub(crate) fn approved(&self) -> bool {
        self.reason != Reason::NeedsReview && !self.unapproved
    }

    fn new(key: &str, old: Option<&str>, new: Option<String>, reason: Reason) -> Change {
        Change {
            key: key.to_string(),
            old: old.map(str::to_string),
            new,
            reason,
            atp: None,
            unapproved: false,
        }
    }
}

/// One `conflated.parquet` row that feeds an edit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Source {
    /// The row's ordinal in `conflated.parquet`, its `fid` in
    /// `details.zip`.
    pub fid: u64,
    pub spider: String,
    /// `atp.fetched.timestamp`, in Unix milliseconds.
    pub fetched_millis: i64,
    /// ATP's `ref`, the spider's own ID for the feature.
    pub atp_ref: Option<String>,
    /// Whether the spider gives `atp_ref` to other features too, so
    /// that it identifies none; see [Source::unique_ref].
    pub ref_repeats: bool,
    /// A page a human can check: ATP's `website`, else `contact:website`.
    /// Not `atp.fetched.source_uri`, which is mostly an API endpoint.
    pub source_url: Option<String>,
    pub relation: String,
    pub rule: Option<String>,
    pub score: Option<f32>,
    pub distance_m: Option<f32>,
    /// `match.evidence.position`: how the ATP position was corrected
    /// before matching, today only `google_camera_coords`; `None` if it
    /// wasn't.
    pub position: Option<String>,
    /// `match.evidence.position_shift_deg`: degrees of longitude the
    /// ATP position was moved east by [`Self::position`].
    pub position_shift_deg: Option<f32>,
    pub importance: f32,
    /// ATP's representative point, as (longitude, latitude).
    pub atp_point: Option<(f64, f64)>,
    /// The ATP tags that the rules read; see [read::is_rule_key].
    pub tags: Tags,
    /// For a postal partner, ATM or money transfer agent, the service
    /// tags it would set on the OSM feature, such as `post_office` or
    /// `atm=yes`; see [post_partner::has_partner_edits] and
    /// [host_service::has_service_edits].
    pub service_tags: Option<Tags>,
    /// The `address` column: `addr:street` and `addr:housenumber`, the
    /// street spelled as in OSM; see [address].
    pub address: Option<Tags>,
    /// The post office box in ATP's one-line address, as the bare
    /// number for `contact:pobox`; see [pobox].
    #[serde(default)]
    pub post_box: Option<String>,
    /// The postcode and city of that box; see [pobox].
    #[serde(default)]
    pub post_box_address: Option<pobox::BoxAddress>,
    /// The `warnings` column of `conflated.parquet`, what a reviewer
    /// should check, such as `side_nearby` with `way/123`.
    #[serde(default)]
    pub warnings: Vec<Warning>,
}

impl Source {
    /// `atp_ref` if it identifies the feature, `None` if there is none
    /// or the spider gives it to other features too, as some spiders
    /// give each store the URL of their store list (#1121). Whatever
    /// keys on the spider and its `ref`, such as the ID of a create,
    /// goes by this.
    pub fn unique_ref(&self) -> Option<&str> {
        if self.ref_repeats {
            None
        } else {
            self.atp_ref.as_deref()
        }
    }

    fn order_key(&self) -> (&str, Option<&str>, i64) {
        (&self.spider, self.atp_ref.as_deref(), self.fetched_millis)
    }
}

/// An OSM feature that AllThePlaces matched, as the first pass sees it.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Element {
    /// The OSM tags that the rules read; see [read::is_rule_key].
    pub tags: Tags,
    /// Where the feature lies, as (longitude, latitude).
    pub position: Option<(f64, f64)>,
    pub sources: Vec<Source>,
}

/// The warning on an edit of details that only a look at the place
/// itself, or at street-level photos, can confirm, such as what a
/// fountain's trough is made of: aerial imagery doesn't show them, and
/// few mappers have mapped them. So far set by [fountain]; meant for
/// any such details of street furniture.
pub(crate) const NEEDS_STREET_LEVEL_VERIFICATION: &str = "needs_street_level_verification";

/// The codes of the warnings in `conflated.parquet` that say we moved
/// the AllThePlaces position before matching, by correcting a Google
/// Maps camera center or by converting from a Chinese datum. They go
/// with every edit that comes from such a row.
const POSITION_WARNINGS: [&str; 2] = ["datum_converted", "position_corrected"];

/// The [POSITION_WARNINGS] of `sources`.
pub(super) fn position_warnings<'a>(
    sources: impl IntoIterator<Item = &'a Source>,
) -> impl Iterator<Item = Warning> {
    sources
        .into_iter()
        .flat_map(|s| &s.warnings)
        .filter(|w| POSITION_WARNINGS.contains(&w.code.as_str()))
        .cloned()
}

/// What the rules decided for one OSM feature.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Decision {
    pub changes: Vec<Change>,
    #[serde(deserialize_with = "spill::static_strs")]
    pub topics: Vec<&'static str>,
    pub warnings: Vec<Warning>,
}

/// What the rules need besides the feature itself.
pub(crate) struct RuleContext<'a> {
    pub nondescript: &'a Nondescript,
    pub nsi: &'a NsiNames,
    /// Contact values that several OSM features carry, and words that
    /// recur in AllThePlaces email addresses; see
    /// [contact::shared_osm_values] and [contact::shared_email_words].
    pub shared_osm_values: &'a HashSet<String>,
    /// The spiders whose opening hours we trust.
    pub opening_hours: &'a opening_hours::Gate,
    /// The spiders whose fuels and amenities of fuel stations we
    /// trust, by key.
    pub fuel: &'a fuel::Gate,
    /// The spiders whose collection times of post boxes and parcel
    /// lockers we trust.
    pub collection_times: &'a collection_times::Gate,
    /// The spiders whose materials of recycling containers we trust.
    pub recycling: &'a recycling::Gate,
    /// The countries in which we suggest addresses.
    pub address: &'a address::Gate,
    /// What the `contact:pobox` rules did, for the run log.
    pub pobox: &'a pobox::Counts,
    /// What the contact rules did with shared values, for the run log.
    pub contact: &'a contact::Counts,
}

/// What [opening_hours::Gate] says about one spider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Verdict {
    /// Agrees with OSM often enough on matched pairs.
    Pass,
    /// Disagrees with OSM too often.
    Fail,
    /// Has too few matched pairs to judge.
    TooFew,
    /// Gives one value for nearly every feature.
    Template,
}

impl Verdict {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::TooFew => "too_few",
            Verdict::Template => "template",
        }
    }
}

/// The verdicts of the gates on each spider of a `spider-stats.parquet`
/// file, by spider and gate; so far only `opening_hours`, since
/// contacts have no gate (see "Modify: contact tags" in
/// `docs/notes/2026-11-23-edits-parquet.md`). For
/// `spider_hours_contacts`, which compares them with last week's.
pub(crate) fn gate_verdicts(
    spider_stats: &Path,
) -> Result<std::collections::BTreeMap<(String, &'static str), Verdict>> {
    let mut out = std::collections::BTreeMap::new();
    for (spider, verdict) in opening_hours::verdicts(spider_stats)? {
        out.insert((spider, "opening_hours"), verdict);
    }
    Ok(out)
}

/// Decides the edit for one OSM feature, or `None` if there is
/// nothing to change. Sources are taken in a fixed order (spider, then
/// ATP ref), so the same input always gives the same edit.
pub(crate) fn decide(element: &mut Element, ctx: &RuleContext) -> Option<Decision> {
    element
        .sources
        .sort_by(|a, b| a.order_key().cmp(&b.order_key()));
    let osm = &element.tags;
    let mut decision = Decision::default();

    // A business matched as `same`: contact tags and Wikidata IDs.
    let business: Vec<&Source> = element
        .sources
        .iter()
        .filter(|s| s.service_tags.is_none() && s.relation == "same")
        .collect();
    // A registry's page about a place isn't the place's website; see
    // [contact::heritage_changes].
    let mut registry_pages: Vec<&str> = Vec::new();
    let is_page = |k: &str| k == "website" || k == "contact:website";
    let registry_tags: Vec<(&str, Tags)> = business
        .iter()
        .filter(|s| contact::is_registry(&s.spider))
        .map(|s| {
            if let Some((_, v)) = s.tags.iter().find(|(k, _)| is_page(k)) {
                registry_pages.push(v.as_str());
            }
            let tags = s
                .tags
                .iter()
                .filter(|(k, _)| !is_page(k))
                .cloned()
                .collect();
            (s.spider.as_str(), tags)
        })
        .collect();
    let contacts: Vec<contact::ContactSource> = business
        .iter()
        .filter(|s| !contact::is_registry(&s.spider))
        .map(|s| contact::ContactSource {
            spider: &s.spider,
            tags: &s.tags,
        })
        .chain(
            registry_tags
                .iter()
                .map(|(spider, tags)| contact::ContactSource { spider, tags }),
        )
        .collect();
    let changes = contact::contact_changes(
        osm,
        &contacts,
        ctx.nondescript,
        ctx.shared_osm_values,
        element.position,
        ctx.contact,
        &mut decision.warnings,
    );
    let mut changes = changes;
    changes.extend(contact::heritage_changes(
        osm,
        &registry_pages,
        ctx.shared_osm_values,
        &mut decision.warnings,
    ));
    // The post office box of the place; see [pobox].
    changes.extend(pobox::pobox_changes(
        osm,
        &business,
        |key| ctx.shared_osm_values.contains(key),
        ctx.pobox,
        &mut decision.warnings,
    ));
    if !changes.is_empty() {
        decision.topics.push("contact");
        decision.changes.extend(changes);
    }
    let business_tags: Vec<&Tags> = business.iter().map(|s| &s.tags).collect();
    let changes = wikidata::wikidata_changes(
        osm,
        &business_tags,
        ctx.nsi,
        element.position,
        &mut decision.warnings,
    );
    if !changes.is_empty() {
        decision.topics.push("wikidata");
        decision.changes.extend(changes);
    }
    // A feature that still has a brand that AllThePlaces' brand
    // replaced: the new brand, instead of lining up the old one's IDs.
    let changes = rebrand::rebrand_changes(osm, &business_tags, ctx.nsi, element.position);
    if !changes.is_empty() {
        decision
            .changes
            .retain(|c| !changes.iter().any(|r| r.key == c.key));
        if !decision
            .changes
            .iter()
            .any(|c| c.key.ends_with(":wikidata"))
        {
            decision.topics.retain(|t| *t != "wikidata");
        }
        decision.topics.push(rebrand::TOPIC);
        decision.warnings.push(Warning::bare(rebrand::WARNING));
        decision.changes.extend(changes);
    }
    // No hours for an ATM or money transfer agent: ATP often gives the
    // hours of the bank or store, where OSM's ATM is `24/7`, and
    // MoneyGram gives closed days as `00:00-24:00`; see [host_service]
    // and https://github.com/alltheplaces/alltheplaces/issues/20892.
    let hours_sources: Vec<(&str, &Tags)> = business
        .iter()
        .filter(|s| !host_service::is_service(&s.tags))
        .map(|s| (s.spider.as_str(), &s.tags))
        .collect();
    let changes = opening_hours::opening_hours_changes(
        osm,
        &hours_sources,
        ctx.opening_hours,
        &mut decision.warnings,
    );
    if !changes.is_empty() {
        decision.topics.push("opening_hours");
        decision.changes.extend(changes);
    }
    let changes = fuel::fuel_changes(osm, &hours_sources, ctx.fuel);
    if !changes.is_empty() {
        decision.topics.push(fuel::TOPIC);
        decision.changes.extend(changes);
    }
    // A fountain matched as `same`: what its parts are made of, and
    // more, from a city's register of fountains.
    let same_sources: Vec<(&str, &Tags)> = business
        .iter()
        .map(|s| (s.spider.as_str(), &s.tags))
        .collect();
    let changes = fountain::fountain_changes(osm, &same_sources);
    if !changes.is_empty() {
        decision.topics.push(fountain::TOPIC);
        decision
            .warnings
            .push(Warning::bare(NEEDS_STREET_LEVEL_VERIFICATION));
        decision.changes.extend(changes);
    }
    // A post box or parcel locker matched as `same`: when post is
    // collected from it.
    let changes = collection_times::collection_times_changes(
        osm,
        &same_sources,
        ctx.collection_times,
        &mut decision.warnings,
    );
    if !changes.is_empty() {
        decision.topics.push(collection_times::TOPIC);
        decision.changes.extend(changes);
    }
    // A recycling container matched as `same`: what it takes, and who
    // runs it.
    let changes = recycling::recycling_changes(osm, &same_sources, ctx.recycling);
    if !changes.is_empty() {
        decision.topics.push(recycling::TOPIC);
        decision.changes.extend(changes);
    }
    // The street and house number from AllThePlaces, with the street
    // spelled as in OSM.
    let changes = address::address_changes(
        osm,
        &business,
        |s| create::feature_country(&s.tags, s.atp_point?),
        ctx.address,
    );
    if !changes.is_empty() {
        decision.topics.push(address::TOPIC);
        decision.changes.extend(changes);
        // Such as `side_nearby`: the street may be on another side.
        decision.warnings.extend(
            business
                .iter()
                .filter(|s| s.address.is_some())
                .flat_map(|s| &s.warnings)
                .filter(|w| address::is_address_warning(w))
                .cloned(),
        );
    }

    // A postal partner, ATM or money transfer agent, in its host or on
    // its own: service tags only.
    let mut partner: Option<Tags> = None;
    let mut service_tags: Vec<Tags> = element
        .sources
        .iter()
        .filter_map(|s| s.service_tags.clone())
        .collect();
    host_service::drop_disagreeing_owners(&mut service_tags);
    // A business's own `atm=yes`, merged with that of any ATM in it,
    // so that the feature gets one `atm` change.
    service_tags.extend(
        business
            .iter()
            .map(|s| host_service::own_atm_tags(&s.tags, osm))
            .filter(|tags| !tags.is_empty()),
    );
    for tags in service_tags {
        match &mut partner {
            None => partner = Some(tags),
            Some(merged) => post_partner::merge_edits(merged, tags),
        }
    }
    // A bitcoin ATM matched as `same`: whether it sells bitcoin, and
    // takes or pays out cash. From the first that has any, as for
    // contacts.
    if let Some(tags) = business
        .iter()
        .map(|s| host_service::bitcoin_atm_tags(&s.tags, osm))
        .find(|tags| !tags.is_empty())
    {
        if host_service::changes_cash(&tags, osm) {
            decision
                .warnings
                .push(Warning::bare(host_service::CASH_DIFFERS));
        }
        match &mut partner {
            None => partner = Some(tags),
            Some(merged) => merged.extend(tags),
        }
    }
    let changes = post_partner::partner_changes(osm, partner.unwrap_or_default());
    for change in changes {
        let topic = post_partner::service_topic(&change.key);
        if !decision.topics.contains(&topic) {
            decision.topics.push(topic);
        }
        decision.changes.push(change);
    }

    if decision.changes.is_empty() {
        return None;
    }
    if decision
        .changes
        .iter()
        .all(|c| c.key.ends_with(":wikidata"))
    {
        for change in &mut decision.changes {
            change.reason = Reason::WikidataOnly;
        }
    }
    decision.changes.sort_by(|a, b| a.key.cmp(&b.key));
    // Such as `position_corrected`: the edit comes from these sources,
    // whose positions we moved.
    decision
        .warnings
        .extend(position_warnings(element.sources.iter()));
    decision.warnings.sort();
    decision.warnings.dedup();
    Some(decision)
}

/// The ID of a modify: stable across weeks while the same keys of the
/// same feature change, so that a MapRoulette task keeps its status.
pub(crate) fn modify_id(osm_type: &str, osm_id: u64, changes: &[Change]) -> String {
    let mut keys: Vec<&str> = changes.iter().map(|c| c.key.as_str()).collect();
    keys.sort_unstable();
    let text = format!("modify/{osm_type}/{osm_id}/{}", keys.join(";"));
    crate::utils::sha256_hex(text.as_bytes())[..16].to_string()
}

/// Bytes that the spills of `make_edits` buffer in all, at any time;
/// see [spill::Spill]. A quarter of what other steps give a single
/// external sort ([super::EXTERNAL_SORT_CHUNK_BYTES]), since a spill
/// buffers encoded items, which take less than decoded ones.
const SPILL_BYTES: usize = super::EXTERNAL_SORT_CHUNK_BYTES / 4;

/// How many OSM features are decided at once, in parallel.
const DECIDE_CHUNK: usize = 16_384;

/// Logs the memory in use, after a part of `make_edits`.
fn log_memory(message: &'static str) {
    let stats = super::memstats::snapshot();
    log::info!(
        rss_bytes = stats.rss_bytes,
        rss_peak_bytes = stats.rss_peak_bytes,
        rss_anon_bytes = stats.rss_anon_bytes,
        rss_file_bytes = stats.rss_file_bytes,
        cgroup_current_bytes = stats.cgroup_current_bytes,
        cgroup_peak_bytes = stats.cgroup_peak_bytes;
        "{message}"
    );
}

/// The values that the rules take for generic because several places
/// share them: the contact values that more than two of the matched OSM
/// features carry, and the words of email addresses that recur in the
/// ATP rows that matched them; see [contact::shared_osm_keys] and
/// [contact::email_addresses]. Counted on disk, in `scratch`, so
/// that memory doesn't grow with the number of distinct values.
fn shared_values(
    grouped: &crate::tables::RecordReader,
    workdir: &Path,
    scratch: &Path,
) -> Result<HashSet<String>> {
    use crate::tables::StringCounts;
    let budget = SPILL_BYTES;
    // StringCounts takes plain items, so a read error stops the items
    // here and comes out after the count.
    let error: std::cell::RefCell<Option<anyhow::Error>> = Default::default();
    let elements = || -> Result<_> {
        Ok(read::grouped_elements(grouped)?.map_while(|e| match e {
            Ok(e) => Some(e),
            Err(e) => {
                error.borrow_mut().get_or_insert(e);
                None
            }
        }))
    };
    let check = || match error.borrow_mut().take() {
        Some(e) => Err(e.context("could not read the matched features")),
        None => Ok(()),
    };
    let mut shared = HashSet::new();
    let counts = StringCounts::create(
        elements()?.flat_map(|g| {
            contact::shared_osm_keys(&g.element.tags)
                .into_iter()
                .map(|k| (k, 1))
        }),
        workdir,
        &scratch.join("osm-values"),
        budget,
    )?;
    check()?;
    shared.extend(
        counts
            .iter()
            .filter(|(_, n)| contact::is_shared_count(*n))
            .map(|(k, _)| k.to_string()),
    );
    drop(counts);
    let emails = StringCounts::create(
        elements()?.flat_map(|g| {
            g.element
                .sources
                .into_iter()
                .filter(|s| s.service_tags.is_none())
                .flat_map(|s| contact::email_addresses(&s.tags))
                .map(|e| (e, 1))
                .collect::<Vec<_>>()
        }),
        workdir,
        &scratch.join("emails"),
        budget,
    )?;
    check()?;
    let words = StringCounts::create(
        emails
            .iter()
            .flat_map(|(email, _)| contact::email_word_keys(email).into_iter().map(|k| (k, 1))),
        workdir,
        &scratch.join("email-words"),
        budget,
    )?;
    shared.extend(
        words
            .iter()
            .filter(|(_, n)| contact::is_shared_count(*n))
            .map(|(k, _)| k.to_string()),
    );
    drop(words);
    drop(emails);
    let boxes = StringCounts::create(
        elements()?.flat_map(|g| {
            g.element
                .sources
                .iter()
                .filter_map(pobox::shared_box_keys)
                .map(|k| (k, 1))
                .collect::<Vec<_>>()
        }),
        workdir,
        &scratch.join("post-boxes"),
        budget,
    )?;
    check()?;
    shared.extend(
        boxes
            .iter()
            .filter(|(_, n)| pobox::is_shared_count(*n))
            .map(|(k, _)| k.to_string()),
    );
    Ok(shared)
}

/// Which spiders may edit which keys of fuel stations, which may edit
/// collection times, and which recycling containers, from the features
/// in `grouped`; see [fuel::Gate], [collection_times::Gate] and
/// [recycling::Gate].
fn attribute_gates(
    grouped: &crate::tables::RecordReader,
) -> Result<(fuel::Gate, collection_times::Gate, recycling::Gate)> {
    let mut gate = fuel::Gate::default();
    let mut collection = collection_times::Gate::default();
    let mut recycling = recycling::Gate::default();
    for g in read::grouped_elements(grouped)? {
        let element = g?.element;
        let sources: Vec<(&str, &Tags)> = element
            .sources
            .iter()
            .filter(|s| s.service_tags.is_none() && s.relation == "same")
            .map(|s| (s.spider.as_str(), &s.tags))
            .collect();
        gate.add(&element.tags, &sources);
        collection.add(&element.tags, &sources);
        recycling.add(&element.tags, &sources);
    }
    gate.finish();
    collection.finish();
    recycling.finish();
    Ok((gate, collection, recycling))
}

/// The files `make_edits` reads besides `conflated.parquet`.
fn inputs(workdir: &Path) -> Vec<PathBuf> {
    let mut paths = super::atp::nondescript::paths(workdir);
    let nsi = super::nsi::path(workdir);
    if nsi.exists() {
        paths.push(nsi);
    }
    paths
}

/// Builds `edits.parquet` in `workdir` from `conflated`, leaving out
/// the rows of `unhealthy` spiders (see
/// [super::spider_churn::unhealthy_spiders], which reads
/// `spider_stats`). `provenance_bom` goes
/// into the file's metadata.
pub fn make_edits(
    conflated: &Path,
    spider_stats: &Path,
    unhealthy: &BTreeSet<String>,
    provenance_bom: &str,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join("edits.parquet");
    let sidecar = super::spider_creates::sidecar_path(workdir);
    let outcomes_path = create::outcomes_path(workdir);
    let extra = inputs(workdir);
    let repeated_refs_path = super::spider_stats::repeated_refs_path(workdir);
    let mut all_inputs: Vec<&Path> = vec![conflated, spider_stats, &repeated_refs_path];
    all_inputs.extend(extra.iter().map(PathBuf::as_path));
    if super::is_current(&[&out, &sidecar, &outcomes_path], &all_inputs)? {
        return Ok(out);
    }
    let start = Instant::now();
    let paths = super::atp::nondescript::paths(workdir);
    let nondescript = Nondescript::open(&paths[0], &paths[1], &paths[2])?;
    let nsi_path = super::nsi::path(workdir);
    let nsi = if nsi_path.exists() {
        NsiNames::open(&nsi_path)?
    } else {
        NsiNames::default()
    };
    let repeated_refs = super::spider_stats::read_repeated_refs(&repeated_refs_path)?;
    let bar = make_progress_bar(progress, "edits.collect", 0, "rows");
    let read::FirstPass {
        modifies,
        candidates,
        deletion_candidates,
        deleted,
        positions,
        matched_sites,
        country_positions,
        early_skips,
        mut outcomes,
    } = read::first_pass(conflated, unhealthy, &repeated_refs, workdir, &bar)?;
    bar.finish();
    log_memory("make_edits: first pass");
    let scratch = tempfile::Builder::new()
        .prefix("edits-")
        .tempdir_in(workdir)
        .context("could not create a scratch directory")?;
    let num_rows = modifies.len();
    let grouped = read::group_elements(modifies, &scratch.path().join("elements"))?;
    let num_elements = grouped.len();
    let shared_osm_values = shared_values(&grouped, workdir, scratch.path())?;
    log_memory("make_edits: shared values");
    let hours_gate = opening_hours::Gate::open(spider_stats)?;
    let (fuel_gate, collection_gate, recycling_gate) = attribute_gates(&grouped)?;
    let address_gate = address::Gate::new();
    let pobox_counts = pobox::Counts::default();
    let contact_counts = contact::Counts::default();
    let ctx = RuleContext {
        nondescript: &nondescript,
        nsi: &nsi,
        shared_osm_values: &shared_osm_values,
        opening_hours: &hours_gate,
        fuel: &fuel_gate,
        collection_times: &collection_gate,
        recycling: &recycling_gate,
        address: &address_gate,
        pobox: &pobox_counts,
        contact: &contact_counts,
    };

    // The edits, sorted as in the file; see [read::EditKey].
    let mut edits: spill::Spill<read::EditKey, writer::Edit> =
        spill::Spill::new(workdir, "edits", SPILL_BYTES / 2)?;
    let mut decided: spill::Spill<u64, read::DecidedElement> =
        spill::Spill::new(workdir, "decided", SPILL_BYTES / 2)?;
    let mut elements = read::grouped_elements(&grouped)?.peekable();
    while elements.peek().is_some() {
        let chunk: Vec<read::GroupedElement> = elements
            .by_ref()
            .take(DECIDE_CHUNK)
            .collect::<Result<_>>()?;
        let results: Vec<(u64, read::DecidedElement)> = chunk
            .into_par_iter()
            .filter_map(|mut g| {
                if deleted.contains(&g.key) {
                    return None;
                }
                let decision = decide(&mut g.element, &ctx)?;
                Some((
                    g.first_row,
                    read::DecidedElement {
                        position: g.element.position,
                        sources: g.element.sources,
                        decision,
                    },
                ))
            })
            .collect();
        for (row, element) in results {
            decided.push(row, &element)?;
        }
    }
    drop(grouped);
    address_gate.log_counts();
    pobox_counts.log_counts();
    contact_counts.log_counts("modify");
    let num_decided = decided.len();
    log_memory("make_edits: decisions");

    let mut spider_gate = create::SpiderGate::open(spider_stats)?;
    spider_gate.set_countries(country_positions);
    let mut num_creates = 0u64;
    let contact_counts_create = contact::Counts::default();
    let mut create_stats = create::make_creates_sorted(
        candidates
            .sorted()?
            .map(|c| c.map(|((_, row), candidate)| (row, candidate))),
        &create::CreateContext {
            nondescript: &nondescript,
            shared_osm_values: &shared_osm_values,
            contact: &contact_counts_create,
            opening_hours: &hours_gate,
            fuel: &fuel_gate,
            spiders: &spider_gate,
            deletion_candidates: &deletion_candidates,
            positions: &positions,
            matched_sites: &matched_sites,
        },
        |edit| {
            // After every modify, whose sequence numbers are rows.
            let seq = u64::MAX / 2 + num_creates;
            num_creates += 1;
            edits.push(read::edit_key(&edit, seq), &edit)
        },
        |row, skip| outcomes.set(row, skip),
    )?;
    outcomes
        .write(&outcomes_path)
        .context("could not write create outcomes")?;
    drop(outcomes);
    create_stats.add(&early_skips);
    contact_counts_create.log_counts("create");
    log_memory("make_edits: creates");
    let skipped = |skip: create::Skip| create_stats.skipped(skip);
    log::info!(
        candidates = create_stats.candidates(),
        creates = num_creates,
        merged = create_stats.merged,
        deletion_candidates = deletion_candidates.len(),
        skipped_kind = skipped(create::Skip::Kind),
        skipped_similar_nearby = skipped(create::Skip::Similar),
        skipped_spider_position = skipped(create::Skip::SpiderPosition),
        skipped_spider_country_position = skipped(create::Skip::SpiderCountryPosition),
        skipped_shared_position = skipped(create::Skip::SharedPosition),
        skipped_twin = skipped(create::Skip::Twin),
        skipped_moved = skipped(create::Skip::Moved),
        skipped_matched_site = skipped(create::Skip::MatchedSite),
        skipped_host_far = skipped(create::Skip::HostFar),
        skipped_coarse_position = skipped(create::Skip::CoarsePosition),
        skipped_incomplete = skipped(create::Skip::Incomplete),
        skipped_unnamed = skipped(create::Skip::Unnamed);
        "make_edits: creates"
    );
    super::spider_creates::write_sidecar(&create_stats, &sidecar)
        .context("could not write per-spider create counts")?;
    drop((deletion_candidates, positions, matched_sites));

    let bar = make_progress_bar(progress, "edits.write", 0, "rows");
    read::complete_edits(conflated, decided.sorted()?, &bar, |row, edit| {
        edits.push(read::edit_key(&edit, row), &edit)
    })?;
    bar.finish();
    log_memory("make_edits: modifies");
    let stats = writer::write(
        &out,
        edits.sorted()?.map(|e| e.map(|(_, edit)| edit)),
        provenance_bom,
    )
    .context("could not write edits")?;
    drop(scratch);
    if stats.duplicate_ids > 0 {
        log::warn!(
            duplicate_ids = stats.duplicate_ids,
            first = stats.first_duplicate_id.as_deref();
            "make_edits: edits share an id"
        );
    }
    debug_assert_eq!(
        stats.duplicate_ids, 0,
        "edit ids must be unique, but {:?} repeats",
        stats.first_duplicate_id
    );
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        matched_rows = num_rows,
        matched_osm_features = num_elements,
        modifies = num_decided,
        edits = stats.edits,
        changes = stats.changes,
        contact = stats.topic("contact"),
        wikidata = stats.topic("wikidata"),
        opening_hours = stats.topic("opening_hours"),
        fuel = stats.topic(fuel::TOPIC),
        collection_times = stats.topic(collection_times::TOPIC),
        recycling = stats.topic(recycling::TOPIC),
        brand = stats.topic(rebrand::TOPIC),
        post_partner = stats.topic("post_partner"),
        atm = stats.topic("atm"),
        money_transfer = stats.topic("money_transfer"),
        new_poi = stats.topic("new_poi"),
        bytes_written = std::fs::metadata(&out)?.len();
        "make_edits: done"
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_review_is_not_approved() {
        let change = |reason| Change::new("opening_hours", Some("x"), Some("x".into()), reason);
        assert!(!change(Reason::NeedsReview).approved());
        for reason in [
            Reason::MissingInOsm,
            Reason::Differs,
            Reason::GenericValue,
            Reason::AddedValue,
            Reason::Small,
            Reason::Over60Min,
            Reason::OtherDays,
            Reason::PublicHolidays,
            Reason::Misaligned,
            Reason::WikidataOnly,
        ] {
            assert!(change(reason).approved(), "{reason:?}");
        }
    }

    fn tags(t: &[(&str, &str)]) -> Tags {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn source(spider: &str, relation: &str, t: &[(&str, &str)]) -> Source {
        Source {
            spider: spider.to_string(),
            relation: relation.to_string(),
            tags: tags(t),
            ..Source::default()
        }
    }

    fn ctx_decide(element: &mut Element) -> Option<Decision> {
        let nondescript = Nondescript::none();
        let nsi = NsiNames::default();
        decide(
            element,
            &RuleContext {
                nondescript: &nondescript,
                nsi: &nsi,
                shared_osm_values: &HashSet::new(),
                opening_hours: &opening_hours::Gate::trusting(&["valora"]),
                fuel: &fuel::Gate::trusting(&[("eni", "IT", "fuel:lpg")]),
                collection_times: &collection_times::Gate::trusting(&["royal_mail_gb"]),
                recycling: &recycling::Gate::trusting(&["texcycle_bg"]),
                address: &address::Gate::trusting(&["CH"]),
                pobox: &pobox::Counts::default(),
                contact: &contact::Counts::default(),
            },
        )
    }

    #[test]
    fn suggests_address_in_trusted_country() {
        let mut migros = source("migros_ch", "same", &[("shop", "supermarket")]);
        migros.address = Some(tags(&[
            ("addr:housenumber", "12"),
            ("addr:street", "Bahnhofstrasse"),
        ]));
        let mut element = Element {
            tags: tags(&[("shop", "supermarket")]),
            sources: vec![migros.clone()],
            ..Element::default()
        };
        // Without a position, the country is unknown.
        assert_eq!(ctx_decide(&mut element), None);
        migros.atp_point = Some((8.5155, 47.1665)); // Zug, Switzerland
        element.sources = vec![migros.clone()];
        let decision = ctx_decide(&mut element).expect("decision");
        assert_eq!(decision.topics, ["address"]);
        assert_eq!(decision.changes.len(), 2);
        assert!(decision.warnings.is_empty());
        // The address's warnings go with its changes.
        migros.warnings = vec![
            Warning::with_param("side_nearby", "way/123"),
            Warning::bare("something_else"),
        ];
        element.sources = vec![migros.clone()];
        let decision = ctx_decide(&mut element).expect("decision");
        assert_eq!(
            decision.warnings,
            [Warning::with_param("side_nearby", "way/123")]
        );
        migros.atp_point = Some((13.4, 52.5)); // Berlin, Germany
        element.sources = vec![migros];
        assert_eq!(ctx_decide(&mut element), None);
    }

    #[test]
    fn combines_topics_into_one_edit() {
        let mut element = Element {
            tags: tags(&[("shop", "kiosk"), ("brand", "Valora")]),
            sources: vec![
                source(
                    "valora",
                    "same",
                    &[
                        ("phone", "+41 44 123 45 67"),
                        ("brand", "Valora"),
                        ("brand:wikidata", "Q685551"),
                    ],
                ),
                Source {
                    service_tags: Some(tags(&[("post_office", "post_partner")])),
                    ..source("dhl", "located_in", &[])
                },
            ],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["contact", "wikidata", "post_partner"]);
        let keys: Vec<&str> = decision.changes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["brand:wikidata", "phone", "post_office"]);
        assert_eq!(decision.changes[0].reason, Reason::MissingInOsm);
    }

    #[test]
    fn post_box_collection_times() {
        let mut element = Element {
            tags: tags(&[
                ("amenity", "post_box"),
                ("collection_times", "Mo-Fr 16:45; Sa 09:00"),
            ]),
            sources: vec![source(
                "royal_mail_gb",
                "same",
                &[
                    ("amenity", "post_box"),
                    ("collection_times", "Mo-Fr 09:00; Sa 07:00"),
                ],
            )],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["collection_times"]);
        assert_eq!(
            decision.changes,
            [Change::new(
                "collection_times",
                Some("Mo-Fr 16:45; Sa 09:00"),
                Some("Mo-Fr 09:00; Sa 07:00".to_string()),
                Reason::Over60Min
            )]
        );
        assert!(decision.warnings.is_empty());
    }

    /// The warnings that say we moved the ATP position go with every
    /// edit of the row; the address warnings only with its address.
    #[test]
    fn position_warnings_go_with_the_edit() {
        let mut post_box = source(
            "royal_mail_gb",
            "same",
            &[
                ("amenity", "post_box"),
                ("collection_times", "Mo-Fr 09:00; Sa 07:00"),
            ],
        );
        let corrected = Warning::new(
            "position_corrected",
            vec!["google_camera".to_string(), "0.0001234".to_string()],
        );
        let converted = Warning::with_param("datum_converted", "gcj02");
        post_box.warnings = vec![
            corrected.clone(),
            Warning::with_param("side_nearby", "way/1"),
            converted.clone(),
        ];
        let mut element = Element {
            tags: tags(&[
                ("amenity", "post_box"),
                ("collection_times", "Mo-Fr 16:45; Sa 09:00"),
            ]),
            sources: vec![post_box],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["collection_times"]);
        assert_eq!(decision.warnings, [converted, corrected]);
    }

    #[test]
    fn clothes_bank_materials_and_operator() {
        let mut element = Element {
            tags: tags(&[
                ("amenity", "recycling"),
                ("recycling_type", "container"),
                ("recycling:clothes", "yes"),
            ]),
            sources: vec![source(
                "texcycle_bg",
                "same",
                &[
                    ("amenity", "recycling"),
                    ("recycling:clothes", "yes"),
                    ("recycling:shoes", "yes"),
                    ("operator", "TexCycle"),
                    ("operator:wikidata", "Q85614408"),
                ],
            )],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["recycling"]);
        let added = |key: &str, value: &str| {
            Change::new(key, None, Some(value.to_string()), Reason::MissingInOsm)
        };
        assert_eq!(
            decision.changes,
            [
                added("operator", "TexCycle"),
                added("operator:wikidata", "Q85614408"),
                added("recycling:shoes", "yes"),
            ]
        );
        assert!(decision.warnings.is_empty());
    }

    #[test]
    fn own_atm_merges_with_host_service() {
        let seven_bank = Source {
            service_tags: Some(tags(&[("atm", "yes"), ("atm:operator", "セブン銀行")])),
            ..source("seven_bank_jp", "located_in", &[("amenity", "atm")])
        };
        let store = source(
            "seven_eleven_jp",
            "same",
            &[("shop", "convenience"), ("atm", "yes")],
        );
        let mut element = Element {
            tags: tags(&[("shop", "convenience")]),
            sources: vec![store.clone(), seven_bank],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["atm"]);
        let keys: Vec<&str> = decision.changes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["atm", "atm:operator"]);

        // The store alone.
        let mut element = Element {
            tags: tags(&[("shop", "convenience")]),
            sources: vec![store.clone()],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["atm"]);
        assert_eq!(
            decision.changes,
            [Change::new(
                "atm",
                None,
                Some("yes".to_string()),
                Reason::MissingInOsm
            )]
        );

        // OSM says otherwise.
        let mut element = Element {
            tags: tags(&[("shop", "convenience"), ("atm", "no")]),
            sources: vec![store],
            ..Element::default()
        };
        assert_eq!(ctx_decide(&mut element), None);
    }

    #[test]
    fn bitcoin_atm_gets_currency_and_cash() {
        let atp = &[
            ("amenity", "atm"),
            ("brand", "Coinhub"),
            ("currency:XBT", "yes"),
            ("cash_in", "yes"),
            ("cash_out", "no"),
            ("opening_hours", "Mo-Su 06:00-22:00"),
        ];
        let mut element = Element {
            tags: tags(&[("amenity", "atm"), ("cash_in", "yes")]),
            sources: vec![source("coinhub_us", "same", atp)],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["atm"]);
        let keys: Vec<&str> = decision.changes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["cash_out", "currency:XBT"]);
        assert!(decision.warnings.is_empty());

        // OSM says the ATM pays out cash.
        let mut element = Element {
            tags: tags(&[
                ("amenity", "atm"),
                ("currency:XBT", "yes"),
                ("cash_in", "yes"),
                ("cash_out", "yes"),
            ]),
            sources: vec![source("coinhub_us", "same", atp)],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(
            decision.changes,
            [Change::new(
                "cash_out",
                Some("yes"),
                Some("no".to_string()),
                Reason::Differs
            )]
        );
        assert_eq!(decision.warnings, [Warning::bare("cash_differs")]);
    }

    #[test]
    fn fuel_station_gets_fuels() {
        let eni = source(
            "eni",
            "same",
            &[
                ("amenity", "fuel"),
                ("addr:country", "IT"),
                ("fuel:lpg", "yes"),
                ("car_wash", "yes"),
            ],
        );
        let mut element = Element {
            tags: tags(&[("amenity", "fuel")]),
            sources: vec![eni.clone()],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["fuel"]);
        assert_eq!(
            decision.changes,
            [Change::new(
                "fuel:lpg",
                None,
                Some("yes".to_string()),
                Reason::MissingInOsm
            )]
        );

        // Not from a store at the station.
        let mut element = Element {
            tags: tags(&[("amenity", "fuel")]),
            sources: vec![Source {
                relation: "located_in".to_string(),
                ..eni
            }],
            ..Element::default()
        };
        assert_eq!(ctx_decide(&mut element), None);
    }

    #[test]
    fn former_brand_gets_the_new_brand() {
        let apollo = source(
            "apollostation_jp",
            "same",
            &[
                ("amenity", "fuel"),
                ("addr:country", "JP"),
                ("brand", "apollostation"),
                ("brand:wikidata", "Q114731101"),
                ("phone", "+81 547-56-0130"),
            ],
        );
        let mut element = Element {
            tags: tags(&[
                ("amenity", "fuel"),
                ("name", "出光"),
                ("brand", "出光"),
                ("brand:wikidata", "Q2216770"),
            ]),
            sources: vec![apollo],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.topics, ["contact", "brand"]);
        let keys: Vec<&str> = decision.changes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["brand", "brand:wikidata", "name", "phone"]);
        assert_eq!(decision.warnings, [Warning::bare("former_brand")]);
    }

    #[test]
    fn id_only_edits_say_so() {
        let mut element = Element {
            tags: tags(&[("brand", "Valora")]),
            sources: vec![source(
                "valora",
                "same",
                &[("brand", "Valora"), ("brand:wikidata", "Q685551")],
            )],
            ..Element::default()
        };
        let decision = ctx_decide(&mut element).expect("an edit");
        assert_eq!(decision.changes[0].reason, Reason::WikidataOnly);
    }

    #[test]
    fn partners_never_edit_contacts() {
        // A partner matched as `same` only edits its service tags.
        let mut element = Element {
            tags: tags(&[("shop", "kiosk"), ("post_office", "post_partner")]),
            sources: vec![Source {
                service_tags: Some(Vec::new()),
                ..source("dhl", "same", &[("phone", "+49 30 1234567")])
            }],
            ..Element::default()
        };
        assert_eq!(ctx_decide(&mut element), None);
    }

    #[test]
    fn decisions_do_not_depend_on_source_order() {
        let a = source("a", "same", &[("phone", "+41 44 765 43 21")]);
        let b = source("b", "same", &[("email", "b@example.ch")]);
        let mut one = Element {
            sources: vec![a.clone(), b.clone()],
            ..Element::default()
        };
        let mut two = Element {
            sources: vec![b, a],
            ..Element::default()
        };
        assert_eq!(ctx_decide(&mut one), ctx_decide(&mut two));
    }

    #[test]
    fn test_modify_id() {
        let change = |key: &str| Change::new(key, None, Some("x".into()), Reason::MissingInOsm);
        let id = modify_id("node", 42, &[change("phone"), change("email")]);
        assert_eq!(id.len(), 16);
        assert_eq!(
            id,
            modify_id("node", 42, &[change("email"), change("phone")])
        );
        assert_ne!(id, modify_id("node", 42, &[change("email")]));
        assert_ne!(
            id,
            modify_id("way", 42, &[change("email"), change("phone")])
        );
    }
}
