# Releasing

How a version of Piko Wallpaper goes from the repository to users.

## Before tagging

1. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
   `cargo test --workspace` pass. In `apps/desktop`: `pnpm check` passes. The same cargo
   checks pass in `apps/desktop/src-tauri`, which is a workspace of its own.
2. The version is the same in three places: `[workspace.package] version` in the root
   `Cargo.toml`, `version` in `apps/desktop/src-tauri/tauri.conf.json` and
   `apps/desktop/src-tauri/Cargo.toml`, and `version` in `apps/desktop/package.json`.
3. `CHANGELOG.md` has a section for the version, with the release date filled in.
4. Run the manual checks below on a real machine. They cover what automated tests cannot.

### Manual checks

Install the freshly built installer, then:

- The app opens, starts the engine by itself and lists the bundled wallpapers.
- Set a shader, a video and an image; each appears behind the desktop icons.
- Drag a wallpaper from the library onto a display.
- Maximize a window on a display: its wallpaper pauses, and resumes when the window goes away.
- Drag the app window by its top edge, resize it, and use minimize, maximize and close.
- Close the app: wallpapers keep running. Use the tray icon to pause, reopen and quit.
- Restart Explorer (Task Manager, "Windows Explorer", Restart): wallpapers come back within
  a couple of seconds.
- Unplug or disable a display, then bring it back: the remaining displays keep their
  wallpapers and the returning one gets its wallpaper again.
- Lock the session and unlock it.
- Install the new version over the previous one without uninstalling first.
- Uninstall: the engine stops, the files and the Start menu entry are gone.

## Building a release

Releases are built by GitHub Actions. Pushing a tag `vX.Y.Z` runs
`.github/workflows/release.yml`, which builds the installer and attaches it, with its SHA-256
checksum, to a draft GitHub release. Review the draft, paste the changelog section into it and
publish.

The draft also carries `latest.json` and a `.sig` file. Installed copies of the app read
`latest.json` from the newest published release to find out that an update exists, so
publishing the draft is what offers the version to everyone. A draft or a pre-release is not
offered.

To build the same installer locally:

```sh
cd apps/desktop
pnpm install
pnpm tauri build
```

A local build is not signed for the updater. That only matters for a build you intend to
publish; see the next section.

The result is `apps/desktop/src-tauri/target/release/bundle/nsis/Piko Wallpaper_X.Y.Z_x64-setup.exe`.
It contains the app, the engine and the CLI.

## The update key

The app only installs an update whose signature matches the public key in
`plugins.updater.pubkey` of `tauri.conf.json`. The private half is the repository secret
`TAURI_SIGNING_PRIVATE_KEY`, and the release workflow signs with it by building with
`--config src-tauri/tauri.release.conf.json`.

Keep a copy of the private key somewhere safe outside the repository. If it is lost, no
installed copy can be updated any more: users would have to download a new installer by
hand. If it leaks, replace the pair with `pnpm tauri signer generate`, and note that copies
with the old public key will not accept the new signatures either.

This key is separate from Windows code signing below. It protects updates; it does nothing
about SmartScreen.

Manual check for a release: install the previous version, publish the new one, open
Settings, press "Check now" and then "Update and restart". The app closes, the installer
runs without questions, and the app comes back on the new version with the wallpaper
showing.

## Code signing

Releases are not signed yet. Without a signature, Windows SmartScreen warns users, and
antivirus products are more likely to flag the engine.

Options, in order of preference for this project:

1. **SignPath Foundation**: free code signing for open-source projects. It needs an
   application (the project must be public, with a clear licence and build from source in
   CI), and their approval takes time, so apply early. Signing then happens in the release
   workflow through their GitHub Action.
2. **Azure Artifact Signing** (formerly Trusted Signing): paid, per month. Check whether it is
   available to individuals in your country before choosing it.
3. A code-signing certificate from a certificate authority: the most expensive option, and
   new certificates still have to build SmartScreen reputation.

Once a certificate is available, Tauri signs the app, the sidecars and the installer when
`bundle.windows.signCommand` (or `certificateThumbprint`) is set in `tauri.conf.json`.

## winget

After a release is published, submit a manifest to
[microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) with
`wingetcreate new <installer URL>`. The installer supports silent installation with `/S`,
which winget uses. Later releases are updated with `wingetcreate update`.
