# tidyrust design

Status: approved 2026-12-29

## Why
Cargo never cleans `target/`. AI-assisted coding builds constantly and creates git worktrees, each
with its own `target/`, so the drive fills unnoticed. tidyrust shows where the space went and frees it.

## Goals
- `tidyrust [PATH]` (default: current folder) lists the Rust projects under PATH in a terminal UI.
- One row per project, with size and time of last build. Worktrees and other nested projects are
  shown under their parent. Rows appear first; sizes fill in as they are measured.
- Clean the selected projects in one of two modes, chosen on the confirmation screen:
  - **Everything**: the whole build folder.
  - **Incremental cache only**: compiled dependencies stay.
- The confirmation lists each project, the space to be freed, and built apps/installers that would go.
- A debug / release / incremental breakdown for the highlighted project.

## Never
- Delete source, or any folder Cargo did not mark as its own.
- Delete without confirmation.
- Clean a project that is being built.

## Non-goals
Cleaning `~/.cargo` or `~/.rustup`, other languages, scheduled cleaning, config files.

## Approaches
1. **Terminal UI with `ratatui` (picked).** Browse, select and clean in one place.
2. Plain CLI with flags. Less code, but selecting projects is clumsy.
3. Use `kondo` or `cargo-clean-all`. No work, but the user wants to build their own.

## Builder's calls
- A build folder is one whose `CACHEDIR.TAG` says Cargo created it, whatever the folder's name.
- A nested `Cargo.toml` is its own row only if it has its own build folder or `.git`; otherwise it
  is a workspace member.
- Hidden folders are scanned. `.git`, `node_modules` and links are not entered.
- Delete directly rather than through `cargo clean`: this gives progress, continues past files that
  are in use, and allows incremental-only cleaning.
- `tidyrust --list` prints a plain table, for scripts and pipes.

## Steps
1. Find projects and print sizes. 2. Interactive list. 3. Full clean with confirmation.
4. Incremental-only clean and breakdown. Each step works and is committed.
