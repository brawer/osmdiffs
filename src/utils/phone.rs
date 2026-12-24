//! Phone numbers, parsed and checked by the `phonenumber` crate, with a
//! metadata database for each thread
//! ([brawer/osmdiffs#1334](https://github.com/brawer/osmdiffs/issues/1334)).
//!
//! The crate's own functions, such as `phonenumber::parse`, share one
//! database. Its regular expressions sit in one cache of 100 entries,
//! behind one `Mutex` that every match holds, from compiling to the end
//! of the match. The metadata has some 2300 patterns, so numbers from
//! many countries keep evicting each other's patterns, and each miss
//! compiles a pattern while the other threads wait. On 2.68 million
//! phone numbers of the AllThePlaces run of 2026-12-12, in random
//! order as `make_edits` meets them, parsing and validating took
//! 820 µs a number on 4 threads, slower than on one.
//!
//! Here each thread has its own database, whose cache holds every
//! pattern, so a thread compiles each pattern once and never waits for
//! another. On the same numbers, that took 3.8 µs a number on 4
//! threads. A thread's compiled patterns and their match caches take
//! up to 300 MB once it has seen numbers from all countries, so
//! [release] frees them at the end of each pipeline step.

use phonenumber::country::Id;
use phonenumber::metadata::Database;
use phonenumber::{Mode, PhoneNumber};
use std::cell::RefCell;

/// The metadata that the `phonenumber` crate embeds, found by
/// `build.rs` in the crate's source.
const METADATA: &str = include_str!(env!("PHONENUMBER_METADATA"));

/// How many regular expressions a thread keeps compiled. More than the
/// patterns in [METADATA], so none is compiled twice; a test checks.
const REGEX_CACHE_CAPACITY: usize = 4096;

thread_local! {
    /// This thread's database, made on first use.
    static DATABASE: RefCell<Option<Database>> = const { RefCell::new(None) };
}

/// Runs `f` with this thread's database.
fn with_database<T>(f: impl FnOnce(&Database) -> T) -> T {
    DATABASE.with(|db| {
        let mut db = db.borrow_mut();
        let db = db.get_or_insert_with(|| {
            let db = Database::parse(METADATA).expect("phonenumber metadata should load");
            db.cache()
                .lock()
                .expect("a new regex cache cannot be poisoned")
                .set_capacity(REGEX_CACHE_CAPACITY);
            db
        });
        f(db)
    })
}

/// `part` as a valid phone number, formatted in `mode`, such as
/// `+41441234567` in [Mode::E164] for `044 123 45 67` in [Id::CH]. A
/// number without a country code needs `country`. `None` if `part`
/// doesn't parse, or isn't a valid number.
pub(crate) fn format_valid(country: Option<Id>, part: &str, mode: Mode) -> Option<String> {
    with_database(|db| {
        let number: PhoneNumber = phonenumber::parse_with(db, country, part).ok()?;
        phonenumber::is_valid_with(db, &number)
            .then(|| number.format_with(db).mode(mode).to_string())
    })
}

/// Whether `part` is a valid phone number; see [format_valid].
pub(crate) fn is_valid(country: Option<Id>, part: &str) -> bool {
    with_database(|db| {
        phonenumber::parse_with(db, country, part)
            .is_ok_and(|number| phonenumber::is_valid_with(db, &number))
    })
}

/// Frees the databases of the calling thread and of every thread in
/// rayon's global pool, with their compiled patterns. The next number
/// makes them anew, which takes some 20 ms a thread.
pub(crate) fn release() {
    let clear = || DATABASE.with(|db| db.borrow_mut().take());
    clear();
    rayon::broadcast(|_| {
        clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_valid_numbers() {
        let ch = Some(Id::CH);
        assert_eq!(
            format_valid(ch, "044 123 45 67", Mode::E164).as_deref(),
            Some("+41441234567")
        );
        assert_eq!(
            format_valid(None, "+41441234567", Mode::International).as_deref(),
            Some("+41 44 123 45 67")
        );
        assert_eq!(format_valid(None, "044 123 45 67", Mode::E164), None);
        assert_eq!(format_valid(None, "1800 PARKING", Mode::E164), None);
        assert!(is_valid(None, "+49 30 45081234"));
        assert!(!is_valid(None, "0800 FLOWERS"));
    }

    /// Our database answers as the crate's own.
    #[test]
    fn same_as_the_crate() {
        let numbers = [
            (None, "+41 44 123 45 67"),
            (None, "+1 617-555-0123"),
            (None, "+1 (617) 253-1000"),
            (None, "+44 20 7946 0958"),
            (None, "+81 3-1234-5678"),
            (None, "+971 02 6120860"),
            (Some(Id::DE), "030 4508 1234"),
            (Some(Id::JP), "03-1234-5678"),
            (None, "0800 FLOWERS"),
        ];
        for (country, part) in numbers {
            let theirs = phonenumber::parse(country, part)
                .ok()
                .filter(phonenumber::is_valid)
                .map(|n| n.format().mode(Mode::International).to_string());
            assert_eq!(
                format_valid(country, part, Mode::International),
                theirs,
                "{part}"
            );
        }
    }

    /// The cache holds every pattern of the metadata, so no thread
    /// compiles one twice. Counts each place where the metadata gives
    /// a pattern, some of which repeat.
    #[test]
    fn cache_holds_every_pattern() {
        let patterns = METADATA.matches("Pattern>").count() / 2
            + [
                "<leadingDigits>",
                " pattern=\"",
                " leadingDigits=\"",
                " internationalPrefix=\"",
                " nationalPrefixForParsing=\"",
            ]
            .iter()
            .map(|p| METADATA.matches(p).count())
            .sum::<usize>();
        assert!(patterns > 3000, "{patterns} patterns");
        assert!(REGEX_CACHE_CAPACITY > patterns, "{patterns} patterns");
    }

    #[test]
    fn release_frees_and_remakes() {
        assert!(is_valid(None, "+41 44 123 45 67"));
        release();
        assert!(DATABASE.with(|db| db.borrow().is_none()));
        assert!(is_valid(None, "+41 44 123 45 67"));
    }
}
