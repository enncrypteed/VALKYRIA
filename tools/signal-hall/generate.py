"""Build Signal Hall as a legacy Minecraft 1.8.9 Anvil save. No commands or runtime scripts."""

import numpy as np, nbtlib as n
from nbtlib import (
    String as S,
    Int as I,
    Float as F,
    Double as D,
    Short as H,
    Long as L,
    Byte as B,
    Compound as C,
    List,
    ByteArray as BA,
    IntArray as IA,
)
from pathlib import Path
import zlib, io, time, struct, json, itertools
from circuit import preset
import argparse

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("folder", type=Path, help="A new world directory to create")
folder = parser.parse_args().folder
folder.mkdir(parents=True, exist_ok=False)
(folder / "region").mkdir(exist_ok=True)
x0, z0 = -80, -64
W = 160
Z = 160
HGT = 96
blocks = np.zeros((HGT, Z, W), dtype="uint16")
tiles = {}


def state(id):
    if type(id) == tuple:
        return (id[0] << 4) + id[1]
    return id << 4


def box(x1, y1, z1, x2, y2, z2, id):
    assert x0 <= x1 <= x2 < x0 + W and z0 <= z1 <= z2 < z0 + Z and 0 <= y1 <= y2 < HGT
    blocks[y1 : y2 + 1, z1 - z0 : z2 - z0 + 1, x1 - x0 : x2 - x0 + 1] = state(id)


def setb(x, y, z, id):
    blocks[y, z - z0, x - x0] = state(id)


def sign(x, y, z, *lines, face=2):
    assert len(lines) <= 4 and all(len(line) <= 15 for line in lines), lines
    setb(x, y, z, (68, face))
    te = C(id=S("Sign"), x=I(x), y=I(y), z=I(z))
    for j in range(4):
        text = lines[j] if j < len(lines) else ""
        te[f"Text{j+1}"] = S(json.dumps(text))
    tiles[x, y, z] = te


def panel(x, y, z, *lines):
    setb(x, y, z + 1, quartz)
    sign(x, y, z, *lines)


black = (35, 15)
graphite = (159, 15)
shadow = (159, 7)
gray = (35, 7)
glow = 169
quartz = 155
trim = (155, 2)
slab = (44, 7)
smooth = (1, 6)
aqua = (35, 3)
gold = (35, 1)
prism = (168, 2)
white = (35, 0)
glass = 20
blueglass = (95, 3)
polar = (95, 0)
rail = (160, 7)
iron = 42
# A low island above a flat reservoir, with a quartz apron and technical galleries.
box(-80, 0, -64, 79, 0, 95, 7)
box(-80, 1, -64, 79, 55, 95, 1)
box(-80, 56, -64, 79, 57, 95, 3)
box(-80, 58, -64, 79, 60, 95, 9)
for y, pad, material in [(58, 4, 98), (59, 3, prism), (60, 2, prism), (61, 1, shadow), (62, 0, smooth)]:
    box(-54 - pad, y, -44 - pad, 54 + pad, y, 81 + pad, material)
for x in range(-54, 55):
    for z in range(-44, 82):
        if abs(x) >= 53 or z in (-44, -43, 80, 81):
            setb(x, 62, z, quartz)
        elif z >= -25:
            setb(x, 62, z, shadow if x % 6 == 0 or z % 6 == 0 else graphite)
            if x % 6 == 0 and z % 6 == 0:
                setb(x, 62, z, glow)
box(-54, 63, -44, 54, 63, -27, shadow)
box(-54, 64, -44, 54, 64, -27, smooth)
for x in range(-54, 55):
    for z in range(-44, -26):
        if z in [-44, -27] or abs(x) >= 53:
            setb(x, 64, z, quartz)
        elif z in (-35, -36, -37, -38, -39):
            setb(x, 64, z, graphite if z in (-35, -39) else prism)
        elif z in (-34, -40):
            setb(x, 64, z, (155, 1))
        elif x % 5 == 0:
            setb(x, 64, z, 98)
        if z in (-35, -39) and x % 4 == 0:
            setb(x, 64, z, glow)
# Exterior railings and posts on each side.
for x in (-54, 54):
    box(x, 65, -44, x, 65, -27, rail)
    box(x, 63, -26, x, 63, 81, rail)
    for z in range(-42, 82, 8):
        y = 65 if z < -26 else 63
        box(x, y, z, x, y + 1, z, prism)
        setb(x, y + 2, z, glow)
        setb(x, y + 3, z, slab)
box(-54, 65, -44, 54, 65, -44, rail)
box(-54, 63, 81, 54, 63, 81, rail)
# Walkways run alongside the circuitry and step over the insulated bus lines.
for x in [-52, -18, 18, 52]:
    box(x - 1, 63, -27, x + 1, 64, 80, 98)
    box(x - 1, 64, -27, x + 1, 64, 80, quartz)
    for z in range(-26, 81):
        setb(x, 64, z, glow if z % 6 == 0 else prism)
        for k in [-1, 1]:
            if abs(z - 10) > 1 and z < 76:
                setb(x + k, 65, z, rail)
    for z in range(-21, 78, 10):
        for k in [-1, 1]:
            box(x + k, 65, z, x + k, 66, z, iron)
            setb(x + k, 67, z, glow)
            setb(x + k, 68, z, slab)
for z in [79]:
    box(-53, 63, z - 1, 53, 64, z + 1, quartz)
    for x in range(-53, 54):
        setb(x, 64, z, glow if x % 6 == 0 else prism)
letters = {
    "A": ["010", "101", "111", "101", "101"],
    "D": ["110", "101", "101", "101", "110"],
    "S": ["111", "100", "111", "001", "111"],
    "U": ["101", "101", "101", "101", "111"],
    "B": ["110", "101", "110", "101", "110"],
    "M": ["10001", "11011", "10101", "10001", "10001"],
    "L": ["100", "100", "100", "100", "111"],
}


def word(ox, y, z, name, material):
    width = sum(len(letters[k][0]) + 1 for k in name) - 1
    pos = ox + width // 2
    for ch in name:
        for dy, line in enumerate(letters[ch]):
            for dx, b in enumerate(line):
                if b == "1":
                    setb(pos - dx, y - dy, z, material)
        pos -= len(letters[ch][0]) + 1


def build(ox, op, initial, tint):
    stripe = (35, tint)
    pane = (95, tint)
    # Display enclosure. The lit centers directly energize their two neighbors.
    box(ox - 10, 63, -12, ox + 10, 84, -12, black)
    box(ox - 10, 63, -11, ox + 10, 66, -10, prism)
    box(ox - 10, 78, -11, ox + 10, 84, -10, graphite)
    box(ox - 10, 63, -13, ox + 10, 65, -13, shadow)
    box(ox - 8, 66, -13, ox + 8, 66, -13, quartz)
    box(ox - 9, 78, -13, ox + 9, 78, -13, quartz)
    box(ox - 9, 84, -13, ox + 9, 84, -13, quartz)
    box(ox - 9, 85, -12, ox + 9, 85, -10, slab)
    box(ox - 7, 65, -13, ox + 7, 65, -13, stripe)
    box(ox - 10, 64, -13, ox + 10, 64, -13, prism)
    for x in range(ox - 7, ox + 8, 2):
        setb(x, 64, -13, glow)
    word(ox, 83, -12, op.upper(), glow)
    for side in (-1, 1):
        for k in (8, 9, 10):
            x = ox + side * k
            box(x, 63, -13, x, 84, -13, shadow if k != 8 else quartz)
            if k == 9:
                for y in range(66, 84):
                    setb(x, y, -13, glow if y % 5 != 0 else gray)
                    setb(x, y, -14, pane)
            if k == 10:
                box(x, 63, -14, x, 84, -14, trim)
                setb(x, 85, -14, slab)
        for j in (0, 1, 2):
            x = ox + side * (11 + j)
            top = 82 - 3 * j
            box(x, 63, -12, x, top, -10, quartz)
            box(x, 66, -13, x, top - 1, -13, prism)
            box(x, 67, -14, x, top - 2, -14, stripe)
            box(x, top + 1, -12, x, top + 1, -10, slab)
            setb(x, top, -13, glow)
        for j in range(6):
            setb(ox + side * (8 - j), 84, -14, stripe)
        for j in range(4):
            setb(ox + side * (8 + j), 66, -14, slab)
    if op == "mul":
        # The multiplier needs only one digit. Put a cyan multiplication sign in the unused column.
        for dy in range(-2, 3):
            for dx in {-dy, dy}:
                setb(ox + 4 + dx, 72 + dy, -12, glow)
                setb(ox + 4 + dx, 72 + dy, -13, pane)
    # Color-coded console, matching signal indicators and lane markings.
    for x in range(-16, 17):
        for z in range(-33, -26):
            if abs(x) <= 8:
                setb(ox + x, 64, z, shadow)
            if abs(x) == 8 or (z == -33 and abs(x) < 8):
                setb(ox + x, 64, z, stripe if abs(x) % 4 != 0 or z != -33 else glow)
        if -7 <= x <= 7:
            box(ox + x, 63, -26, ox + x, 64, -25, prism)
            box(ox + x, 65, -25, ox + x, 66, -25, graphite)
            if x:
                setb(ox + x, 64, -27, aqua if x > 0 else gold)
        if abs(x) >= 8:
            setb(ox + x, 65, -27, rail)
    for x in (-8, 8):
        box(ox + x, 65, -26, ox + x, 66, -25, quartz)
        setb(ox + x, 67, -25, glow)
        setb(ox + x, 68, -25, slab)
    for sign_x in [7, -7]:
        g = "A" if sign_x > 0 else "B"
        col = aqua if sign_x > 0 else gold
        setb(ox + sign_x, 66, -25, col)
        sign(ox + sign_x, 66, -26, "", "INPUT " + g, "0 to 3" if op == "mul" else "0 to 7", "")
    title = {"add": "A + B", "sub": "A - B", "mul": "A x B"}[op]
    example = {"add": "5 + 7 = 12", "sub": "2 - 5 = -3", "mul": "3 x 3 = 9"}[op]
    sign(ox, 66, -26, "", title, "~ 5 sec", "")
    xs = [3, 1, -1, -3] if op == "mul" else [5, 3, 1, -1, -3, -5]
    for x in xs:
        w = (
            {1: 1, 3: 2, 5: 4}[x]
            if x > 0
            else ({-1: 2, -3: 1} if op == "mul" else {-1: 4, -3: 2, -5: 1})[x]
        )
        sign(ox + x, 66, -26, "", "[ " + ("A" if x > 0 else "B") + " ]", "< " + str(w) + " >", "")
        setb(ox + x, 64, -28, glow)
        for step in range(w):
            setb(ox + x, 64, -29 - step, aqua if x > 0 else gold)
    for x, lines in [
        (10, ("HOW TO USE", "Right-click", "the levers", "to enter bits.")),
        (9, ("LIT = ON", "Add the lit", "weights in", "each bank.")),
        (-9, ("EXAMPLE", example, "All off = 0", "Wait 5 seconds")),
        (-10, ("INSPECT", "Double-tap", "Space to fly", "over the CPU.")),
    ]:
        box(ox + x, 65, -27, ox + x, 67, -27, prism)
        setb(ox + x, 67, -27, glow)
        sign(ox + x, 66, -28, *lines)
    for x in (-12, 12):
        box(ox + x, 64, -40, ox + x, 67, -40, quartz)
        setb(ox + x, 68, -40, glow)
        setb(ox + x, 69, -40, slab)
    # Low support plinths keep the signal paths visible above the service floor.
    for z in range(-22, 77, 4):
        for x in [-11, -5, 1, 7, 14]:
            setb(ox + x, 63, z, prism)
    for x in [-13, 16]:
        for z in range(16, 78, 8):
            box(ox + x, 63, z, ox + x, 66, z, prism)
            setb(ox + x, 67, z, glow)
            setb(ox + x, 68, z, slab)
    for x in (4, 0, -4):
        for z in range(-23, -13):
            setb(ox + x, 62, z, stripe)
    for x in (-6, 6):
        box(ox + x, 63, -23, ox + x, 63, -14, prism)
        for z in [-22, -19, -16]:
            setb(ox + x, 64, z, glow)
    # The simulator exports settled block metadata and comparator tile strengths.
    for x, y, z, v, t in preset(op, initial):
        x += ox
        setb(x, y, z, (v >> 4, v & 15))
        if v >> 4 == 149:
            tiles[x, y, z] = C(id=S("Comparator"), x=I(x), y=I(y), z=I(z), OutputSignal=I(max(0, t)))


for info in [(0, "add", 47, 3), (36, "sub", 21, 10), (-36, "mul", 27, 1)]:
    build(*info)
# Guide signs at the two service aisles.
for x in (18, -18):
    for dx, text in [(2, "< SUBTRACT"), (-2, "MULTIPLY >")]:
        xx = x + dx
        box(xx, 65, -27, xx, 67, -27, prism)
        setb(xx, 67, -27, glow)
        sign(xx, 66, -28, "", text, "", "")
    for z, text in [(-18, "INPUT BUS"), (16, "DECODER"), (28, "LAMP MATRIX")]:
        setb(x + 1, 66, z, quartz)
        sign(x + 1, 66, z - 1, "", text, "", "")
# Lighting. The map contains no liquids above the floor or water in the wiring.
ids = blocks >> 4
open_cells = np.isin(ids, [0, 20, 55, 63, 68, 69, 75, 76, 93, 94, 95, 149, 150, 160])
fall = np.where(open_cells, 0, np.where(ids == 9, 3, 15)).astype("uint8")
height = HGT - np.argmax((fall > 0)[::-1], axis=0)
sky = np.maximum(0, 15 - np.cumsum(fall[::-1], axis=0, dtype=np.int16)).astype("uint8")[::-1].copy()
light = np.where(np.isin(ids, [124, 169]), 15, np.where(ids == 76, 7, 0)).astype("uint8")
for a in [sky, light]:
    # The stone base cannot propagate light, so work only on its exposed top.
    v = a[57:]
    cost = np.maximum(fall[57:], 1)
    for _ in range(15):
        nxt = np.zeros_like(v)
        for axis in range(3):
            dst = nxt.swapaxes(0, axis)
            src = v.swapaxes(0, axis)
            np.maximum(dst[1:], src[:-1], out=dst[1:])
            np.maximum(dst[:-1], src[1:], out=dst[:-1])
        np.subtract(np.maximum(nxt, cost), cost, out=nxt)
        if not (nxt > v).any():
            break
        np.maximum(v, nxt, out=v)


def bytes8(a):
    return BA(np.asarray(a, dtype="uint8").ravel().view("i1"))


def pack4(d):
    a = d.ravel().astype("uint8")
    return bytes8((a[::2] & 15) | ((a[1::2] & 15) << 4))


def serialize(data):
    buf = io.BytesIO()
    n.File(data).write(buf)
    return zlib.compress(buf.getvalue(), 5)


def chunk(cx, cz):
    x = cx * 16 - x0
    z = cz * 16 - z0
    idx = (slice(None), slice(z, z + 16), slice(x, x + 16))
    b = blocks[idx]
    sky1 = sky[idx]
    light1 = light[idx]
    sections = List[C]()
    for i in range(6):
        sl = slice(16 * i, 16 * i + 16)
        region = b[sl]
        if i >= 4 and not region.any() and not light1[sl].any():
            continue
        sections.append(
            C(
                Y=B(i),
                Blocks=bytes8(region >> 4),
                Data=pack4(region),
                SkyLight=pack4(sky1[sl]),
                BlockLight=pack4(light1[sl]),
            )
        )
    ents = List[C]([te for p, te in tiles.items() if p[0] >> 4 == cx and p[2] >> 4 == cz])
    data = C(
        xPos=I(cx),
        zPos=I(cz),
        LastUpdate=L(0),
        InhabitedTime=L(0),
        V=B(1),
        TerrainPopulated=B(1),
        LightPopulated=B(1),
        Biomes=bytes8(np.ones(256, dtype="uint8")),
        HeightMap=IA(height[z : z + 16, x : x + 16].ravel().astype("int32")),
        Sections=sections,
        TileEntities=ents,
        Entities=List[C](),
        TileTicks=List[C](),
    )
    return serialize(C(Level=data))


regions = {}
for cx, cz in itertools.product(range(-5, 5), range(-4, 6)):
    regions.setdefault((cx >> 5, cz >> 5), []).append((cx, cz))
now = int(time.time())
for (rx, rz), chunks in regions.items():
    header = bytearray(8192)
    data = bytearray()
    for cx, cz in chunks:
        payload = chunk(cx, cz)
        sec = 2 + len(data) // 4096
        size = (len(payload) + 5 + 4095) // 4096
        idx = (cx & 31) + (cz & 31) * 32
        struct.pack_into(">I", header, 4 * idx, (sec << 8) | size)
        struct.pack_into(">I", header, 4096 + 4 * idx, now)
        data += struct.pack(">IB", len(payload) + 1, 2) + payload
        data += bytes((-len(data)) % 4096)
    (folder / "region" / f"r.{rx}.{rz}.mca").write_bytes(header + data)
bookpages = [
    "SIGNAL HALL\n\nThree working redstone machines.\n\nStart at the blue ADD console. The violet console is on your left, orange on your right.\n\nRight-click a lever to change a bit.",
    "THE INPUTS\n\nBlue is A. Orange is B. Add the values of the lit levers in each group.\n\n4 + 1 gives 5.\n4 + 2 + 1 gives 7.\nAll off gives 0.\n\nLook up at the lamps after 5 seconds.",
    "TRY IT\n\nADD starts at 5 + 7. Flip the left 4 off. The answer changes from 12 to 8.\n\nSUB starts at 2 - 5. The minus bar means a negative answer.\n\nMUL starts at 3 x 3.",
    "RANGES\n\nADD and SUB use 4, 2, 1 per bank, so A and B run from 0 to 7.\n\nMUL uses 2, 1 per bank. Each input runs from 0 to 3.\n\nSwitches stay set until you change them.",
    "LOOK INSIDE\n\nDouble-tap Space to fly behind the display.\n\nCyan and orange lines carry the inputs. Purple comparators calculate the address. The blue grid chooses the lamp segments.",
    "THE LOGIC\n\nADD subtracts six bit weights from strength 15. SUB inverts the B bits. MUL looks up one of 16 products.\n\nThe decoder selects a single row. The torch matrix sends the result to the display.",
    "CARE\n\nUse right click only. Creative mode lets you break the wiring.\n\nKeep at least 8 chunks in view and wait for an answer before leaving.\n\nWatch the slots light up as a change travels.",
]
book = C(
    id=S("minecraft:written_book"),
    Slot=B(1),
    Count=B(1),
    Damage=H(0),
    tag=C(
        title=S("Signal Hall Guide"),
        author=S("VALKYRIA"),
        resolved=B(1),
        pages=List[S]([S(json.dumps(t)) for t in bookpages]),
    ),
)


def player(x=0.5, y=65, z=-31.5, yaw=0, pitch=-14, flying=False):
    return C(
        Pos=List[D]([D(x), D(y), D(z)]),
        Motion=List[D]([D(0)] * 3),
        Rotation=List[F]([F(yaw), F(pitch)]),
        Dimension=I(0),
        OnGround=B(not flying),
        Health=H(20),
        HealF=F(20),
        Air=H(300),
        Fire=H(-20),
        FallDistance=F(0),
        Invulnerable=B(1),
        Inventory=List[C]([book]),
        EnderItems=List[C](),
        SelectedItemSlot=I(0),
        playerGameType=I(1),
        foodLevel=I(20),
        foodSaturationLevel=F(5),
        foodExhaustionLevel=F(0),
        XpP=F(0),
        XpLevel=I(0),
        XpTotal=I(0),
        abilities=C(
            invulnerable=B(1),
            flying=B(flying),
            mayfly=B(1),
            instabuild=B(1),
            mayBuild=B(1),
            flySpeed=F(0.05),
            walkSpeed=F(0.1),
        ),
    )


rules = C(
    {
        k: S("false")
        for k in ["doMobSpawning", "doDaylightCycle", "doFireTick", "mobGriefing", "doWeatherCycle"]
    }
)
rules["keepInventory"] = S("true")
rules["randomTickSpeed"] = S("0")
gen = "3;minecraft:bedrock,55*minecraft:stone,2*minecraft:dirt,3*minecraft:water;1;"
meta = C(
    version=I(19133),
    LevelName=S("Signal Hall  |  Redstone Calculators"),
    RandomSeed=L(4718619),
    generatorName=S("flat"),
    generatorVersion=I(0),
    generatorOptions=S(gen),
    MapFeatures=B(0),
    hardcore=B(0),
    initialized=B(1),
    GameType=I(1),
    allowCommands=B(1),
    Difficulty=B(0),
    DifficultyLocked=B(0),
    SpawnX=I(0),
    SpawnY=I(65),
    SpawnZ=I(-31),
    SizeOnDisk=L(0),
    Time=L(24000),
    DayTime=L(11700),
    LastPlayed=L(now * 1000),
    rainTime=I(9999999),
    thunderTime=I(9999999),
    raining=B(0),
    thundering=B(0),
    clearWeatherTime=I(9999999),
    BorderCenterX=D(0),
    BorderCenterZ=D(0),
    BorderSize=D(60000000),
    BorderSizeLerpTarget=D(60000000),
    BorderSizeLerpTime=L(0),
    BorderSafeZone=D(5),
    BorderDamagePerBlock=D(0.2),
    BorderWarningBlocks=I(5),
    BorderWarningTime=I(15),
    GameRules=rules,
    Player=player(),
)
n.File(C(Data=meta), gzipped=True).save(folder / "level.dat")
(folder / "valkyria_world_options.txt").write_text(
    f"worldType:flat\nhardcore:false\nbonusChest:false\ngenerateStructures:false\nallowCheats:true\ngeneratorOptions:{gen}\n",
    "ascii",
)
print(
    "Chunks",
    sum(map(len, regions.values())),
    "tile entities",
    len(tiles),
    "lamps",
    np.isin(ids, [123, 124]).sum(),
    "commands",
    (ids == 137).sum(),
)
