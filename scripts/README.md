# Scripts

Source generators the Rust build depends on, release-engineering
scripts, and ad hoc tooling for testing development branches on real
hardware.

## Source generation

- [`generate_id_tagging_schema.py`](generate_id_tagging_schema.py):
  generates `src/pipeline/osm/generated.rs` from upstream
  [`id-tagging-schema`](https://github.com/openstreetmap/id-tagging-schema)
  data. Run via `uv run scripts/generate_id_tagging_schema.py`.
- [`vendor-osm-testdata-grid.sh`](vendor-osm-testdata-grid.sh): vendors
  the OSM test fixtures used by `tests/test_data/osm-testdata-grid/`
  from a pinned commit of
  [`osm-testdata`](https://github.com/osmcode/osm-testdata).

- [`generate_street_abbreviations.py`](generate_street_abbreviations.py):
  generates `src/matchers/street_abbreviations.txt` from the address
  dictionaries and number words of
  [libpostal](https://github.com/openvenues/libpostal) (MIT), for
  comparing street names with abbreviations such as `Str.` and
  `Straße`, or number words such as `Treze` and `13`. Run via `uv run scripts/generate_street_abbreviations.py
  path/to/libpostal-checkout`.
- [`generate_traditional_simplified.py`](generate_traditional_simplified.py):
  generates `src/matchers/traditional_simplified.tsv` from the
  one-character rules of the `Simplified-Traditional` transform of
  [Unicode CLDR](https://github.com/unicode-org/cldr) (Unicode License
  v3), for comparing Taiwanese street names written with other
  traditional characters, such as `臺灣大道` and `台灣大道`. Run via
  `uv run scripts/generate_traditional_simplified.py path/to/cldr-checkout`.
- [`infer_contact_category_pairs.py`](infer_contact_category_pairs.py):
  suggests the pairs of categories in
  `src/matchers/category_pairs.tsv`, from a planet run without
  the category check, or with `--evidence=brand_wikidata` from any
  production `conflated.parquet`; the output needs a review by hand. See
  [`../docs/notes/2026-10-25-phone-and-email-matching.md`](../docs/notes/2026-10-25-phone-and-email-matching.md)
  and [`../docs/notes/2026-11-21-deletion-candidate-categories.md`](../docs/notes/2026-11-21-deletion-candidate-categories.md).

The first three are run by hand when someone notices upstream has moved; nothing
here notifies you of a new release. Automating that is a low-priority,
deliberately deferred feature request, tracked in
[brawer/osmdiffs#555](https://github.com/brawer/osmdiffs/issues/555).

## Release engineering

See [`../docs/RELEASING.md`](../docs/RELEASING.md) for the full release
process these fit into.

- [`sbom/`](sbom/README.md): generates the Software Bill of Materials
  (SBOM) for the release container image.
- [`verify-release.sh`](verify-release.sh): confirms a release actually
  came out right (build-provenance and SBOM attestations exist for both
  architectures) — the one manual step left after
  [`release-please`](../.github/workflows/release-please.yml) merges and
  publishes a release. Run `./scripts/verify-release.sh vX.Y.Z`.

## Testing development branches

Unrelated to how `osmdiffs` actually ships to production — this is for
ad hoc validation of a branch before it lands.

- [`test-on-hetzner/`](test-on-hetzner/README.md): spins
  up a Hetzner Cloud VM, builds a given git branch on it, runs the
  pipeline against it, and pulls back logs — one command instead of
  repeating the manual setup by hand each time. See
  [brawer/osmdiffs#667](https://github.com/brawer/osmdiffs/issues/667)
  for why this exists.
- [`test-branch-on-macos/`](test-branch-on-macos/README.md): the same
  idea, much smaller — build and run the current checkout locally with
  a `vm_stat`/RSS monitor alongside it, for fast local iteration rather
  than matching production hardware/toolchain. See
  [brawer/osmdiffs#669](https://github.com/brawer/osmdiffs/issues/669).
