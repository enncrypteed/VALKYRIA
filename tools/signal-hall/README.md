# Signal Hall

Build a Minecraft Java 1.8.9 world with three working redstone calculators. The machines run on redstone alone. Python is only needed to create the save.

From the repository root, run the following in PowerShell with Python 3.11 or newer. The generator creates a new folder and refuses to overwrite an existing world.

```powershell
python -m pip install numpy nbtlib
python tools/signal-hall/generate.py "$env:APPDATA\.minecraft\saves\Signal Hall"
```

Open **Signal Hall** in Singleplayer. Slot 2 contains the guidebook. Use an empty hand to right-click the levers. Add the values of the lit switches on each side to read your two inputs. Give the lamps about five seconds to settle.

| Console | Inputs | Starting example |
| --- | --- | --- |
| Blue · addition | 0–7 each | 5 + 7 = 12 |
| Violet · subtraction | 0–7 each | 2 − 5 = −3 |
| Orange · multiplication | 0–3 each | 3 × 3 = 9 |

Try switching off the leftmost 4 on the blue console. The result should change from 12 to 8. Double-tap Space to fly behind the display and follow the wiring.

## How it works

The signal strength depends on the distance from each repeater. Comparators subtract those weights from a reference signal. The subtraction board inverts the second bank. The multiplier uses a four-bit address to select a product from 16 possible pairs. A row of torches for each result drives the seven-segment lamps.

The TSV files hold the settled initial component states for the three examples. Their filenames include the starting lever mask. If you change the circuit, check these initial states before distributing a new world.
