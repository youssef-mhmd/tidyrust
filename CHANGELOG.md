# Changelog

## 0.2.0

- `tidyrust --update` updates to the latest release, using Scoop, winget or Cargo, whichever installed it.

## 0.1.0

The first release.

- Finds the Rust projects in a folder, including worktrees in hidden folders, and shows how much space their build folders use and when they were last built.
- Cleans the projects you pick: everything, or only the incremental cache so compiled dependencies stay.
- Asks before deleting, and lists the built apps and installers that would go too.
- Only touches folders Cargo created, never follows links, and skips projects that are being built.
- `tidyrust --list` prints a plain table for scripts.
