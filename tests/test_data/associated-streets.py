"""Writes associated-streets.osm.pbf, test data of `pipeline::osm::streets`:
addresses kept as the houses of `type=associatedStreet` relations, whose
street is the relation's `name`, as OSM France maps many of them.
Run with pyosmium: `python3 associated-streets.py associated-streets.osm.pbf`."""
import sys, osmium
from osmium.osm.mutable import Node, Way, Relation

out = sys.argv[1]
h = osmium.io.Header()
h.set("osmosis_replication_timestamp", "2026-12-01T00:00:00Z")
h.set("generator", "associated-streets.py")
w = osmium.SimpleWriter(out, 4096 * 1024, h)
# Everything lies around 2.35 E, 48.85 N. Rue de la Paix has two house
# nodes and a house way, none with `addr:street`, and a street way with
# no tags, so the street-name index doesn't know it. Node 4 is a house
# of the relation too, but its own `addr:street` wins; node 5 has the
# same street and is in no relation. Impasse Seule has a single house,
# too few for the index, and the relation without a name has two.
# Node 9 has no house number, so it isn't an address.
houses = {1: "1", 2: "3", 4: "5", 5: "7", 6: "2", 7: "4", 8: "6", 9: None}
for nid in sorted(houses):
    tags = {"addr:housenumber": houses[nid]} if houses[nid] else {}
    if nid in (4, 5):
        tags["addr:street"] = "Rue Autre"
    w.add_node(Node(id=nid, location=(2.35 + nid * 0.0001, 48.85), tags=tags, version=1))
for nid in range(11, 16):
    w.add_node(Node(id=nid, location=(2.35 + nid * 0.0001, 48.8502), tags={}, version=1))
w.add_way(Way(id=101, nodes=[11, 12, 13, 11], tags={"building": "yes", "addr:housenumber": "9"}, version=1))
w.add_way(Way(id=102, nodes=[14, 15], tags={}, version=1))
def rel(rid, members, tags):
    w.add_relation(Relation(id=rid, members=members, tags=tags, version=1))
rel(301, [("n", 1, "house"), ("n", 2, "house"), ("n", 4, "house"), ("n", 9, "house"),
          ("w", 101, "house"), ("w", 102, "street")],
    {"type": "associatedStreet", "name": "Rue de la Paix"})
rel(302, [("n", 6, "house")], {"type": "associatedStreet", "name": "Impasse Seule"})
rel(303, [("n", 7, "house"), ("n", 8, "house")], {"type": "associatedStreet"})
w.close()
