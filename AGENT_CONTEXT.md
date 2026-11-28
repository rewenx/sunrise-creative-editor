# Sunrise Creative Editor

## Repository

This is the public, MIT-licensed edition at `rewenx/sunrise-creative-editor`.
It packages the Orb of Creation, Creative edits, and schematic tools into
one Sunrise native mod.

## Version and development

Version 1.0.1 targets Sunrise Dev `dev-2026-11-26-ba1f24e` with SDK
`ba1f24e4ad41246b558230aa665539dc768b1287`.
Build with `scripts/build-packages.sh` using the matching Sunrise mod tool.
Run Rust unit tests in `client/` with the matching SDK installed.
Use an isolated Sunrise profile and a disposable Creative world for the
offscreen smoke checks. The harness accepts the native image, prepared
resources, and evidence folder as arguments.

## Repository layout and releases

`client/` holds the mod packaging manifest, Rust code, licensed artwork,
and listing screenshots. Main is the default branch. Release tags use
`sunrise_creative_editor/v<version>` and trigger Sunrise's reusable signing
workflow. The registry reviews the published package and listing bundle.
Version 1.0.1 updates the listing gallery. The Smooth Quartz and Rainbow
Concrete torus screenshots are consecutive in `client/page.toml`.
For rollback, reinstall the signed package from the previous release
that fits the active game build.

## Current Version
Current version: 1.0.1
