# Sunrise Creative Editor

## Repository

This is the public, MIT-licensed edition at `rewenx/sunrise-creative-editor`.
It packages the Orb of Creation, Creative edits, and schematic tools into
one Sunrise native mod.

## Version and development

Version 1.1.1 targets the November 20, 2026 Sunrise Nightly and matches
the SDK at `94256510f74e6843754e0a93fd9e4da7e45b1056`.
Build with `scripts/build-packages.sh` and the matching Sunrise SDK.
Run Rust unit tests in `client/` with the matching SDK installed.
Use an isolated Sunrise profile and a disposable Creative world for the
offscreen smoke checks. The harness accepts the native image, prepared
resources, and evidence folder as arguments.

## Repository layout and releases

`client/` holds the mod packaging manifest, Rust code, licensed artwork,
and listing screenshots. Main is the default branch. Release tags use
`sunrise_creative_editor/v<version>` and trigger Sunrise's reusable signing
workflow. The registry reviews the published package and listing bundle.
The Smooth Quartz and Rainbow Concrete torus screenshots are consecutive
in `client/page.toml`.
For rollback, reinstall the signed package from the previous release
that fits the active game build.

## Editing and multiplayer

The Orb, hotkeys, and `/sce` commands share the editing workflow. Version
1.1.1 includes Cut, Move, Stack, clipboard wands, exact-state and surface
filters, weighted mixes, the radial menu, and double-slash command prefill.
Remote editing uses version 5 of the edit protocol. Use matching SCE packages
on the client and server for authorized multiplayer editing.
