---
name: antelope-project-maintenance
description: Maintain the Antelope for Linux project when implementing or completing project work, including its changelog, TODO, USB protocol documentation, GUI resource checks, and compact layout.
---

# Antelope project maintenance

Apply these project conventions whenever carrying out work in this repository. Preserve other people's uncommitted changes.

- After each accomplished piece of work, add a concise entry to `changelog.md` at the top, with a local date, time and time zone. Keep entries newest first and describe outcomes, not a detailed transcript.
- Before committing, put every `.pcap` capture in a ZIP archive and verify the archive; commit the ZIP rather than the raw `.pcap`. When migrating tracked captures, preserve the original bytes and update any code, tests and documentation that depend on their paths.
- Before a change is ready to commit, check `Todo.md` and remove an item only if that item is complete and its behavior has been verified. Preserve unfinished work, including incomplete subtasks. Do not commit unless requested.
- Whenever work reveals new information about the USB exchange protocol, update both `Technical.md` and `DEVELOPMENT.md` as appropriate. Distinguish captured facts from inferences and unknowns, and keep both documents consistent with the evidence.
- After every change, run the app and measure its CPU and RAM use, then report the measurements at the end and compare them with the previous recorded measurements. Prefer the safe `cargo run -p d8-gui -- --dry-run` preview when hardware is not needed. Record the build type, preview or hardware mode, idle or active workload, observation duration, CPU measure and resident memory (RSS), so comparisons are meaningful; keep concise dated measurements in `DEVELOPMENT.md`. Compare like-for-like runs and discuss whether changes make sense. If the app cannot be run or measured, state why and do not invent numbers. If no comparable earlier measurement exists, label the result as a baseline.
- Treat the GUI as a tool: use only as much space as it needs. Keep layouts compact while preserving legibility, clear controls, and usable interaction targets.
