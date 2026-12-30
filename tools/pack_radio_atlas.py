"""Build the offline radio atlas from Natural Earth 1:10m shapefiles.
Python 3.11+, shapely 2.1+, pyshp 3.0+. Run from any directory.
Pass the folder containing the Natural Earth ZIP files as the single argument.
Source and public domain terms: https://www.naturalearthdata.com/about/terms-of-use/
"""
import math
import zipfile
import struct
import sys
import unicodedata
from pathlib import Path
import shapefile
import shapely as geo
from shapely.geometry import shape

source = Path(sys.argv[1])
output = Path(__file__).resolve().parents[1] / "crates/valkyria-ui/src/overlay_ui/radio"
output.mkdir(exist_ok=True)
step = 5
def records(name):
    with shapefile.Reader(source / (name + ".zip")) as r:
        for record in r.iterShapeRecords():
            if record.shape.shapeType:
                yield record.record.as_dict(), record.shape

def ascii_name(name):
    text = unicodedata.normalize("NFKD", name).encode("ascii","ignore").decode()
    return text.replace("\t"," ").replace("\n"," ").strip()

def places():
    countries, cities = [], []
    for r, _ in records("admin_0_countries"):
        name = ascii_name(r["NAME"])
        code = r["ISO_A2_EH"]
        level = max(1, r['LABELRANK'])
        countries.append((level, r["LABEL_X"], r["LABEL_Y"], code, name.upper()))
    known = set()
    for r, location in records("populated_places"):
        known.add(str(r['GEONAMESID']))
        name = ascii_name(r["NAME_EN"] or r["NAMEASCII"] or r['NAME'])
        if name:
            x,y = location.points[0]
            cities.append((int(r['POP_MAX']), x, y, r['ISO_A2'], name))
    # GeoNames cities15000 (CC BY 4.0), see docs/Radio-map.md.
    by_name = {}
    for _,x,y,code,name in cities:
        by_name.setdefault((code,name.casefold()), []).append((x,y))
    with zipfile.ZipFile(source/"cities15000.zip") as archive:
        for record in archive.open("cities15000.txt"):
            row = record.decode("utf8").split("\t")
            if row[0] in known or row[7] == "PPLX":
                continue
            name, code = ascii_name(row[2]), row[8]
            x,y = float(row[5]),float(row[4])
            siblings = by_name.setdefault((code,name.casefold()), [])
            if not name or any(abs(x-u)+abs(y-v)<0.25 for u,v in siblings):
                continue
            siblings.append((x,y))
            cities.append((int(row[14]), x, y, code, name))
    with (output/"places.tsv").open('w',encoding='utf8',newline='\n') as f:
        for kind, rows in (('country',sorted(countries)),('city',sorted(cities,reverse=True))):
            for rank,x,y,code,name in rows:
                f.write(f"{kind}\t{rank}\t{x:.5f}\t{y:.5f}\t{code}\t{name}\n")

def parts(g):
    if g.is_empty:
        return
    if hasattr(g,'geoms'):
        for sub in g.geoms:
            yield from parts(sub)
    else:
        yield g

def layer(name, select=lambda r: True):
    result=[]
    for rec, feature in records(name):
        if select(rec):
            result.extend(parts(shape(feature)))
    return result

def unit(x,y):
    lon,lat=map(math.radians,(x,y))
    return tuple(round(v*32767) for v in
                 (math.sin(lon)*math.cos(lat), math.sin(lat), math.cos(lon)*math.cos(lat)))

def grid(shapes,tol,area):
    for g in shapes:
        if area and g.area < tol*tol:
            continue
        g=g.simplify(tol,preserve_topology=False)
        if not g.is_empty:
            yield from parts(g)

def build(level,tol,layers):
    # Tile headers carry the center vector and byte count for fast view culling.
    trees=[]
    for index,(shapes,precision) in enumerate(layers):
        if index==6:
            # Coastlines follow exactly the same simplification as land.
            geoms=[g.boundary for g in trees[0].geometries]
        else:
            geoms=list(grid(shapes,tol*precision,index in (0,1,4)))
        trees.append(geo.STRtree(geoms))
    data=bytearray()
    for y in range(-90,90,step):
        for x in range(-180,180,step):
            box=geo.box(x,y,x+step,y+step)
            points={}
            body=bytearray()
            def point(p):
                v=unit(*p[:2])
                return points.setdefault(v,len(points))
            for idx,tree in enumerate(trees):
                buf=bytearray()
                for n in sorted(tree.query(box)):
                    g=tree.geometries[n]
                    piece=geo.clip_by_rect(g,x,y,x+step,y+step)
                    if idx in (0,1,4):
                        if not piece.is_valid:piece=geo.make_valid(piece)
                        for part in parts(piece):
                            if part.geom_type!='Polygon':continue
                            for triangle in geo.constrained_delaunay_triangles(part).geoms:
                                a,b,c=map(point,triangle.exterior.coords[:3])
                                if a!=b and b!=c and a!=c:
                                    buf.extend(struct.pack('<HHH',a,b,c))
                    else:
                        for line in parts(piece):
                            if line.geom_type!='LineString':continue
                            prev=None
                            for p in line.coords:
                                cur=point(p)
                                if prev is not None and prev!=cur:
                                    buf.extend(struct.pack('<HH',prev,cur))
                                prev=cur
                body.extend(struct.pack('<I',len(buf)))
                body.extend(buf)
            if points:
                data.extend(struct.pack('<hhhHI',*unit(x+step/2,y+step/2),len(points),len(body)))
                for pt in points:
                    data.extend(struct.pack('<hhh',*pt))
                data.extend(body)
    print(level,len(data),flush=True)
    (output/(level+'.bin')).write_bytes(data)

places()
land=layer('land',lambda r:r['featurecla']!='Null island')
water=layer('lakes')
border=layer('admin_0_boundary_lines_land')
rivers=list(records('rivers_lake_centerlines'))
regions=layer('admin_1_states_provinces_lines',lambda r:r['FEATURECLA']=='Admin-1 boundary')
for name,tolerance,rank in [('world',0.42,0),('regional',0.09,4),('local',0.022,7),('detail',0.006,11)]:
    streams=[shape(f) for r,f in rivers if r['scalerank']<=rank]
    districts=regions if name in ('local','detail') else []
    urban=layer('urban_areas',lambda r:r['area_sqkm']>28) if name=='detail' else []
    roads=layer('roads',lambda r:r['type'] in ('Major Highway','Secondary Highway','Beltway')) if name=='detail' else []
    build(name,tolerance,[(land,1),(urban,2.4),(roads,1.3),(streams,1.5),(water,1),(districts,2.2),([],1),(border,1)])
