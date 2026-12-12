"""Writes admin-units.osm.pbf, the test data of `pipeline::osm::admin`:
a made-up canton with two municipalities that share a border, and a
neighbourhood. Run with pyosmium: `python3 admin-units.py admin-units.osm.pbf`."""
import sys, osmium
from osmium.osm.mutable import Node, Way, Relation

out = sys.argv[1]
h = osmium.io.Header()
h.set("osmosis_replication_timestamp", "2026-12-01T00:00:00Z")
h.set("generator", "make_admin_fixture.py")
w = osmium.SimpleWriter(out, 4096 * 1024, h)
# Grid of nodes: canton square 8.0..8.2 E, 47.0..47.1 N, split at 8.1.
pts = {
    1: (8.0, 47.0), 2: (8.1, 47.0), 3: (8.2, 47.0),
    4: (8.2, 47.1), 5: (8.1, 47.1), 6: (8.0, 47.1),
    # neighbourhood square inside west municipality
    11: (8.02, 47.02), 12: (8.04, 47.02), 13: (8.04, 47.04), 14: (8.02, 47.04),
    # town hall of west
    20: (8.05, 47.05),
}
for nid, (x, y) in sorted(pts.items()):
    tags = {"amenity": "townhall", "name": "Gemeindehaus"} if nid == 20 else {}
    w.add_node(Node(id=nid, location=(x, y), tags=tags, version=1))
# Border ways: south-west 1-2, south-east 2-3, east 3-4, north-east 4-5,
# north-west 5-6, west 6-1, shared middle 2-5.
ways = {101: [1, 2], 102: [2, 3], 103: [3, 4], 104: [4, 5], 105: [5, 6], 106: [6, 1], 107: [2, 5]}
for wid, refs in ways.items():
    w.add_way(Way(id=wid, nodes=refs, tags={}, version=1))
w.add_way(Way(id=201, nodes=[11, 12, 13, 14, 11], tags={"place": "neighbourhood", "name": "Dorfmatt"}, version=1))
w.add_way(Way(id=202, nodes=[11, 12, 13, 11], tags={"place": "square", "name": "Not a unit"}, version=1))
def rel(rid, members, tags):
    w.add_relation(Relation(id=rid, members=members, tags=tags, version=1))
rel(301, [("w", 101, "outer"), ("w", 107, "outer"), ("w", 105, "outer"), ("w", 106, "outer"), ("n", 20, "admin_centre")],
    {"type": "boundary", "boundary": "administrative", "admin_level": "8", "name": "Westdorf", "name:fr": "Village-Ouest"})
rel(302, [("w", 102, "outer"), ("w", 103, "outer"), ("w", 104, "outer"), ("w", 107, "")],
    {"type": "boundary", "boundary": "administrative", "admin_level": "8", "name": "Ostdorf"})
rel(303, [("w", 101, "outer"), ("w", 102, "outer"), ("w", 103, "outer"), ("w", 104, "outer"), ("w", 105, "outer"), ("w", 106, "outer"),
          ("r", 301, "subarea"), ("r", 302, "subarea")],
    {"type": "boundary", "boundary": "administrative", "admin_level": "4", "name": "Musterkanton", "ref": "MK"})
# A boundary whose ways are missing: no polygon.
rel(304, [("w", 999, "outer")], {"type": "boundary", "boundary": "administrative", "admin_level": "8", "name": "Nirgendwo"})
w.close()
