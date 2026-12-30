//! The name of the store or other place that some spiders write in
//! front of the street, when a business is inside it: `Staples, 89
//! Union St` or `Ross Dress for Less, 3719 116th St NE`, as
//! `amazon_locker_us` writes the lockers that it doesn't give a
//! `located_in` for. See "Hosts before the street" in
//! `docs/notes/2026-12-11-address-formats.md` and
//! [brawer/osmdiffs#1274](https://github.com/brawer/osmdiffs/issues/1274).

use super::floor::{floors, named_floors};
use super::pobox::post_boxes;
use super::unit::{buildings, units};

/// The name of a host in front of the street of `line`, as a slice of
/// it: its first comma part, if the next part starts with a house
/// number. The name must have a letter, must not start with a digit or
/// `#`, and must not be a unit, a building, a floor or a post office
/// box, as in `Unit 5, 1140 Richmond Ave` or `Bldg B, 6702 Golden West
/// Ave`. Only for lines in the US and Canada, where house numbers come
/// first; elsewhere, the first part is often the street itself.
pub(crate) fn host_before_street(line: &str) -> Option<&str> {
    let (head, tail) = line.split_once(',')?;
    let head = head.trim();
    let tail = tail.trim_start();
    if !starts_with_house_number(tail) {
        return None;
    }
    // `100, 2929 Barnet Highway` is a unit, `#2, 1140 Richmond Ave` too.
    if head.is_empty()
        || head.starts_with(|c: char| c.is_ascii_digit() || c == '#')
        || !head.chars().any(char::is_alphabetic)
    {
        return None;
    }
    if !units(head, &[]).is_empty()
        || !buildings(head, &[], &[]).is_empty()
        || !floors(head, &[]).is_empty()
        || !named_floors(head, &[]).is_empty()
        || !post_boxes(head, || "US".to_string()).is_empty()
    {
        return None;
    }
    Some(head)
}

/// Whether `part` starts with a house number and goes on with a word:
/// `89 Union St`, `12B Main St`, `6-1440 Bank St`; not `1650'S/O
/// C/L ARROW RT.`, as a city's street lamps give a distance.
fn starts_with_house_number(part: &str) -> bool {
    let Some((number, rest)) = part.split_once(char::is_whitespace) else {
        return false;
    };
    let plain = |n: &str| {
        let digits = n.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        !digits.is_empty()
            && n.len() - digits.len() <= 1
            && digits.bytes().all(|b| b.is_ascii_digit())
    };
    let number_ok = match number.split_once('-') {
        Some((a, b)) => plain(a) && plain(b),
        None => plain(number),
    };
    number_ok && rest.trim_start().starts_with(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        for (line, host) in [
            ("Staples, 89 Union St", "Staples"),
            (
                "Ross Dress for Less, 3719 116th St NE",
                "Ross Dress for Less",
            ),
            ("Cumberland Farms 202, 798 CAREW ST", "Cumberland Farms 202"),
            ("  Alderwood Plaza ,3000 184th St SW", "Alderwood Plaza"),
            ("Pay2Day, 6-1440 Bank St", "Pay2Day"),
            (
                "Sevenoaks Shopping Centre, 32900 S Fraser Way, Suite 309",
                "Sevenoaks Shopping Centre",
            ),
        ] {
            assert_eq!(host_before_street(line), Some(host), "{line}");
        }
    }

    #[test]
    fn not_hosts() {
        for line in [
            "89 Union St",
            "89 Union St, Springfield",
            "618 N MAIN ST, 618 N Main St",
            "6905, RUE SHERBROOKE OUEST",
            "#2, 1140 Richmond Ave",
            "202, 2960 Dunmore Road SE",
            "Unit 5, 1140 Richmond Ave",
            "Suite 100, 123 Main St",
            "Bldg B, 6702 Golden West Ave",
            "Lower Level, 1 Main St",
            "2nd Floor, 1 Main St",
            "P.O. Box 526, 1 Main St",
            "Staples, Main St",
            "Staples, 1129",
            "PECAN AVE W/S, 1650'S/O C/L ARROW RT.",
            ", 89 Union St",
        ] {
            assert_eq!(host_before_street(line), None, "{line}");
        }
    }
}
