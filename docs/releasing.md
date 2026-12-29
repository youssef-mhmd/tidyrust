# Releasing

1. Raise `version` in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`.
2. Describe the changes in `CHANGELOG.md` under a heading with the version, such as `## 0.2.0`. This
   becomes the text of the GitHub release. Without it, the release lists the commits instead.
3. Commit, and wait for CI to pass.
4. Tag and push:

   ```
   git tag v0.2.0
   git push origin main v0.2.0
   ```

The [Release workflow](../.github/workflows/release.yml) then publishes the GitHub release and updates:

| | How | Live |
|---|---|---|
| Scoop | commits the new version to `bucket/tidyrust.json` | right away |
| crates.io | `cargo publish` | right away |
| winget | opens a pull request at microsoft/winget-pkgs | once Microsoft merges it |

If one of them fails, fix the cause and use *Actions → Release → Run workflow* with the same tag.
Packages that are already up to date are left alone.

The Scoop update is a commit on `main`, so run `git pull` before you carry on working.

## One-time setup

**crates.io.** The first version has to be published by hand: `cargo login`, then `cargo publish`.
After that, on crates.io open tidyrust → Settings → Trusted Publishing → Add → GitHub:

| Field | Value |
|---|---|
| Repository owner | `youssef-mhmd` |
| Repository name | `tidyrust` |
| Workflow filename | `release.yml` |
| Environment | leave empty |

**winget.** Microsoft has to accept the first version. The workflow then needs a GitHub token to open
pull requests as you:

1. Create a [classic token](https://github.com/settings/tokens/new?scopes=public_repo&description=tidyrust%20winget)
   with only the `public_repo` scope. Fine-grained tokens do not work with wingetcreate.
2. Save it as a repository secret: `gh secret set WINGET_TOKEN`, and paste it when asked.

The token expires on the date you choose. The winget step fails after that, until you replace it.
