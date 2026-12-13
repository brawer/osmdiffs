"""Writes street-relations.osm.pbf, test data of `pipeline::osm::streets`:
streets that OpenStreetMap maps as `type=multipolygon` relations, such as
town squares, next to a few that the street-name index must not take.
Run with pyosmium: `python3 street-relations.py street-relations.osm.pbf`."""
import sys, osmium
from osmium.osm.mutable import Node, Way, Relation

out = sys.argv[1]
h = osmium.io.Header()
h.set("osmosis_replication_timestamp", "2026-12-01T00:00:00Z")
h.set("generator", "street-relations.py")
w = osmium.SimpleWriter(out, 4096 * 1024, h)
# Piazza Grande, a square at 8.00..8.002 E, 46.00..46.002 N, outlined by
# two open ways, with a fountain as its inner ring. A second square
# Marktplatz 0.1 degrees east, tagged `place=square` without `highway`.
# A pedestrian area mapped as a relation whose `highway` is `proposed`,
# and a named building multipolygon, both 0.1 degrees north.
pts = {
    1: (8.000, 46.000), 2: (8.002, 46.000), 3: (8.002, 46.002), 4: (8.000, 46.002),
    5: (8.0009, 46.0009), 6: (8.0011, 46.0009), 7: (8.0011, 46.0011),
    11: (8.100, 46.000), 12: (8.102, 46.000), 13: (8.102, 46.002),
    21: (8.000, 46.100), 22: (8.002, 46.100), 23: (8.002, 46.102),
    31: (8.010, 46.100), 32: (8.012, 46.100), 33: (8.012, 46.102),
}
for nid, (x, y) in sorted(pts.items()):
    w.add_node(Node(id=nid, location=(x, y), tags={}, version=1))
ways = {101: [1, 2, 3], 102: [3, 4, 1], 103: [5, 6, 7, 5],
        111: [11, 12, 13, 11], 121: [21, 22, 23, 21], 131: [31, 32, 33, 31]}
for wid, refs in ways.items():
    w.add_way(Way(id=wid, nodes=refs, tags={}, version=1))
def rel(rid, members, tags):
    w.add_relation(Relation(id=rid, members=members, tags=tags, version=1))
rel(201, [("w", 101, "outer"), ("w", 102, "outer"), ("w", 103, "inner")],
    {"type": "multipolygon", "highway": "pedestrian", "area": "yes",
     "name": "Piazza Grande", "name:de": "Grosser Platz"})
rel(202, [("w", 111, "outer")], {"type": "multipolygon", "place": "square", "name": "Marktplatz"})
rel(203, [("w", 121, "outer")], {"type": "multipolygon", "highway": "proposed", "name": "Neuer Platz"})
rel(204, [("w", 131, "outer")], {"type": "multipolygon", "building": "yes", "name": "Stadthaus"})
# A route relation with a name is not a street, even with `highway`.
rel(205, [("w", 101, "")], {"type": "route", "route": "hiking", "highway": "path", "name": "Wanderweg"})
w.close()
