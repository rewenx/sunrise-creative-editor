# Source and asset provenance

The project owner selected MIT for the standalone source and supplied artwork.
The text that ships in the package is in [client/LICENSE](client/LICENSE).

- The state-transfer and gradient logic derives from the
  project's original private Sunrise Creative Editor. The standalone GUI,
  schematic reader and writer, and integrated edit handling were written for this
  project.
- [WorldEdit](https://enginehub.org/worldedit/),
  [Axiom](https://axiomdocs.moulberry.com/), and
  [Litematica](https://github.com/sakura-ryoko/litematica) informed the feature
  design and interoperability. The package contains no code or assets from
  those mods. Sponge v3 reads and writes follow the
  [published format](https://github.com/SpongePowered/Schematic-Specification/blob/master/versions/schematic-3.md).
- The Orb of Creation uses the texture supplied by the project owner from
  the original Sunrise Creative Editor at
  `assets/sunrise_creative_editor/textures/item/orb_of_creative_building.png`.
  The package includes that texture unchanged. The item carrier and
  ghost block models come from the running game.
- The ten primitive wand sprites are the textures selected by the project
  owner from `Minecraft Assets/Items to Review`. The native package includes
  their original PNG bytes with namespaced item model references.
- The registry icon is the owner's `sce_modpack_icon.png`, shipped in the
  package as `client/icon.png` using the supplied PNG bytes.
- The Cargo lockfile lists dependencies fetched by the build. The `.smod`
  ships SCE code and artwork. Sunrise SDK and Cargo dependency sources keep
  their own licenses.
