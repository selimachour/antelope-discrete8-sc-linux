# Local Antelope FX references

Pinned offline reference copies, saved on 2026-12-04. These are research inputs; the app does not load or execute them. The root [fx_catalog.json](../../fx_catalog.json) and [Technical.md](../../Technical.md) remain our separately maintained D8 findings. Nothing here automatically validates a parameter encoding, effect ID, pool size, query or model mapping for USB `23e5:a2b4`.

## Find an effect

- [index.json](index.json) lists all 80 upstream FX profiles, their categories, control counts, implementation models and upstream status.
- [FX profiles](upstream/Antelope-Ctl/profiles/afx/README.md) describe the profile collection and its evidence limitations. Individual JSONs contain the original controls/encodings/notes, with varying completeness.
- [ClearQ / EQ](upstream/Antelope-Ctl/profiles/afx/eq.json) is the starting point for our current effect work. Its per-band write shape matches our local ClearQ captures; the different readback forms remain model-specific leads, not a D8 reader contract. See Technical.md sections 23/35.
- [Orion EQ observations](upstream/Antelope-Ctl/docs/orion-afx-eq.md), [dynamics](upstream/Antelope-Ctl/docs/orion-afx-power-dynamics.md), [modulation](upstream/Antelope-Ctl/docs/orion-afx-modulation.md) and the other `docs/orion-afx-*` files retain detailed field/range/evidence notes.
- [Discrete4 wire schema](upstream/AntelopeControl/devices/discrete4/report_format.json) includes SET and GET field definitions for many effects. [FX protocol metadata](upstream/AntelopeControl/crates/ac-ui/ui/assets/afx-protocol-map.js), [stock metadata](upstream/AntelopeControl/crates/ac-ui/ui/assets/afx-stock-catalog.js) and [AFX meter metadata](upstream/AntelopeControl/crates/ac-ui/ui/assets/afx-meter-catalog.js) are unchanged upstream data/reference files. They are not registered as app assets or run by our tooling.
- [AuraVerb metadata](upstream/AntelopeControl/crates/ac-ui/ui/assets/reverb-catalog.js) and [link/send/return identities](upstream/AntelopeControl/devices/discrete4/link_reverb_map_1.9.22.json) complement the pending D8 captures. Output labels, enums, ranges and routing vary by device.
- [Protocol reference](upstream/Antelope-Ctl/PROTOCOL.md), [Orion profile](upstream/Antelope-Ctl/profiles/orion_studio_sc.json) and the sibling device profiles provide context and bounds. Discrete8 **Pro** is not our Discrete8 SC; a similar product name is not a validation.

## Provenance, verification and licenses

[manifest.json](manifest.json) records 114 unchanged source files, each with URL, commit, size, SHA-256, Git blob SHA-1 and license. Copies were verified against the pinned Git tree, not merely downloaded under a branch name:

- [bayanisms/AntelopeControl](https://github.com/bayanisms/AntelopeControl/tree/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d), commit `06ae61c3bb6db0dca9e90f560487cf0a2c00a02d`. Its original [MIT license](upstream/AntelopeControl/LICENSE) and [third-party notices](upstream/AntelopeControl/THIRD_PARTY_NOTICES.md) are included.
- [diafebus/Antelope-Ctl](https://github.com/diafebus/Antelope-Ctl/tree/4b5a76e627f2240188e4294869cc7af717a971bf), commit `4b5a76e627f2240188e4294869cc7af717a971bf`. Its [profiles license](upstream/Antelope-Ctl/profiles/LICENSE) is MIT; engine/docs use [GPL-3.0-or-later](upstream/Antelope-Ctl/LICENSE). These licenses apply to the copied files, not automatically to the rest of this project.

From the project root, run `python3 analysis/external_repositories/verify_fx_references.py` to verify every file and the index without network access. Keep `upstream/` byte-identical; put D8 annotations in our own documentation/catalog. Future refreshes should explicitly pin a new commit, retain attribution/licenses, rebuild the index and review the changes before using any new wire definitions.

No vendor executables, compiled modules, audio binaries, capture archives, device serial dumps or credentials were downloaded for this snapshot. No external code was executed and no device commands were sent.

This is a selected reference snapshot rather than a complete checkout. For upstream links outside the included subset, use the file’s source URL from the manifest.
