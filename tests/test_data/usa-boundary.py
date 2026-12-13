#!/usr/bin/env python3
# Writes usa-boundary.wkt, the test fixture for the admin-unit table's
# handling of the antimeridian: the polygon of the United States
# (OSM relation 148838, boundary=administrative, admin_level=2),
# as assembled by polygons.openstreetmap.fr, simplified to about 500 m.
#
# polygons.openstreetmap.fr cuts polygons at the antimeridian; this
# script puts the pieces back together, so that the islands around
# Semisopochnoi run from 179.2° E to 180.1°, as osmdiffs'
# GeometryBuilder would assemble them.
#
# Data © OpenStreetMap contributors, ODbL 1.0.
#
# Usage: python3 usa-boundary.py <path to get_geojson.py?id=148838&params=0 output>

import json
import sys

import shapely.wkt

from shapely.affinity import translate
from shapely.geometry import MultiPolygon, shape
from shapely.ops import unary_union

geometry = shape(json.load(open(sys.argv[1])))
west, east = [], []
for polygon in geometry.geoms:
    (east if polygon.bounds[0] <= -180.0 else west).append(polygon)
moved = [translate(p, xoff=360.0) for p in east]
merged = unary_union(west + moved)
simplified = merged.simplify(0.005, preserve_topology=True)
parts = list(simplified.geoms) if simplified.geom_type == "MultiPolygon" else [simplified]
parts = [p for p in parts if not p.is_empty and p.area > 0]
parts.sort(key=lambda p: -p.area)
out = shapely.wkt.dumps(MultiPolygon(parts), rounding_precision=5)
with open("usa-boundary.wkt", "w") as f:
    f.write(out)
    f.write("\n")
print(len(parts), "polygons,", sum(len(p.exterior.coords) for p in parts), "vertices,", len(out), "bytes")
