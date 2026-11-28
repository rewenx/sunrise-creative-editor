# Sunrise Creative Editor

Install the single **Sunrise Creative Editor** `.smod` in a Creative
profile on Sunrise Dev `dev-2026-11-26-ba1f24e`. It includes the Orb
and the integrated single-player editor.

## The Orb

A new single-player Creative world starts with the **Orb of Creation**.
Run `/sce remote` or `/sce r` in Creative to get it in an existing world.
Hold it in your main hand. Left-click to choose corner A, Shift-left-click to
choose B, and Shift-right-click to clear the selection. Right-click to open
the panel. Aim at a selected face or corner and press R to resize the
selection. Press R again to finish.

- **Fill** replaces the checked block types with a block or gradient in
  one step. Use Randomness 1 for straight gradient bands, 5 for blended
  edges, or 10 for an even random mix. Each gradient remembers its setting.
  Click the texture tiles to choose which blocks are replaced. Solid fill searches
  anywhere in a block ID. You can set properties explicitly or preserve compatible
  properties from each original block.
- **Clipboard** copies, saves, opens, and places schematics. Cmd+C and
  Cmd+V on Mac, or Ctrl+C and Ctrl+V elsewhere, copy and begin free placement.
  Paste on A or B anchors above that block. **Change selection to pasted**
  selects the pasted area when the world edit succeeds.
- **Primitives** makes a spheroid, cuboid, cylinder, pyramid, cone, dome,
  torus, or wedge.
  Set **All** to size all three axes at once, or type each dimension separately.
  **Solid** accepts full blocks and Air. The Fill tab can use partial blocks.
  **Hollow** keeps the exterior shell and clears the interior. Air previews
  trace the shape's perimeter in pulsing red when it overlaps blocks to erase.
  The outline is visible through solid terrain.
  **Make Wand** saves the shape, dimensions, and fill to a reusable item.
  Its tooltip shows the block or gradient preset name. Solid Air creates a
  **Voiding Wand**, named for its shape.
- **View Settings** saves Nightvision, the selection colors, and one of six
  Orb palettes locally. Selection colors support presets and hex codes.
  Nightvision uses Sunrise's single-player fullbrightness.
- **Hotkeys** shows editable shortcuts, including undo and redo.

While setting a placement, aim at a block in a loaded chunk up to 200 blocks
away. Move and fly with your usual controls. T locks or releases the anchor.
R rotates around Y, Shift+R rotates around X, and Alt+R (Option+R on Mac)
rotates around Z. M mirrors and I turns the build upside down. Blocks keep a
valid state when Minecraft has no matching rotated state. In free placement,
the arrow keys nudge relative to the direction you face. The scroll wheel
nudges vertically. Cmd+P on Mac or Ctrl+P elsewhere applies
the placement, and Escape exits placement.

With a wand held, right-click to preview and right-click again to place.
Shift-left-click shrinks each dimension and Shift-right-click grows it.
Rotate, mirror, invert, and cancel are available during the wand preview.

Select a row or column of at least two blocks and run
`/sce gradient add <name>` to save a preset. Use
`/sce gradient remove <name>` to remove it.

## Compatibility

SCE reads and writes Sponge v3 schematics and reads Litematica versions
5–7. It writes Litematica v7. Files preserve basic sign text, dye, glow,
and banner patterns. Other block entities, entities, and biomes are omitted.
Players can open the existing schematic guide with `/sce guide`.

For authorized multiplayer editing, install the same SCE package on the
server. The owner must opt in by writing `true` to the world's
`sunrise-mod-data/sce-orb/allow-remote.txt`. Remote editors need OP level 2.
World placement requires Creative mode or operator permissions.

Version 1.0.0 targets [Sunrise Dev `dev-2026-11-26-ba1f24e`](https://github.com/sunrise-org/sunrise/releases/tag/dev-2026-11-26-ba1f24e) and the
[matching SDK](https://github.com/sunrise-org/sunrise/releases/tag/sdk-ba1f24e4ad41246b558230aa665539dc768b1287). Run `scripts/build-packages.sh` to build the standalone archive under
`client/target/sunrise-mod/`.

The SCE source, Orb and wand sprites, and mod icon use the [MIT License](LICENSE).
See [LICENSING.md](LICENSING.md) for their provenance.
