# VALKYRIA

VALKYRIA is a launcher and client for **Minecraft Java Edition 1.8.9**. Both are written in Rust. We call the client **Muninn**.

[Download the launcher](https://valkclient.com/) · [Join us on Discord](https://discord.gg/valkyria)

## Make it yours

Press **Right Shift** in a world to open the mod menu. You can keep a separate profile for each way you play. Maybe you want keystrokes, CPS and ping for Bed Wars, but just a clock and coordinates in survival.

- **Set up your HUD.** Open **Edit HUD** and drag a widget into place. Hold **Ctrl** and click several widgets to move them together. Press **P** to preview the layout or **Ctrl + Z** to undo a change.
- **Turn down one sound.** If you like the rain but hate the thunder, open **Individual sounds** in the sound settings and search for `Thunder`. You can preview it and adjust its volume without touching the rain.
- **Pick a cape.** All 179 capes are available in the launcher and in the in-game wardrobe. You can also import your own design for local use.
- **Explore Radio.** Search for a city or zoom into a group of stations. The [map](docs/Radio-map.md) works offline. Listening requires an internet connection.

## Signal Hall

[Generate a redstone calculator world](tools/signal-hall/) for Singleplayer. The blue console starts at 5 + 7. Flip the leftmost 4 off and watch the answer change to 8.

## Install

Choose your platform on [valkclient.com](https://valkclient.com/#get) or download a [GitHub release](https://github.com/enncrypteed/VALKYRIA/releases/latest).

- **Windows x64** — Run the setup EXE and choose an installation folder.
- **Linux x86_64** — Run `sh VALKYRIA-Setup-Linux-x86_64.run` from the download folder as your normal user.
- **macOS 12 or later** — The universal preview supports Intel and Apple Silicon. Drag VALKYRIA into Applications. The app is ad hoc signed and has not been notarized.

The launcher and client handle HTTPS internally with ureq and rustls. The [installer guide](tools/installer/) covers building and testing each package.

## Build on Windows

Install [Rust](https://rustup.rs/) and a native linker. We tested the 64-bit GNU toolchain with MinGW-w64 and `windres` for the app icons.

From the repository folder, run the following commands in a terminal.

```powershell
cargo build --locked --profile fast
.\target\fast\valkyria-launcher.exe
```

The build puts both programs in `target\fast`. If you move the launcher, take `valkyria-muninn.exe` with it.

Sign in with a Microsoft account that owns Minecraft Java Edition. The launcher checks for 1.8.9 and downloads any missing game files on first launch.

## Found a bug?

Tell us on [Discord](https://discord.gg/valkyria) what you were doing, what happened and whether you can make it happen again. For an FPS drop, include your graphics card and what was on screen. “It drops when I look at a crowd of rabbits” gives us a scene we can test.

## License

You can build and change VALKYRIA for personal, non-commercial use. Keep your changes private. If a friend wants a copy, send them the [official download link](https://valkclient.com/).

[Personal Use License](LICENSE) · [Лицензия на русском](LICENSE.ru.txt)

VALKYRIA is an independent project. Mojang and Microsoft have no affiliation with it.
