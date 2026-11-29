# Sunrise Creative Editor

> **Versioning Note**
>
> SCE will stay on Sunrise Nightly `9425651` for the time being. It will
> follow `stable` releases once they begin to appear. You are welcome to
> port it to the version you are working on if you need its functionality
> for your dev and design work!

**Sunrise Creative Editor (SCE)** adds world editing, schematics, and reusable
building wands to Sunrise Creative mode. The **Orb of Creation** is the item
you hold to select block regions and open the in-game editor. Install the
single `.smod` in a Creative profile to use the single-player editor.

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

## New in 1.1.1

- In **Clipboard**, use **Cut** to put the selection on the clipboard and clear
  the source. **Move** starts a placement preview and clears the source on
  Apply. Both are undoable. Cut, Move, and Stack use the Copy options.
- **Stack** repeats an area edge to edge. Choose the number of additional
  copies and a direction, then check the preview before applying.
- **Make Wand** in the Paste column saves the current clipboard to a reusable
  wand. Its build stays in the profile's schematics library. Right-click to
  preview and right-click again to place. Clipboard wands keep the saved size.
- In **Replacing**, **Match exact states** shows individual block variants.
  **Exposed surfaces** only matches blocks with air touching a face. In
  **Fill With**, **Weighted mix** accepts up to six blocks with relative weights.
- Hold **G** while holding the Orb. Aim the cursor at Cut, Copy, Stack, or Paste
  and release G to choose. Releasing in the center closes the menu. Double-tap
  **/** to start a command with `/sce ` in the chat box.
- **Command and hotkey parity** lets you run editing actions from the Orb, a
  `/sce` command, or a shortcut. Find and rebind shortcuts under **Hotkeys**.
  Start with `/sce cut` (Cmd/Ctrl+X), `/sce move` (Cmd/Ctrl+Shift+M), or
  `/sce stack 3 up` (Cmd/Ctrl+Shift+S opens Stack options). Try
  `/sce wand clipboard`, `/sce filter states`, `/sce filter exposed`, and
  `/sce mix 70%stone,30%andesite`. Use `/sce apply` to run Fill and `/sce place`
  to confirm a placement. Right-click the Orb during a preview to open placement
  controls such as rotation, mirroring, and nudging.

## Background

I originally made SCE for myself while I was developing another mod. It grew
larger and more complex, so I decided to release it as a standalone mod itself.
It was obviously inspired by other creative editing tools like WorldEdit,
Axiom, and Litematica. The features I included in SCE are biased by the
functions I personally used most in those mods, so it may be missing ones you
liked. Feel free to [make an issue](https://github.com/rewenx/sunrise-creative-editor/issues/new)
with suggestions on what should be added.

## Compatibility

SCE reads and writes Sponge v3 schematics and reads Litematica versions
5–7. It writes Litematica v7. Files preserve basic sign text, dye, glow,
and banner patterns. Other block entities, entities, and biomes are omitted.
Players can open the existing schematic guide with `/sce guide`.
Older schematics import when their block states still exist in Minecraft
26.3. Older sign or banner formats may lose unsupported details. Placement
previews on this Nightly show translucent shapes tinted by block color.

For authorized multiplayer editing, install the same SCE package on the
server. The owner must opt in by writing `true` to the world's
`sunrise-mod-data/sce-orb/allow-remote.txt`. Remote editors need OP level 2.
World placement requires Creative mode or operator permissions.

Version 1.1.1 targets Sunrise Nightly from November 20, 2026 (`9425651`), for
Minecraft 26.3. Run `scripts/build-packages.sh` with the matching SDK to build
the standalone archive under `client/target/sunrise-mod/`.
[Sunrise build source](https://github.com/sunrise-org/sunrise/commit/94256510f74e6843754e0a93fd9e4da7e45b1056) · [Matching SDK](https://github.com/sunrise-org/sunrise/releases/tag/sdk-94256510f74e6843754e0a93fd9e4da7e45b1056)

The SCE source, Orb and wand sprites, and mod icon use the [MIT License](LICENSE).
See [LICENSING.md](LICENSING.md) for their provenance.
