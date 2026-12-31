# VALKYRIA Setup

- [Linux x86_64](linux/README.md) includes the per-user installer, its build steps and a smoke test.
- [macOS on Apple Silicon and Intel](macos/README.md) covers the universal app and disk image.
- [Windows x64](#windows-x64) uses a graphical setup executable.

The launcher and client share the in-process HTTP library in `crates/valkyria-http`. Sign-in, server joins and downloads use ureq with rustls. The launcher and client do not require a PowerShell or curl executable at runtime. Setup packages do not contain Minecraft or account data.

Run the installed launcher with `--check-bundle` to check that it can start its bundled client and read its version without launching the GUI or signing in. The check creates the local settings directory if needed. The client also supports `--version`.

## Windows x64

The Windows x64 setup executable contains the main and relocation Windows Installer packages with one shared cabinet. It runs offline and reads the current launcher and client binaries from the build directory. It does not include Minecraft, saved profiles, login tokens, or a download service.

## Rebuild on Windows

Use Python 3.11 or later, the 64-bit .NET Framework 4.8 compiler and WPF assemblies, and WiX 5. Run these commands from Source with the Windows x64 Rust toolchain. The installer and the Python packaging step both run without PowerShell or curl. The optional installer test harness uses PowerShell.

~~~text
dotnet tool install wix --version 5.0.2 --tool-path target/installer/wix
cargo build --locked --release -p valkyria-launcher --bin valkyria-launcher -p valkyria-muninn --bin valkyria-muninn
python -B tools/installer/build.py --wix target/installer/wix/wix.exe --release-dir target/release --out ../Installers/Windows
~~~

The release command stages the executables and bundled notices under target/installer/payload. For an existing staged distribution, pass --client instead of --release-dir. The older defaults still read ../Build/Client and write ../Build/VALKYRIA-Setup.exe with a SHA-256 sidecar. Use --work to change the scratch directory. Each build embeds the nine languages, terms, license, privacy notice and agreement revision from valkyria-launcher. The build does not sign the installer. If signing a release, sign the payload binaries first and regenerate the sidecar after signing the final executable.

## Behavior

- Fresh installations default to the current user's LocalAppData\Programs\VALKYRIA. Browse opens the Windows folder picker. An empty folder or a folder containing only .local is used directly. Choosing a drive or a nonempty parent proposes a VALKYRIA subfolder. The final path is editable.
- Setup preselects the registered location on repeat runs. Selecting another folder moves only the program and selected shortcuts. Settings, accounts and playtime in .local stay at the original location. Setup preserves configuration already present at the destination.
- A same-folder reinstall of the primary product uses repair. Changing folders on that same build uses a different product code so Windows Installer replaces the old program files as part of the upgrade. Both packages use the same upgrade code. Keep VALKYRIA.cab beside either MSI when testing an extracted package.
- Desktop and Start menu shortcuts are optional. Setup leaves both optional counters unchecked on fresh installs. It sends no analytics itself.
- The installer saves a fresh launcher configuration only after the user checks the agreement box and Windows Installer succeeds. It never replaces an existing launcher configuration. If the launcher has no matching acknowledgment, it shows its own review.
- Use Windows Installed apps for removal. The .local directory and Minecraft game data stay in place.

## Checks

~~~powershell
$work = Join-Path $PWD 'target/installer'
python -B tools/installer/build.py --preview --work "$work"
New-Item -ItemType Directory -Force "$work/shots"
Start-Process -FilePath "$work/Preview.exe" -ArgumentList ('"{0}"' -f "$work/shots") -WindowStyle Hidden -Wait
./tools/installer/Test-Installer.ps1 -Wix "$work/wix/wix.exe" -Work "$work" -Client "$work/payload" -CheckBundle
~~~

The preview build contains no MSI and tests the UI in an isolated folder. The PowerShell check installs a temporary product with unique component, upgrade, product, registry and shortcut names. It verifies the executable hashes, Unicode installation path, shortcut targets, repair, relocation in both directions, and removal with a retained user-data marker. The optional -CheckBundle switch runs the installed launcher in verification mode. It checks the bundled game executable without entering the game or signing in.
