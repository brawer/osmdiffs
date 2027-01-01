//! Address lookups for Israel and Palestine, as methods of [Streets];
//! see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Israel or Palestine
    /// that `street` names, as [israeli_street] folds the names: without
    /// street types, the article and vowel letters in Hebrew, and by
    /// the consonants in Latin letters, so that `רחוב הרצל` is `הרצל`,
    /// `שד' ירושלים` is `שדרות ירושלים` and `Sheinkin St` is the
    /// `name:en` `Shenkin`. The better fits are tried first (see
    /// [IsraeliFit]): the same words and street types, then the same
    /// words, then a name without the first name of the person, as
    /// `Jabotinsky` for `Zeev Jabotinsky`. First among the roads, then
    /// among OSM's addresses. See "Israel" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_israeli(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_israel(atp) {
            return Err(Lookup::NoStreet);
        }
        let Some(wanted) = israeli_street(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        for least in [IsraeliFit::Same, IsraeliFit::Untyped, IsraeliFit::Shortened] {
            let same = |name: &str| {
                israeli_street(name)
                    .and_then(|osm| wanted.fit(&osm))
                    .is_some_and(|fit| fit >= least)
            };
            for (table, addresses) in [
                (self.table.as_ref(), self.addr_streets.as_ref()),
                (self.addr_streets.as_ref(), None),
            ] {
                let Some(table) = table else { continue };
                match Self::find_in(table, cell, same, addresses) {
                    Err(Lookup::NoStreet) => {}
                    found => {
                        if found.is_ok() {
                            self.counts.israeli_street.fetch_add(1, Ordering::Relaxed);
                        }
                        return found;
                    }
                }
            }
        }
        Err(Lookup::NoStreet)
    }
}
