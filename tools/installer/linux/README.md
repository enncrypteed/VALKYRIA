# VALKYRIA installer for Linux x86_64

## Install or update

Download the .run file, close VALKYRIA and open a terminal in the download directory. Use your regular desktop account.

    sh VALKYRIA-Setup-Linux-x86_64.run

Select VALKYRIA in your applications menu. The installer uses a graphical prompt if Zenity is available, otherwise it installs from the terminal. Use --launch to start the launcher immediately, or --yes to install without a prompt. The launcher handles the agreement and first-run setup. No sudo, PowerShell, curl, Java or Python is required for installation.

The program files live in ~/.local/opt/valkyria. For a terminal launch, run

    "$HOME/.local/opt/valkyria/current/valkyria"

To check the downloaded file against its adjacent checksum, run

    sha256sum -c VALKYRIA-Setup-Linux-x86_64.run.sha256

To test the embedded payload and launcher's client detection without installing, run

    sh VALKYRIA-Setup-Linux-x86_64.run --check

## Requirements

Use a glibc-based 64-bit x86 desktop with glibc 2.31 or newer, libgcc, ALSA, an X11 or Wayland session, libxkbcommon, OpenGL and Vulkan drivers. Standard GNU coreutils, sed, grep, tar and gzip unpack the installer. Install xdg-utils to open external links. The installer includes the X11 keyboard bridge for minimal desktops. It contains no account records, saved games, Minecraft archives or Java runtime. First sign-in and missing game assets require internet access.

## Remove

Close the client and launcher, then use

    sh VALKYRIA-Setup-Linux-x86_64.run --uninstall

This removes the installed application and its desktop entry. The launcher profile stays under $XDG_DATA_HOME/valkyria/.local (by default ~/.local/share/valkyria/.local). Your Minecraft data stays under ~/.minecraft.

## Rebuild on Debian or Ubuntu

Use a current stable Rust toolchain, Python 3.11 or newer, pkg-config, a C toolchain, libasound2-dev, libxkbcommon-x11-0 and libxcb-xkb1. From the source workspace run

    cargo build --locked --release -p valkyria-muninn -p valkyria-launcher --bin valkyria-launcher --bin valkyria-muninn
    python3 tools/installer/linux/build.py
    sh tools/installer/linux/smoke.sh dist/VALKYRIA-Setup-Linux-x86_64.run

The smoke test uses a disposable home and tests profile retention during update and uninstall. Use --bin to select another directory containing both Linux executables and --sysroot for a Debian amd64 tree containing the X11 bridge and its copyright notices. Use --out for another release directory.
