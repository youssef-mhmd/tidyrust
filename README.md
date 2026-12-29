# tidyrust

Cargo never cleans up after itself, so `target/` folders quietly fill the drive. tidyrust finds your
Rust projects, shows how much space their build folders use, and cleans the ones you pick.

## Install

With Rust, on any system:

```
cargo install --git https://github.com/youssef-mhmd/tidyrust
```

On Windows, with [Scoop](https://scoop.sh):

```
scoop bucket add tidyrust https://github.com/youssef-mhmd/tidyrust
scoop install tidyrust/tidyrust
```

Or get the zip from the [latest release](https://github.com/youssef-mhmd/tidyrust/releases/latest).

## Use

```
tidyrust                   # scan the current folder
tidyrust D:\07_Projects    # scan another one
tidyrust --list            # plain table, for scripts
tidyrust --update          # update to the latest release
tidyrust --version
```

| Key | |
|---|---|
| `↑` `↓` | move |
| `space`, `a` | select one, select all |
| `s` | sort by size, oldest build, or name |
| `c` | clean the selection, or the highlighted project |
| `r`, `q` | rescan, quit |

## Two ways to clean

- **Everything** removes the build folder. The next build starts from scratch, and release apps and
  installers in it are gone too, so the confirmation lists them.
- **Incremental cache only** keeps compiled dependencies. Only your own crates are rebuilt.

## What it will not do

- Delete anything before you press `y` on the confirmation.
- Touch a folder unless its `CACHEDIR.TAG` says Cargo created it. A build folder without that file is
  not listed.
- Follow links or junctions.
- Clean a project while Cargo is building it.

Files that are in use are skipped and reported. Cargo stores some files under two names (hard links),
and both are counted, so the space you get back can be a little less than shown.

## Updating

`tidyrust --update` looks for a newer release on GitHub and, if there is one, runs the update command
of whatever installed the app: Scoop, winget or Cargo. For a downloaded zip it shows the link. This is
the only time tidyrust goes online.

## Code

`find` locates projects, `measure` adds up sizes, `clean` is the only module that deletes. `app` holds
the state and reacts to keys, `ui` draws it, `worker` runs the slow parts on other threads,
and `update` finds and installs new releases.

## License

[Apache-2.0](LICENSE)
