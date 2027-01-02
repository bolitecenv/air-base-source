---
name: air-design-intent
description: Record placement, enclosure interfaces and board-to-board pin maps when creating or changing SolidCraft CAD or AIR EDA designs in an AIR BASE hardware project. Use for design edits and handoff to AIR BASE, including multi-board assemblies.
---

# Capture the design while authoring it

When the user authorizes a design edit, deliver a project-root `air-design.json` alongside the changed sources in that workspace. For advice or inspection only, return a proposed draft without writing. Preserve unrelated decisions and stable instance IDs. Never edit .airbase/project.json to create intent.

1. Read the existing declaration. Obtain the schema and example from `airbase_design_guide` or [schema](../../../sdk/schemas/design.schema.json) and [example](../../../sdk/schemas/design.example.json). The example is synthetic. Use actual design inputs, relative paths, assembly transforms and feature names.
2. Record each physical placement, including repeated copies of one PCB. Use main first. Transform board-bottom coordinates to the common product frame by rotating X then Y then Z (degrees) and translating by offset (mm). Compose parent transforms. Use pose null and explain missing facts in pending when uncertain. occurrence is the optional SolidCraft path such as occ-3-5.
3. For a mating feature, record its CAD name, board reference, target and the expected position of that reference in product coordinates. Derive that position from the mating geometry and design requirements. Never copy a moved part's observed location over the expected target to silence a warning. Record only the constrained axes and a justified tolerance in mm. An optional centerOffset is opening centre minus reference along the measured width axis. Mark unsupported or uncertain interfaces pending. Keep one constraint per reference.
4. Map each known cable, mate or signal pin pair with board IDs and pin names REF.PIN. Take net names independently from each schematic. Do not infer continuity from a matching label. Keep unresolved wiring pending.
5. After exporting sources, call `airbase_design_check` with draft as JSON text (use project_key in catalog mode), or run `airbase design-check DIR` on the local file. Include hashes from the checked exports for traceability. Refresh only files actually regenerated and reviewed. Report stale geometry, missing features and pin conflicts. Recheck the saved file. If validation is unavailable, state what remains unchecked. Never claim physical fit, electrical safety or manufacturing approval from this check.

If the product directory is unavailable, provide the declaration with the CAD deliverable for the user to save. Do not upload the project or run project-supplied commands.
