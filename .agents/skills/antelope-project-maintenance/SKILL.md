---
name: antelope-project-maintenance
description: Maintain the Antelope for Linux project when implementing or completing project work, including its changelog, TODO, USB protocol documentation, GUI resource checks, and compact layout.
---

# Antelope project maintenance

Apply these project conventions whenever carrying out work in this repository. Preserve other people's uncommitted changes.

- Keep `changelog.md` concise and newest first, grouped under simple `YYYY-MM-DD` dates without times or time zones. Combine related changes into outcome-focused bullets; keep detailed validation and measurements in `DEVELOPMENT.md`.
- Before committing, put every `.pcap` capture in a ZIP archive and verify the archive; commit the ZIP rather than the raw `.pcap`. When migrating tracked captures, preserve the original bytes and update any code, tests and documentation that depend on their paths.
- Before a change is ready to commit, check `Todo.md` and remove an item only if that item is complete and its behavior has been verified. Preserve unfinished work, including incomplete subtasks. Do not commit unless requested.
- Whenever work reveals new information about the USB exchange protocol, update both `Technical.md` and `DEVELOPMENT.md` as appropriate. Distinguish captured facts from inferences and unknowns, and keep both documents consistent with the evidence.
- After every change, run the app and measure its CPU and RAM use, then report the measurements at the end and compare them with the previous recorded measurements. Prefer the safe `cargo run -p d8-gui -- --dry-run` preview when hardware is not needed. Record the build type, preview or hardware mode, idle or active workload, observation duration, CPU measure and resident memory (RSS), so comparisons are meaningful; keep concise dated measurements in `DEVELOPMENT.md`. Compare like-for-like runs and discuss whether changes make sense. If the app cannot be run or measured, state why and do not invent numbers. If no comparable earlier measurement exists, label the result as a baseline.
- Treat the GUI as a tool: use only as much space as it needs. Keep layouts compact while preserving legibility, clear controls, and usable interaction targets.

## Reusable GUI components

- Design the egui interface from reusable components, like a web component library. Every new drawing or control belongs in a named widget or rendering function; views compose components and handle application actions rather than copying their artwork.
- Define Small, Medium and Large variants centrally. Condensed, Regular and Comfortable layouts select those defaults respectively. Explicit compact or prominent overrides are allowed when the context needs them, using the same presets instead of local pixel constants. Include buttons, source drawings with their channel numbers, labels, rotary controls, faders and meters.
- One control has one implementation everywhere: a mute button is the same component in a mix, Matrix or AuraVerb. A smaller presentation uses its size prop. Split a component only when its structure or interaction is substantially different; share semantic colours and state rules across related components.
- Pan, send, gain and parameter rotaries share one renderer and interaction path. Use straightforward modes/branches for range, arc origin (centre-out or minimum-to-maximum), labels, units and reset behavior; do not introduce a general formatting framework when a small mode switch is clearer.
- Components accept the size preset, optional colour override (otherwise theme colour), enabled/known state and common opacity/saturation treatment. Keep state preservation, keyboard/drag/wheel behavior and appearance consistent. Centralize semantic colours, including bright pink for reverb sends.
- When changing an existing control, update the shared component and check its other uses. Relevant regression checks should cover alignment, sizes, interaction and write-free rendering; avoid tests that merely duplicate styling code.
