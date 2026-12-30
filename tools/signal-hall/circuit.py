from pathlib import Path

Y = 65


def circuit(op):
    b = {}
    lamps = {}

    def put(x, y, z, block, meta=0):
        pos = (x, y, z)
        val = block * 16 + meta
        if pos in b and b[pos] != val:
            raise ValueError((pos, b[pos] // 16, block))
        b[pos] = val

    def component(x, z, id=55, m=0, col=10, y=0):
        put(x, y - 1, z, 35, col)
        put(x, y, z, id, m)

    def wire(x, z, dir=None, col=10, y=0):
        if dir is None:
            component(x, z, col=col, y=y)
        else:
            component(x, z, 93, dir, col, y)

    # The lever faces the operator. Lines have controlled attenuation after
    # their last repeater. On the minus board the B taps are complemented.
    taps = {3: 8, 1: 4, -1: 2, -3: 1} if op == "mul" else {5: 4, 3: 2, 1: 1, -1: 4, -3: 2, -5: 1}
    bus = 12 if op == "mul" else 16
    for x, w in taps.items():
        col = 9 if x > 0 else 1
        put(x, 0, -25, 159, col)
        put(x, 0, -26, 69, 4)
        put(x, 1, -25, 123)
        for z in range(-24, bus):
            if z == -24 and x < 0 and op == "sub":
                put(x, 0, z, 76, 3)
            else:
                wire(x, z, 2 if z in (-11, bus - 17 + w) else None, col=col)
    component(-6, bus, 76, 5)
    for x in range(-5, 14):
        if x % 2 == 1:
            component(x, bus, 149, 5 if x in taps else 1)
        else:
            put(x, 0, bus, 159, 10)
    put(14, 0, bus, 159, 10)
    for z in range(bus + 1, 18):
        if z % 2 == 1:
            component(14, z, 149, 2)
        else:
            put(14, 0, z, 159, 10)
    # Fifteen thresholds, decreased by one signal level per cell.
    glyph = ["abcdef", "bc", "abdeg", "abcdg", "bcfg", "acdfg", "acdefg", "abc", "abcdefg", "abcdfg"]
    outputs = {
        6: "t",
        4: "t" if op == "add" else "m",
        2: "f",
        0: "e",
        -2: "d",
        -5: "c",
        -7: "b",
        -9: "g",
        -11: "a",
    }
    if op == "sub":
        del outputs[6]
    if op == "mul":
        del outputs[4], outputs[6]
    for i in range(-1 if op == "mul" else 0, 15):
        z = 18 + 4 * i
        if i >= 0:
            put(14, 0, z, 159, 2)
        if 0 <= i < 14:
            wire(14, z + 1, col=2)
            wire(14, z + 2, col=2)
            component(14, z + 3, 149, 2, 2)
        if i >= 0:
            wire(13, z, 3, col=2)
            put(12, 0, z, 159, 2)
            wire(11, z, 3, col=2)
        else:
            component(11, z, 76, 5, 2)
        component(10, z, 149, 7, 2)
        if i > 0 or (i == 0 and op == "mul"):
            wire(12, z - 1, 0, 2)
            put(12, 0, z - 2, 159, 2)
            wire(11, z - 2, 3, 2)
            put(10, 0, z - 2, 159, 2)
            wire(10, z - 3, 0, 2)
        wire(9, z, 3, 2)
        put(8, 0, z, 159, 2)
        put(7, 0, z, 76, 2)
        ans = (14 if op == "add" else 7) - i
        if op == "mul":
            ans = ((14 - i) // 4) * ((14 - i) % 4)
        bits = glyph[abs(ans) % 10] + ("t" if ans >= 10 else "m" if ans < 0 else "")
        for x in range(6, -12, -1):
            wire(x, z, 3 if x == -4 else None, col=11)
            if outputs.get(x, "?") in bits:
                wire(x, z + 1, col=11)
                put(x, 0, z + 2, 159, 11)
                put(x, 1, z + 2, 76, 5)
    # One insulated collector for each segment. The long routes rise
    # independently before turning into the vertical seven-segment face.
    dest = {
        "a": (-2, 11, -4),
        "b": (-4, 9, -2),
        "c": (-4, 5, 0),
        "d": (-2, 3, 0),
        "e": (0, 5, 0),
        "f": (0, 9, 0),
        "g": (-2, 7, 1),
        "m": (4, 7, 0),
    }
    for x, bit in outputs.items():
        tx, h, bend = dest[bit] if bit != "t" else (4, 9 if x == 6 else 5, 0)
        col = 3 if x % 4 == 0 else 9
        for z in range(76, 11, -1):
            wire(x, z, 0 if z in (73, 61, 49, 37, 25, 13) else None, col=col, y=3)
        for z in range(11, bend - 1, -1):
            y = min(3 + 12 - z, h)
            rep = z == 3 or (x == -10 and z == 2)
            wire(x, z, 0 if rep else None, col=col, y=y)
        dx = 1 if tx > x else -1
        for xx in range(x + dx, tx + dx, dx):
            wire(xx, bend, 1 if x == -11 and xx == -6 else None, col=col, y=h)
        for z in range(bend - 1, -12, -1):
            wire(tx, z, 0 if z in ((-3, -11) if bit == "g" else (-7, -11)) else None, col=col, y=h)
        for n in [-1, 0, 1]:
            vert = bit in "bceft"
            pos = (tx + (0 if vert else n), h + (n if vert else 0), -12)
            put(*pos, 123)
            lamps[pos] = bit
    return {(x, y + Y, z): v for (x, y, z), v in b.items()}, {
        (x, y + Y, z): v for (x, y, z), v in lamps.items()
    }


def preset(op, initial):
    """Apply the simulator's settled switch, wire, lamp and comparator states."""
    board, lamps = circuit(op)
    signals = {}
    path = Path(__file__).with_name(f"{op}-{initial}.tsv")
    for line in path.read_text(encoding="ascii").splitlines()[1:]:
        x, y, z, state, strength = map(int, line.split())
        position = (x, y, z)
        if position not in board:
            raise ValueError(f"{op}: unknown component at {position}")
        board[position] = state
        if strength >= 0:
            signals[position] = strength
    for (x, y, z), state in board.items():
        yield x, y, z, state, signals.get((x, y, z), -1)
