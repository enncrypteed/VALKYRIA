# VALKYRIA for macOS

Open the DMG and drag VALKYRIA into Applications. Launch the copy in Applications. The universal app includes the launcher and Muninn for Apple Silicon and Intel Macs running macOS 12 or later. It defaults to Metal.

Settings live in `~/Library/Application Support/VALKYRIA/.local`. Game files use `~/Library/Application Support/minecraft`. Replacing the app preserves both directories. To remove the app, move VALKYRIA.app to Trash. Keep the game files if other launchers still need them.

## Build and test

On a Mac with Xcode command line tools and stable Rust, run the following from the workspace root.

~~~sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash tools/installer/macos/build.sh
~~~

By default the image and its SHA-256 file go in `../Installers/macOS`. Supply an absolute output directory as the first argument to change it. The build uses Cargo’s locked fast profile, packages only the two executables and bundled resources, and signs the app ad hoc. It does not publish or notarize anything. Gatekeeper can block downloaded copies. Public distribution requires a separate Developer ID signing and notarization step.

The build mounts the DMG read-only, checks the universal slices, bundle signatures and Applications link, then runs the launcher’s bundle check with a temporary home. To test an existing image on a Mac, run

~~~sh
bash tools/installer/macos/verify.sh ../Installers/macOS/VALKYRIA-macOS-universal.dmg
~~~

The bundle check runs the client version probe on the host architecture. For a release, also test the GUI, sign-in, assets and a multiplayer connection on each architecture.
