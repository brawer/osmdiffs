//! Host services: ATMs (`amenity=atm`) and money transfer agents
//! (`amenity=money_transfer`), such as a Seven Bank ATM in a 7-Eleven
//! or a Western Union counter in a Walgreens. AllThePlaces lists them
//! as features of their own. OpenStreetMap maps an ATM either as an
//! `amenity=atm` node, or as `atm=yes` on the bank or store that has
//! it, and a money transfer agent as `amenity=money_transfer` when it
//! is a place of its own, or else as `money_transfer=western_union`
//! (a `;` list) on the business that offers it. So an ATP service
//! matches:
//!
//! - the OSM feature that already is the service (`same`): an
//!   `amenity=atm` or `amenity=money_transfer` of the same brand, or a
//!   feature whose `money_transfer` names the agent's network, within
//!   [SAME_METERS] for an ATM and [SAME_AGENT_METERS] for an agent;
//! - otherwise its host (`located_in`), found by the host's name or
//!   brand that ATP gives ([ServiceHost]), within [HOST_METERS], or
//!   for an ATM, a bank of the ATM's own brand within [BANK_METERS];
//!   see `pipeline::conflate::located_in`.
//!
//! A service without either gets no row, as a postal partner: there is
//! no stand-alone place to add. The edits put `atm=yes` or
//! `money_transfer=*` on the host; see `pipeline::edits::host_service`.
//! See `docs/notes/2026-11-29-atms-money-transfer.md`,
//! [brawer/osmdiffs#991](https://github.com/brawer/osmdiffs/issues/991)
//! and [brawer/osmdiffs#1046](https://github.com/brawer/osmdiffs/issues/1046).
//!
//! A bitcoin ATM ([Service::BitcoinAtm]) matches `same` an OSM
//! `amenity=atm` with `currency:XBT=yes`, or one of the same brand.
//! Otherwise it is `located_in` the host that ATP names, as a cash
//! ATM, but its host gets no edit, since `atm=yes` on the store would
//! say that one can withdraw cash there. Other cryptocurrency ATMs are
//! left out on import. See `docs/notes/2026-11-30-bitcoin-atms.md` and
//! [brawer/osmdiffs#1083](https://github.com/brawer/osmdiffs/issues/1083).

use super::address::fold_tokens;
use super::post_partner::PartnerHost;
use super::{
    MatchMask, Matcher, OsmCandidate, geo_point_distance, meters_to_chord_angle, parse_wikidata_ids,
};
use crate::places::Place;
use geo::Centroid;
use s2::{cellid::CellID, point::Point, s1::ChordAngle};

/// An OSM ATM of the same brand may be this far away.
pub(crate) const SAME_METERS: f64 = 30.0;

/// An OSM money transfer agent of the same network may be this far
/// away. MoneyGram's positions are often tens of meters off
/// ([alltheplaces#6818](https://github.com/alltheplaces/alltheplaces/issues/6818)):
/// in Berlin, one of the three agents that the POI matcher took before
/// was 60 m from OSM's.
pub(crate) const SAME_AGENT_METERS: f64 = 100.0;

/// The host that ATP names may be this far away, as for postal
/// partners ([super::post_partner::HOST_METERS]).
pub(crate) const HOST_METERS: f64 = super::post_partner::HOST_METERS;

/// A bank of an ATM's own brand may be this far away to be its host.
/// A bank's ATMs are in its lobby or wall, but spiders often place the
/// ATM at the street address, and OSM the bank at its building's
/// center.
pub(crate) const BANK_METERS: f64 = 50.0;

/// A service that OSM maps on its host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Service {
    Atm,
    /// An `amenity=atm` with `currency:XBT=yes`, which sells bitcoin
    /// for cash; see [is_bitcoin_atm].
    BitcoinAtm,
    MoneyTransfer,
}

impl Service {
    /// The `amenity` value of the service as a feature of its own.
    pub(crate) fn amenity(self) -> &'static str {
        match self {
            Service::Atm | Service::BitcoinAtm => "atm",
            Service::MoneyTransfer => "money_transfer",
        }
    }
}

/// Spiders whose `amenity=atm` features aren't ATMs. `takarakuji_jp`
/// lists the shops and booths that sell Japan's national lottery
/// tickets, which OSM tags `shop=lottery`; see
/// [alltheplaces#20893](https://github.com/alltheplaces/alltheplaces/issues/20893).
const NOT_ATM_SPIDERS: &[&str] = &["takarakuji_jp"];

/// Currencies of cryptocurrency ATMs, as in `currency:XBT=yes`. Such
/// an ATM, as 7,938 of the 2026-11-14 run in the US (`bitstop_pr_us_ca`,
/// `coinhub_us`, `bytefederal` and others), takes cash for coins and
/// mostly pays none out, so `atm=yes` on its host would mislead. Those
/// that sell bitcoin are [Service::BitcoinAtm]; the others are left out.
const CRYPTO_CURRENCIES: &[&str] = &["BCH", "DOGE", "ETH", "LTC", "SATS", "USDT", "XBT", "XMR"];

/// Whether `import_atp` leaves out the ATP feature of `spider` with
/// `tags`, although it is `amenity=atm`: a [NOT_ATM_SPIDERS] feature,
/// or a cryptocurrency ATM ([CRYPTO_CURRENCIES]) that doesn't sell
/// bitcoin. We don't match these yet.
pub(crate) fn is_skipped_atm<'a>(
    spider: &str,
    tags: impl Iterator<Item = (&'a str, &'a str)> + Clone,
) -> bool {
    service_of(tags.clone()) == Some(Service::Atm)
        && (NOT_ATM_SPIDERS.contains(&spider) || is_crypto_atm(tags))
}

/// Whether an ATM with `tags` sells bitcoin: `currency:XBT=yes`, as
/// the OSM wiki's [Key:currency:XBT](https://wiki.openstreetmap.org/wiki/Key:currency:XBT)
/// says, not `currency:BTC`.
pub(crate) fn is_bitcoin_atm<'a>(mut tags: impl Iterator<Item = (&'a str, &'a str)>) -> bool {
    tags.any(|(k, v)| k == "currency:XBT" && v == "yes")
}

/// Whether an ATM with `tags` takes or pays out a cryptocurrency.
fn is_crypto_atm<'a>(mut tags: impl Iterator<Item = (&'a str, &'a str)>) -> bool {
    tags.any(|(k, v)| {
        v == "yes"
            && k.strip_prefix("currency:")
                .is_some_and(|c| CRYPTO_CURRENCIES.contains(&c))
    })
}

/// Spiders whose `branch` is the name of the store that hosts the ATM,
/// such as `セブン-イレブン　府中白糸台店` for a Seven Bank ATM or
/// `ファミリーマート東温志津川` for an E-net one. For `moneygram`, the
/// branch is the agent's business name, then ` - ` and its city, cut
/// at 40 characters; see
/// [alltheplaces#20892](https://github.com/alltheplaces/alltheplaces/issues/20892).
const BRANCH_HOST_SPIDERS: &[&str] = &["seven_bank_jp", "enet_jp", "aeon_bank_jp", "moneygram"];

/// The `money_transfer` values for networks whose spider gives no
/// `money_transfer` tag, by `brand:wikidata`. The values are those of
/// the OSM wiki's
/// [Key:money_transfer](https://wiki.openstreetmap.org/wiki/Key:money_transfer).
const MONEY_TRANSFER_VALUES: &[(u64, &str)] = &[(861042, "western_union"), (1944412, "moneygram")];

/// Words that say nothing about which bank or network a service
/// belongs to, for [ServiceBrand].
const GENERIC_BRAND_WORDS: &[&str] = &[
    "ag",
    "and",
    "atm",
    "atms",
    "bank",
    "banco",
    "banque",
    "bitcoin",
    "btc",
    "btm",
    "cash",
    "co",
    "crypto",
    "cryptocurrency",
    "eg",
    "geldautomat",
    "gmbh",
    "inc",
    "ltd",
    "money",
    "of",
    "service",
    "services",
    "the",
    "transfer",
    "worldwide",
];

/// Which service an AllThePlaces feature with `tags` is, if it is one
/// that OSM maps on its host: `amenity=atm` or `amenity=money_transfer`,
/// and nothing else that says what it is. A bank that ATP lists with
/// `atm=yes` is the bank, and the POI matcher takes it. An ATM with
/// `currency:XBT=yes` is a [Service::BitcoinAtm].
pub(crate) fn service_of<'a>(tags: impl Iterator<Item = (&'a str, &'a str)>) -> Option<Service> {
    let mut service = None;
    let mut bitcoin = false;
    let mut mask = MatchMask::default();
    for (k, v) in tags {
        match (k, v) {
            ("amenity", "atm") => service = Some(Service::Atm),
            ("amenity", "money_transfer") => service = Some(Service::MoneyTransfer),
            ("currency:XBT", "yes") => bitcoin = true,
            _ => mask.add_tag(k, v),
        }
    }
    match service.filter(|_| mask.is_empty()) {
        Some(Service::Atm) if bitcoin => Some(Service::BitcoinAtm),
        service => service,
    }
}

/// The OSM `money_transfer` value for an ATP agent with `tags`: its own
/// `money_transfer`, else the [MONEY_TRANSFER_VALUES] value of its
/// `brand:wikidata`.
pub(crate) fn money_transfer_value<'a>(
    tags: impl Iterator<Item = (&'a str, &'a str)> + Clone,
) -> Option<String> {
    let tag = |key: &str| tags.clone().find(|(k, _)| *k == key).map(|(_, v)| v);
    if let Some(value) = tag("money_transfer").map(normalize_money_transfer)
        && !value.is_empty()
        && value != "yes"
    {
        return Some(value);
    }
    let ids: Vec<u64> = tag("brand:wikidata")
        .map(|v| parse_wikidata_ids(v).collect())
        .unwrap_or_default();
    MONEY_TRANSFER_VALUES
        .iter()
        .find(|(id, _)| ids.contains(id))
        .map(|(_, v)| v.to_string())
}

/// A `money_transfer` value as the OSM wiki spells it: lowercase, with
/// `_` between words, so that OSM's `Western Union` is
/// `western_union` and `money_gram` is `moneygram`.
pub(crate) fn normalize_money_transfer(value: &str) -> String {
    let value = fold_tokens(value).join("_");
    match value.as_str() {
        "money_gram" => "moneygram".to_string(),
        _ => value,
    }
}

/// The bank or network of a service: Wikidata IDs and words of its
/// `brand`, `operator`, `network` and `money_transfer`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ServiceBrand {
    ids: Vec<u64>,
    words: Vec<String>,
}

impl ServiceBrand {
    /// The brand of an AllThePlaces service with `tags`.
    pub(crate) fn of_atp<'a>(tags: impl Iterator<Item = (&'a str, &'a str)>) -> ServiceBrand {
        let mut brand = ServiceBrand::default();
        for (k, v) in tags {
            brand.add(k, v);
        }
        brand
    }

    /// The brand of an OSM feature with `tags`, as [ServiceBrand::of_atp],
    /// or by its `name` if that gives nothing, as in an `amenity=atm`
    /// named `Sparkasse`.
    pub(crate) fn of_osm<'a>(
        tags: impl Iterator<Item = (&'a str, &'a str)> + Clone,
    ) -> ServiceBrand {
        let mut brand = ServiceBrand::of_atp(tags.clone());
        if brand.is_unknown()
            && let Some((_, name)) = tags.into_iter().find(|(k, _)| *k == "name")
        {
            brand.words = brand_words(name);
        }
        brand
    }

    fn add(&mut self, key: &str, value: &str) {
        match key {
            "brand" | "operator" | "network" => self.words.extend(brand_words(value)),
            "brand:wikidata" | "operator:wikidata" | "network:wikidata" => {
                self.ids.extend(parse_wikidata_ids(value))
            }
            "money_transfer" => self.words.extend(
                value
                    .split(';')
                    .flat_map(|v| brand_words(&normalize_money_transfer(v).replace('_', " "))),
            ),
            _ => {}
        }
    }

    fn is_unknown(&self) -> bool {
        self.ids.is_empty() && self.words.is_empty()
    }

    /// Whether the two may be of the same bank or network: they share
    /// a Wikidata ID or a word, or have nothing to compare.
    pub(crate) fn agrees(&self, other: &ServiceBrand) -> bool {
        let comparable = (!self.ids.is_empty() && !other.ids.is_empty())
            || (!self.words.is_empty() && !other.words.is_empty());
        !comparable || self.shares(other)
    }

    /// Whether the two share a Wikidata ID or a word.
    pub(crate) fn shares(&self, other: &ServiceBrand) -> bool {
        self.ids.iter().any(|id| other.ids.contains(id))
            || self.words.iter().any(|w| other.words.contains(w))
    }

    /// Whether `name` has one of the brand's words, as in the
    /// `MoneyGram` that the `moneygram` spider gives as every agent's
    /// name.
    fn in_name(&self, name: &str) -> bool {
        brand_words(name).iter().any(|w| self.words.contains(w))
    }
}

/// The words of a brand: folded, of at least three letters, and not in
/// [GENERIC_BRAND_WORDS]. `Deutsche Bank` gives `deutsche`.
fn brand_words(value: &str) -> Vec<String> {
    fold_tokens(value)
        .into_iter()
        .filter(|w| w.chars().count() >= 3 && !GENERIC_BRAND_WORDS.contains(&w.as_str()))
        .collect()
}

/// How to recognize the host of an ATP service in OSM: a feature whose
/// `brand:wikidata` is ATP's `located_in:wikidata`, or that is the
/// host by the name that ATP gives ([PartnerHost]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ServiceHost {
    ids: Vec<u64>,
    name: Option<PartnerHost>,
    /// The host's name, folded and without spaces, for a name in a
    /// script that doesn't put spaces between words; see
    /// [ServiceHost::agrees].
    unspaced: Option<String>,
    /// The same name as a [branch_key], to compare with OSM's `branch`.
    unspaced_key: String,
}

impl ServiceHost {
    /// The host of an ATP service of `spider` with `tags`, if ATP
    /// names it: `located_in:wikidata` or `located_in`; else for a
    /// money transfer agent, its `name`, unless that is the network's
    /// own, such as `MoneyGram`; else for a [BRANCH_HOST_SPIDERS]
    /// spider, its `branch`. An ATM's `name` is the bank's, such as
    /// `Deutsche Bank Geldautomat`, never the host's.
    pub(crate) fn of_atp<'a>(
        spider: &str,
        service: Service,
        tags: impl Iterator<Item = (&'a str, &'a str)> + Clone,
    ) -> Option<ServiceHost> {
        let tag = |key: &str| {
            tags.clone()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.trim())
                .filter(|v| !v.is_empty())
        };
        let brand = ServiceBrand::of_atp(tags.clone());
        let ids: Vec<u64> = tag("located_in:wikidata")
            .map(|v| parse_wikidata_ids(v).collect())
            .unwrap_or_default();
        let name = tag("located_in")
            .map(str::to_string)
            .or_else(|| {
                tag("name")
                    .filter(|_| service == Service::MoneyTransfer)
                    .filter(|n| !brand.in_name(n))
                    .map(str::to_string)
            })
            .or_else(|| {
                tag("branch")
                    .filter(|_| BRANCH_HOST_SPIDERS.contains(&spider))
                    .and_then(|b| branch_host_name(spider, b))
                    .filter(|n| !brand.in_name(n))
            });
        let host = name
            .as_deref()
            .and_then(|n| PartnerHost::named(n, tags.clone()));
        let unspaced_name = name.as_deref().filter(|n| is_unspaced_script(n));
        let unspaced = unspaced_name.map(|n| fold_tokens(n).concat());
        let unspaced_key = unspaced_name.map(branch_key).unwrap_or_default();
        if ids.is_empty() && host.is_none() && unspaced.is_none() {
            return None;
        }
        Some(ServiceHost {
            ids,
            name: host,
            unspaced,
            unspaced_key,
        })
    }

    /// Whether the OSM feature with `tags` is the host: its
    /// `brand:wikidata` is ATP's `located_in:wikidata`, or it is the
    /// host by name ([PartnerHost::agrees]). In Japanese and Thai, where
    /// a store's name follows its brand without a space, as in
    /// `ファミリーマート東温志津川`, it is enough that the OSM `brand`
    /// or `name` starts the host's name, as `マックスバリュ大村諏訪` does
    /// `マックスバリュ大村諏訪店`. If OSM also has a `branch`, it must be
    /// in the host's name, or the rest of the name in it: in Japan, a
    /// Seven Bank ATM of `セブン-イレブン 川崎稲田堤店` was in the
    /// `京王稲田堤駅南口店` nearby, and 814 of the 12,629 hosts with a
    /// `branch` didn't agree, about half of them only in spelling.
    pub(crate) fn agrees<'a>(
        &self,
        tags: impl Iterator<Item = (&'a str, &'a str)> + Clone,
    ) -> bool {
        if tags
            .clone()
            .filter(|(k, _)| *k == "brand:wikidata")
            .flat_map(|(_, v)| parse_wikidata_ids(v))
            .any(|id| self.ids.contains(&id))
        {
            return true;
        }
        if self.unspaced.is_some() && !self.branch_agrees(tags.clone()) {
            return false;
        }
        if self.name.as_ref().is_some_and(|h| h.agrees(tags.clone())) {
            return true;
        }
        let Some(unspaced) = &self.unspaced else {
            return false;
        };
        tags.filter(|(k, _)| *k == "brand" || *k == "name")
            .any(|(_, v)| {
                let brand = fold_tokens(v).concat();
                brand.chars().count() >= 3 && unspaced.starts_with(&brand)
            })
    }

    /// Whether OSM's `branch`, if any, is in the host's name, or the
    /// rest of the name after OSM's `brand` or `name` is in it.
    fn branch_agrees<'a>(&self, tags: impl Iterator<Item = (&'a str, &'a str)> + Clone) -> bool {
        let Some(branch) = tags
            .clone()
            .find(|(k, _)| *k == "branch")
            .map(|(_, v)| branch_key(v))
            .filter(|b| b.chars().count() >= 2)
        else {
            return true;
        };
        let host = &self.unspaced_key;
        host.contains(branch.as_str())
            || tags
                .filter(|(k, _)| *k == "brand" || *k == "name")
                .any(|(_, v)| {
                    host.strip_prefix(branch_key(v).as_str())
                        .is_some_and(|rest| !rest.is_empty() && branch.contains(rest))
                })
    }
}

/// The host's name in the `branch` of a [BRANCH_HOST_SPIDERS] spider:
/// for `moneygram`, the part before ` - `, since the branch is
/// `FORTUNA-LEBENSMITTEL - WEIMAR`; for `aeon_bank_jp`, the part after
/// the last `<br>`, as in `イオン銀行 イオンのほけん相談<br>イオンモール津田沼店`
/// ([alltheplaces#20894](https://github.com/alltheplaces/alltheplaces/issues/20894)).
fn branch_host_name(spider: &str, branch: &str) -> Option<String> {
    let name = match spider {
        "moneygram" => branch.split(" - ").next().unwrap_or(branch),
        _ => branch.rsplit("<br>").next().unwrap_or(branch),
    }
    .trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// `name` in a form to compare a store's branch by: NFKC, so that `５`
/// is `5`, only letters and digits, with the kanji digits as digits
/// and `ヶ` as `ケ`, as in `古川福浦一丁目店` and `松戸栗ケ沢店`, and
/// without a final `店` (store).
fn branch_key(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let mut key: String = name
        .nfkc()
        .filter(|c| c.is_alphanumeric())
        .map(|c| match c {
            '〇' => '0',
            '一' => '1',
            '二' => '2',
            '三' => '3',
            '四' => '4',
            '五' => '5',
            '六' => '6',
            '七' => '7',
            '八' => '8',
            '九' => '9',
            'ヶ' | 'ヵ' => 'ケ',
            c => c,
        })
        .collect();
    if key.ends_with('店') {
        key.pop();
    }
    key
}

/// Whether `name` is written in a script that doesn't put spaces
/// between words: Japanese, Chinese or Thai.
fn is_unspaced_script(name: &str) -> bool {
    name.chars().any(|c| {
        matches!(c as u32,
            0x0E00..=0x0E7F      // Thai
            | 0x3040..=0x30FF    // Hiragana, Katakana
            | 0x3400..=0x9FFF    // CJK
            | 0xFF66..=0xFF9F) // Halfwidth Katakana
    })
}

/// Matches an ATP service with the OSM feature that already is the
/// service; see the module documentation.
pub struct ServiceMatcher {
    service: Service,
    center: Point,
    brand: ServiceBrand,
    /// For a money transfer agent, the `money_transfer` value of its
    /// network.
    value: Option<String>,
}

impl ServiceMatcher {
    pub fn for_place(place: &Place) -> Option<ServiceMatcher> {
        let tags = || place.tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));
        let service = service_of(tags())?;
        if service == Service::Atm && NOT_ATM_SPIDERS.contains(&place.spider.as_str()) {
            return None;
        }
        Some(ServiceMatcher {
            service,
            center: s2::cell::Cell::from(CellID(place.s2_cell_id)).center(),
            brand: ServiceBrand::of_atp(tags()),
            value: (service == Service::MoneyTransfer)
                .then(|| money_transfer_value(tags()))
                .flatten(),
        })
    }

    /// How far the OSM service may be: [SAME_METERS] for an ATM,
    /// [SAME_AGENT_METERS] for an agent.
    fn meters(&self) -> f64 {
        match self.service {
            Service::Atm | Service::BitcoinAtm => SAME_METERS,
            Service::MoneyTransfer => SAME_AGENT_METERS,
        }
    }

    /// Whether the OSM feature with `tags` is the service itself: an
    /// `amenity=atm` or `amenity=money_transfer`, or for an agent, a
    /// feature whose `money_transfer` names the agent's network. A
    /// cryptocurrency ATM isn't a cash ATM, and a bitcoin ATM is an OSM
    /// ATM with `currency:XBT=yes`, or one of the same brand, as an
    /// OSM `Coinhub` ATM without currency tags.
    fn is_service<'a>(&self, tags: impl Iterator<Item = (&'a str, &'a str)> + Clone) -> bool {
        match self.service {
            Service::Atm if is_crypto_atm(tags.clone()) => return false,
            Service::BitcoinAtm
                if !is_bitcoin_atm(tags.clone())
                    && !self.brand.shares(&ServiceBrand::of_osm(tags.clone())) =>
            {
                return false;
            }
            _ => {}
        }
        tags.clone()
            .any(|(k, v)| k == "amenity" && v == self.service.amenity())
            || self.value.as_ref().is_some_and(|value| {
                tags.filter(|(k, _)| *k == "money_transfer")
                    .flat_map(|(_, v)| v.split(';'))
                    .any(|v| normalize_money_transfer(v) == *value)
            })
    }
}

impl Matcher for ServiceMatcher {
    /// From 0.0 to 1.0 for an OSM service of the same brand within
    /// [ServiceMatcher::meters], falling with the distance.
    fn score_osm_candidate(&self, candidate: &OsmCandidate) -> f64 {
        if !self.is_service(candidate.tags())
            || !self.brand.agrees(&ServiceBrand::of_osm(candidate.tags()))
        {
            return 0.0;
        }
        let Some(centroid) = candidate.geometry().ok().and_then(|g| g.centroid()) else {
            return 0.0;
        };
        let d = geo_point_distance(&self.center, &centroid);
        let max = self.meters();
        if d > max {
            return 0.0;
        }
        (max - d) / max
    }

    fn rule(&self, _candidate: &OsmCandidate) -> &'static str {
        self.service.amenity()
    }

    /// An ATM says nothing about which OSM ATMs are gone: OSM maps
    /// many as `atm=yes` on their host. An agent counts as it did
    /// under the POI matcher before.
    fn counts_for_coverage(&self) -> bool {
        self.service == Service::MoneyTransfer
    }

    /// A service without a host in OSM isn't a place to add.
    fn reports_missing(&self) -> bool {
        false
    }

    fn reports_located_in(&self) -> bool {
        true
    }

    /// Two ATMs or agents of one spider are two machines or counters.
    fn is_exclusive(&self) -> bool {
        true
    }

    fn max_distance(&self) -> Option<ChordAngle> {
        Some(meters_to_chord_angle(self.meters()))
    }

    /// An OSM ATM is street furniture; a feature with `money_transfer`
    /// may be of any kind.
    fn query_mask(&self) -> Option<MatchMask> {
        Some(match self.service {
            Service::Atm | Service::BitcoinAtm => MatchMask::STREET_FURNITURE,
            Service::MoneyTransfer => MatchMask(u16::MAX),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::{Feature, StringPool};
    use crate::utils::UtcTimestamp;
    use tempfile::TempDir;

    const LAT: f64 = 35.67;
    const LON: f64 = 139.47;

    fn place(spider: &str, tags: &[(&str, &str)]) -> Place {
        let mut mask = MatchMask::default();
        for (k, v) in tags {
            mask.add_tag(k, v);
        }
        let coord = geo::Coord { x: LON, y: LAT };
        Place::new(
            &coord,
            String::from(spider),
            mask,
            tags.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            &geo::Geometry::from(geo::Point::from(coord)),
            UtcTimestamp(time::UtcDateTime::from_unix_timestamp(1_770_000_000).unwrap()),
        )
        .expect("valid place")
    }

    /// The score of an ATP service of `spider` with `atp` tags against
    /// an OSM feature with `osm` tags `meters` north of it.
    fn score(spider: &str, atp: &[(&str, &str)], osm: &[(&str, &str)], meters: f64) -> f64 {
        let matcher = ServiceMatcher::for_place(&place(spider, atp)).expect("a service");
        let dir = TempDir::new().expect("tempdir");
        let pool = StringPool::create(
            osm.iter().flat_map(|(k, v)| [k.to_string(), v.to_string()]),
            dir.path(),
            &dir.path().join("strings"),
        )
        .expect("StringPool::create");
        let lat = LAT + meters / 6_371_000.0 * 180.0 / std::f64::consts::PI;
        let mut geometry_wkb = Vec::new();
        wkb::writer::write_point(
            &mut geometry_wkb,
            &geo::Point::new(LON, lat),
            &wkb::writer::WriteOptions {
                endianness: wkb::Endianness::LittleEndian,
            },
        )
        .expect("wkb");
        let feature = Feature {
            id: 1,
            tags: osm
                .iter()
                .flat_map(|(k, v)| {
                    [
                        pool.lookup(k).unwrap() as u32,
                        pool.lookup(v).unwrap() as u32,
                    ]
                })
                .collect(),
            geometry_wkb,
            ..Default::default()
        };
        matcher.score_osm_candidate(&OsmCandidate {
            feature: &feature,
            strings: &pool,
        })
    }

    const SEVEN_BANK: &[(&str, &str)] = &[
        ("amenity", "atm"),
        ("brand", "セブン銀行"),
        ("brand:wikidata", "Q7457182"),
        ("name", "セブン銀行"),
        ("branch", "セブン-イレブン\u{3000}府中白糸台店"),
    ];

    const ENET: &[(&str, &str)] = &[
        ("amenity", "atm"),
        ("brand", "イーネット"),
        ("brand:wikidata", "Q135317450"),
        ("name", "イーネット"),
        ("branch", "ファミリーマート東温志津川"),
    ];

    const WESTERN_UNION: &[(&str, &str)] = &[
        ("amenity", "money_transfer"),
        ("money_transfer", "western_union"),
        ("brand", "Western Union"),
        ("brand:wikidata", "Q861042"),
        ("name", "WALGREENS #5024"),
        ("addr:street_address", "2415 Sw 75th St"),
    ];

    const MONEYGRAM: &[(&str, &str)] = &[
        ("amenity", "money_transfer"),
        ("brand", "MoneyGram"),
        ("brand:wikidata", "Q1944412"),
        ("name", "MoneyGram"),
        ("branch", "FORTUNA-LEBENSMITTEL - WEIMAR"),
    ];

    fn host(spider: &str, tags: &[(&str, &str)]) -> Option<ServiceHost> {
        let service = service_of(tags.iter().copied())?;
        ServiceHost::of_atp(spider, service, tags.iter().copied())
    }

    #[test]
    fn test_service_of() {
        assert_eq!(service_of(SEVEN_BANK.iter().copied()), Some(Service::Atm));
        assert_eq!(
            service_of(WESTERN_UNION.iter().copied()),
            Some(Service::MoneyTransfer)
        );
        // A bank with an ATM is the bank.
        assert_eq!(
            service_of([("amenity", "bank"), ("atm", "yes")].into_iter()),
            None
        );
        assert_eq!(
            service_of([("amenity", "atm"), ("shop", "convenience")].into_iter()),
            None
        );
        // Without a mask, `import_atp` would drop the ATM.
        assert!(!place("seven_bank_jp", SEVEN_BANK).mask.is_empty());
        // Lottery sellers aren't ATMs.
        let lottery = [("amenity", "atm"), ("name", "宮交シティチャンスセンター")];
        assert!(ServiceMatcher::for_place(&place("takarakuji_jp", &lottery)).is_none());
    }

    #[test]
    fn test_money_transfer_value() {
        let value = |t: &[(&str, &str)]| money_transfer_value(t.iter().copied());
        assert_eq!(value(WESTERN_UNION).as_deref(), Some("western_union"));
        assert_eq!(value(MONEYGRAM).as_deref(), Some("moneygram"));
        assert_eq!(value(&[("amenity", "money_transfer")]), None);
        assert_eq!(normalize_money_transfer("Western Union"), "western_union");
        assert_eq!(normalize_money_transfer("money_gram"), "moneygram");
    }

    #[test]
    fn test_same_atm() {
        let osm = [
            ("amenity", "atm"),
            ("brand", "セブン銀行"),
            ("brand:wikidata", "Q7457182"),
        ];
        assert!(score("seven_bank_jp", SEVEN_BANK, &osm, 5.0) > 0.5);
        assert_eq!(score("seven_bank_jp", SEVEN_BANK, &osm, 40.0), 0.0);
        // An ATM of another bank.
        let other = [
            ("amenity", "atm"),
            ("operator", "ゆうちょ銀行"),
            ("operator:wikidata", "Q11590185"),
        ];
        assert_eq!(score("seven_bank_jp", SEVEN_BANK, &other, 5.0), 0.0);
        // OSM's ATM gives its bank by name only.
        let sparkasse = [
            ("amenity", "atm"),
            ("brand", "Sparkasse"),
            ("brand:wikidata", "Q13601825"),
        ];
        let named = [("amenity", "atm"), ("name", "Berliner Sparkasse")];
        assert!(score("sparkasse_de", &sparkasse, &named, 10.0) > 0.0);
        // The store isn't the ATM.
        let store = [("shop", "convenience"), ("brand", "セブン-イレブン")];
        assert_eq!(score("seven_bank_jp", SEVEN_BANK, &store, 5.0), 0.0);
        // Nor is a bitcoin ATM without a brand.
        let crypto = [("amenity", "atm"), ("currency:XBT", "yes")];
        assert_eq!(score("sparkasse_de", &sparkasse, &crypto, 5.0), 0.0);
        assert!(score("sparkasse_de", &sparkasse, &[("amenity", "atm")], 5.0) > 0.0);
    }

    #[test]
    fn test_is_skipped_atm() {
        let skipped =
            |spider: &str, tags: &[(&str, &str)]| is_skipped_atm(spider, tags.iter().copied());
        assert!(!skipped("seven_bank_jp", SEVEN_BANK));
        assert!(skipped("takarakuji_jp", &[("amenity", "atm")]));
        let coinhub = [
            ("amenity", "atm"),
            ("currency:XBT", "yes"),
            ("currency:USD", "yes"),
            ("cash_out", "no"),
            ("brand", "Coinhub"),
        ];
        // Bitcoin ATMs are matched; other cryptocurrency ATMs aren't.
        assert!(!skipped("coinhub_us", &coinhub));
        let ether = [("amenity", "atm"), ("currency:ETH", "yes")];
        assert!(skipped("x", &ether));
        assert!(!skipped(
            "citi",
            &[("amenity", "atm"), ("currency:USD", "yes")]
        ));
        // Only ATMs.
        assert!(!skipped("takarakuji_jp", &[("shop", "lottery")]));
        assert!(!skipped("western_union", WESTERN_UNION));
    }

    const COINHUB: &[(&str, &str)] = &[
        ("amenity", "atm"),
        ("currency:XBT", "yes"),
        ("currency:USD", "yes"),
        ("cash_in", "yes"),
        ("cash_out", "no"),
        ("brand", "Coinhub"),
        ("brand:wikidata", "Q126195855"),
        ("located_in", "Mark's Liquor"),
    ];

    #[test]
    fn test_bitcoin_atm() {
        assert_eq!(
            service_of(COINHUB.iter().copied()),
            Some(Service::BitcoinAtm)
        );
        assert!(!place("coinhub_us", COINHUB).mask.is_empty());
        // In its host, as a cash ATM; see
        // `pipeline::edits::host_service` for why the host gets no edit.
        let store = [("shop", "alcohol"), ("name", "Mark's Liquor")];
        assert!(
            host("coinhub_us", COINHUB)
                .expect("a host")
                .agrees(store.iter().copied())
        );
        // An OSM bitcoin ATM without a brand, or of the same brand.
        let osm = [("amenity", "atm"), ("currency:XBT", "yes")];
        assert!(score("coinhub_us", COINHUB, &osm, 5.0) > 0.5);
        assert_eq!(score("coinhub_us", COINHUB, &osm, 40.0), 0.0);
        let named = [("amenity", "atm"), ("name", "Coinhub Bitcoin ATM")];
        assert!(score("coinhub_us", COINHUB, &named, 5.0) > 0.0);
        // Not another brand's, nor a cash ATM, nor the store.
        let other = [
            ("amenity", "atm"),
            ("currency:XBT", "yes"),
            ("brand", "Bitcoin Depot"),
        ];
        assert_eq!(score("coinhub_us", COINHUB, &other, 5.0), 0.0);
        let cash = [("amenity", "atm"), ("operator", "Santander")];
        assert_eq!(score("coinhub_us", COINHUB, &cash, 5.0), 0.0);
        assert_eq!(
            score("coinhub_us", COINHUB, &[("amenity", "atm")], 5.0),
            0.0
        );
        assert_eq!(score("coinhub_us", COINHUB, &store, 5.0), 0.0);
        // `bitcoin` names no brand.
        let athena = [
            ("amenity", "atm"),
            ("currency:XBT", "yes"),
            ("brand", "Athena Bitcoin"),
        ];
        let athena_osm = [
            ("amenity", "atm"),
            ("currency:XBT", "yes"),
            ("name", "Bitcoin ATM"),
        ];
        assert!(score("athena", &athena, &athena_osm, 5.0) > 0.0);
        assert_eq!(score("athena", &athena, &other, 5.0), 0.0);
    }

    #[test]
    fn test_same_money_transfer() {
        let agent = [("amenity", "money_transfer"), ("brand", "Western Union")];
        assert!(score("western_union", WESTERN_UNION, &agent, 10.0) > 0.0);
        let moneygram = [("amenity", "money_transfer"), ("brand", "MoneyGram")];
        assert_eq!(score("western_union", WESTERN_UNION, &moneygram, 10.0), 0.0);
        // A store that OSM already tags with the network.
        let store = [
            ("shop", "chemist"),
            ("name", "Walgreens"),
            ("money_transfer", "moneygram;Western Union"),
        ];
        assert!(score("western_union", WESTERN_UNION, &store, 10.0) > 0.0);
        let other = [("shop", "chemist"), ("money_transfer", "moneygram")];
        assert_eq!(score("western_union", WESTERN_UNION, &other, 10.0), 0.0);
    }

    #[test]
    fn test_host() {
        // By the branch, in a script without spaces.
        let h = host("seven_bank_jp", SEVEN_BANK).expect("a host");
        assert!(
            h.agrees(
                [
                    ("shop", "convenience"),
                    ("brand", "セブン-イレブン"),
                    ("name", "セブン-イレブン 府中白糸台店")
                ]
                .into_iter()
            )
        );
        // OSM's branch must agree, but may be spelled differently.
        let osm = |branch: &'static str| {
            [
                ("shop", "convenience"),
                ("brand", "セブン-イレブン"),
                ("name", "セブン-イレブン"),
                ("branch", branch),
            ]
        };
        assert!(h.agrees(osm("府中白糸台店").into_iter()));
        assert!(h.agrees(osm("府中白糸台").into_iter()));
        assert!(!h.agrees(osm("府中駅前店").into_iter()));
        let seven = [
            ("amenity", "atm"),
            ("brand", "セブン銀行"),
            ("branch", "セブン-イレブン\u{3000}古川福浦１丁目店"),
        ];
        let h = host("seven_bank_jp", &seven).expect("a host");
        assert!(h.agrees(osm("古川福浦一丁目店").into_iter()));
        assert!(!h.agrees(osm("古川福浦二丁目店").into_iter()));
        let h = host("enet_jp", ENET).expect("a host");
        assert!(h.agrees([("shop", "convenience"), ("brand", "ファミリーマート")].into_iter()));
        assert!(!h.agrees([("shop", "convenience"), ("brand", "ローソン")].into_iter()));
        // Another spider's branch isn't a host.
        assert_eq!(host("mizuho_bank_jp", ENET), None);
        // Aeon Bank's branch has a counter in front of the store.
        let aeon = [
            ("amenity", "atm"),
            ("brand", "イオン銀行"),
            (
                "branch",
                "イオン銀行 イオンのほけん相談<br>マックスバリュ大村諏訪店",
            ),
        ];
        let h = host("aeon_bank_jp", &aeon).expect("a host");
        assert!(
            h.agrees([("shop", "supermarket"), ("name", "マックスバリュ大村諏訪")].into_iter())
        );

        // By `located_in:wikidata`, whatever OSM's name.
        let allpoint = [
            ("amenity", "atm"),
            ("network", "Allpoint"),
            ("located_in", "Walgreens"),
            ("located_in:wikidata", "Q1591889"),
        ];
        let h = host("allpoint", &allpoint).expect("a host");
        assert!(h.agrees([("shop", "chemist"), ("brand:wikidata", "Q1591889")].into_iter()));
        assert!(h.agrees([("shop", "chemist"), ("name", "Walgreens")].into_iter()));
        assert!(!h.agrees([("shop", "chemist"), ("name", "CVS Pharmacy")].into_iter()));

        // An agent's name, with its store number.
        let h = host("western_union", WESTERN_UNION).expect("a host");
        assert!(h.agrees([("shop", "chemist"), ("name", "Walgreens")].into_iter()));
        // MoneyGram names every agent `MoneyGram`; the branch has the
        // business and its city.
        let h = host("moneygram", MONEYGRAM).expect("a host");
        assert!(h.agrees([("shop", "convenience"), ("name", "Fortuna Lebensmittel")].into_iter()));
        assert!(!h.agrees([("shop", "convenience"), ("name", "Weimar")].into_iter()));
        let own = [
            ("amenity", "money_transfer"),
            ("brand", "MoneyGram"),
            ("name", "MoneyGram"),
        ];
        assert_eq!(host("moneygram", &own), None);
        // An ATM's name is the bank's, never its host's.
        let atm = [
            ("amenity", "atm"),
            ("brand", "Deutsche Bank"),
            ("name", "Deutsche Bank Geldautomat"),
        ];
        assert_eq!(host("deutsche_bank_de", &atm), None);
    }

    #[test]
    fn test_brand() {
        let atp = ServiceBrand::of_atp(
            [
                ("brand", "Volksbank Raiffeisenbank"),
                ("brand:wikidata", "Q1361800"),
            ]
            .into_iter(),
        );
        let osm =
            ServiceBrand::of_osm([("amenity", "bank"), ("name", "Berliner Volksbank")].into_iter());
        assert!(atp.shares(&osm));
        let unknown = ServiceBrand::of_osm([("amenity", "bank")].into_iter());
        assert!(atp.agrees(&unknown));
        assert!(!atp.shares(&unknown));
        let other =
            ServiceBrand::of_osm([("amenity", "bank"), ("brand", "Deutsche Bank")].into_iter());
        assert!(!atp.agrees(&other));
    }
}
