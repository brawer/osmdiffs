//! The side of a street, a direction after its type, as Tulsa writes
//! the side of town (`South Lewis Avenue East`) and Calgary the
//! quadrant (`Lake Bonavista Drive SE`)
//! ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271)).

use crate::matchers::street::words;

/// The direction that a folded word stands for, as `N`, `NE` and such.
fn direction(word: &str) -> Option<&'static str> {
    Some(match word {
        "n" | "north" => "N",
        "s" | "south" => "S",
        "e" | "east" => "E",
        "w" | "west" => "W",
        "ne" | "northeast" => "NE",
        "nw" | "northwest" => "NW",
        "se" | "southeast" => "SE",
        "sw" | "southwest" => "SW",
        _ => return None,
    })
}

/// `N` and `E` as `NE`, for `N.E.` or `North East`.
fn join(a: &'static str, b: &'static str) -> Option<&'static str> {
    Some(match (a, b) {
        ("N", "E") => "NE",
        ("N", "W") => "NW",
        ("S", "E") => "SE",
        ("S", "W") => "SW",
        _ => return None,
    })
}

/// The directions in `words`, in order, with `N` and `E` next to each
/// other as `NE`.
fn directions_of(words: &[String]) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let Some(d) = direction(&words[i]) else {
            i += 1;
            continue;
        };
        if let Some(joined) = words
            .get(i + 1)
            .and_then(|w| direction(w))
            .and_then(|e| join(d, e))
        {
            out.push(joined);
            i += 2;
        } else {
            out.push(d);
            i += 1;
        }
    }
    out
}

/// The directions that `text` names, such as `SE` for `, S.E.` and
/// `S` and `E` for `S Lewis Ave E`.
pub(crate) fn directions(text: &str) -> Vec<&'static str> {
    directions_of(&words(text).collect::<Vec<_>>())
}

/// The directions that `text` names if it is nothing but directions,
/// as `, SE` or `North West`; else none.
pub(crate) fn only_directions(text: &str) -> Vec<&'static str> {
    let w: Vec<String> = words(text).collect();
    if w.iter().all(|x| direction(x).is_some()) {
        directions_of(&w)
    } else {
        Vec::new()
    }
}

/// The side of `street`, the direction at its end, and the rest of its
/// folded words: `SE` and `memorial drive` for `Memorial Drive S.E.`;
/// `None` if it ends in no direction, or is nothing but one.
pub(crate) fn side(street: &str) -> Option<(&'static str, String)> {
    let w: Vec<String> = words(street).collect();
    for n in [2, 1] {
        if w.len() > n
            && w[w.len() - n..].iter().all(|x| direction(x).is_some())
            && let [d] = directions_of(&w[w.len() - n..])[..]
        {
            return Some((d, w[..w.len() - n].join(" ")));
        }
    }
    None
}

/// The folded words of `street`, for comparing with the rest that
/// [side] gives: `memorial drive` for `Memorial Drive`.
pub(crate) fn base(street: &str) -> String {
    words(street).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_directions() {
        assert_eq!(directions("2836 Memorial Drive, SE"), ["SE"]);
        assert_eq!(directions("S Lewis Ave E"), ["S", "E"]);
        assert_eq!(directions(", S.E."), ["SE"]);
        assert_eq!(directions("North West"), ["NW"]);
        assert!(directions("Unit 500, 2700 Main Street").is_empty());
        assert_eq!(only_directions(" S.E."), ["SE"]);
        assert!(only_directions("West Edmonton Mall").is_empty());
    }

    #[test]
    fn test_side() {
        let side = super::side;
        assert_eq!(
            side("Memorial Drive NE"),
            Some(("NE", "memorial drive".to_string()))
        );
        assert_eq!(
            side("Macleod Trail S.E."),
            Some(("SE", "macleod trail".to_string()))
        );
        assert_eq!(
            side("South Lewis Avenue East"),
            Some(("E", "south lewis avenue".to_string()))
        );
        assert_eq!(
            side("177 Street North-west"),
            Some(("NW", "177 street".to_string()))
        );
        assert_eq!(
            side("Main Street SE"),
            Some(("SE", "main street".to_string()))
        );
        assert_eq!(side("Main Street"), None);
        assert_eq!(side("North"), None);
        assert_eq!(base("Main Street"), "main street");
    }
}
