//! Checks for a newer release, and updates through whatever installed the app.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fmt, fs, io};

const REPO: &str = env!("CARGO_PKG_REPOSITORY");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version(u64, u64, u64);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Debug, PartialEq)]
enum Install {
    Scoop,
    Winget,
    Cargo {
        from_registry: bool,
        root: Option<PathBuf>,
    },
    Unknown,
}

/// Reads `1.2.3` or `v1.2.3`. Anything else, such as a pre-release, is not a version to update to.
fn parse(text: &str) -> Option<Version> {
    let numbers: Option<Vec<u64>> = text
        .strip_prefix('v')
        .unwrap_or(text)
        .split('.')
        .map(|n| n.parse().ok())
        .collect();
    match numbers?.as_slice() {
        &[major, minor, patch] => Some(Version(major, minor, patch)),
        _ => None,
    }
}

/// Updates the app if there is a newer release. This is the only code that goes online.
pub fn run() -> Result<(), String> {
    let current = parse(env!("CARGO_PKG_VERSION")).ok_or("this build has no release version")?;
    let latest = latest()?;
    if latest <= current {
        println!("tidyrust {current} is the latest version.");
        return Ok(());
    }
    println!("tidyrust {latest} is available. You have {current}.");

    let commands = commands(&this_install(), latest);
    if commands.is_empty() {
        println!("Download it from {REPO}/releases/latest");
        return Ok(());
    }
    println!("\nUpdating with:");
    commands.iter().for_each(|command| println!("  {command}"));
    start(&commands).map_err(|e| format!("could not start the update: {e}"))
}

/// The newest release, read from where GitHub's "latest release" link leads.
///
/// curl comes with Windows and macOS, and saves the app from carrying its own HTTPS code.
fn latest() -> Result<Version, String> {
    let nowhere = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let out = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "20",
            "-o",
            nowhere,
            "-w",
            "%{redirect_url}",
        ])
        .arg(format!("{REPO}/releases/latest"))
        .output()
        .map_err(|e| format!("could not run curl to check for updates: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("could not check for updates: {}", why.trim()));
    }
    let link = String::from_utf8_lossy(&out.stdout);
    link.rsplit('/')
        .next()
        .and_then(parse)
        .ok_or_else(|| format!("could not find the latest version at {REPO}/releases"))
}

fn this_install() -> Install {
    let Ok(exe) = std::env::current_exe() else {
        return Install::Unknown;
    };
    let crates = cargo_root(&exe).and_then(|r| fs::read_to_string(r.join(".crates.toml")).ok());
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")));
    installed_by(&exe, crates.as_deref(), cargo_home.as_deref())
}

/// Cargo installs to `<root>/bin`, and keeps a list of what it installed in the root.
fn cargo_root(exe: &Path) -> Option<&Path> {
    exe.parent().filter(|bin| bin.ends_with("bin"))?.parent()
}

/// `crates` is Cargo's list for the folder the app is in, if it has one.
fn installed_by(exe: &Path, crates: Option<&str>, cargo_home: Option<&Path>) -> Install {
    let folders: Vec<String> = exe
        .iter()
        .map(|part| part.to_string_lossy().to_lowercase())
        .collect();
    if folders.windows(2).any(|pair| pair == ["apps", "tidyrust"]) {
        return Install::Scoop;
    }
    if folders.iter().any(|folder| folder == "winget") {
        return Install::Winget;
    }
    let entry = crates.and_then(|c| c.lines().find(|line| line.starts_with("\"tidyrust ")));
    match (entry, cargo_root(exe)) {
        (Some(entry), Some(root)) => Install::Cargo {
            from_registry: entry.contains("(registry+"),
            root: (cargo_home != Some(root)).then(|| root.to_path_buf()),
        },
        _ => Install::Unknown,
    }
}

fn commands(install: &Install, to: Version) -> Vec<String> {
    match install {
        Install::Scoop => vec!["scoop update".into(), "scoop update tidyrust".into()],
        Install::Winget => vec!["winget upgrade --id youssef-mhmd.tidyrust --exact".into()],
        Install::Cargo {
            from_registry,
            root,
        } => {
            let source = if *from_registry {
                "tidyrust".to_string()
            } else {
                format!("--git {REPO} --tag v{to}")
            };
            let root = root
                .as_ref()
                .map(|r| format!(" --root \"{}\"", r.display()))
                .unwrap_or_default();
            vec![format!("cargo install --locked {source}{root}")]
        }
        Install::Unknown => Vec::new(),
    }
}

/// Windows cannot replace a program while it runs, so the update gets its own window, waits a
/// moment for this one to end, and stays open to show how it went.
#[cfg(windows)]
fn start(commands: &[String]) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x10;

    // `call`, because Scoop is a batch file and would otherwise end the whole line.
    let update: Vec<String> = commands.iter().map(|c| format!("call {c}")).collect();
    let script = format!(
        "title Updating tidyrust & ping -n 3 127.0.0.1 >nul & {} & echo. & pause",
        update.join(" && ")
    );
    // `con` is the new window. Without it, cmd would keep writing to this one.
    Command::new("cmd")
        .raw_arg(format!("/d /s /c \"({script}) <con >con 2>&1\""))
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()?;
    println!("\nThe update continues in a new window.");
    Ok(())
}

#[cfg(not(windows))]
fn start(commands: &[String]) -> io::Result<()> {
    println!();
    let status = Command::new("sh")
        .arg("-c")
        .arg(commands.join(" && "))
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("the command above failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_come_from_release_links_and_compare_by_number() {
        let link = "https://github.com/youssef-mhmd/tidyrust/releases/tag/v0.10.2";
        assert_eq!(
            parse(link.rsplit('/').next().unwrap()),
            Some(Version(0, 10, 2))
        );
        assert_eq!(
            parse(env!("CARGO_PKG_VERSION")).unwrap().to_string(),
            env!("CARGO_PKG_VERSION")
        );
        assert!(parse("0.10.0") > parse("v0.9.9"));
        for bad in [
            "",
            "releases",
            "v1.2",
            "v1.2.3.4",
            "v1.2.3-beta",
            "v1.2.x & calc",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    fn path(parts: &[&str]) -> PathBuf {
        parts.iter().collect()
    }

    #[test]
    fn the_installer_is_recognised_from_where_the_app_is() {
        let scoop = path(&[
            "home",
            "scoop",
            "apps",
            "tidyrust",
            "current",
            "tidyrust.exe",
        ]);
        assert_eq!(installed_by(&scoop, None, None), Install::Scoop);
        let package = "youssef-mhmd.tidyrust_Microsoft.Winget.Source_8wekyb3d8bbwe";
        let winget = path(&[
            "Local",
            "Microsoft",
            "WinGet",
            "Packages",
            package,
            "tidyrust.exe",
        ]);
        assert_eq!(installed_by(&winget, None, None), Install::Winget);
        let link = path(&["Local", "Microsoft", "WinGet", "Links", "tidyrust.exe"]);
        assert_eq!(installed_by(&link, None, None), Install::Winget);
        let unzipped = path(&["Downloads", "tidyrust.exe"]);
        assert_eq!(installed_by(&unzipped, None, None), Install::Unknown);
    }

    #[test]
    fn cargo_installs_keep_their_source_and_folder() {
        let home = path(&["home", ".cargo"]);
        let exe = home.join("bin").join("tidyrust.exe");
        let list = |source| format!("[v1]\n\"tidyrust 0.1.0 ({source})\" = [\"tidyrust.exe\"]\n");
        let registry = list("registry+https://github.com/rust-lang/crates.io-index");
        let local = list("path+file:///D:/07_Projects/tidyrust");

        let from = |crates: &str| installed_by(&exe, Some(crates), Some(&home));
        assert_eq!(
            from(&registry),
            Install::Cargo {
                from_registry: true,
                root: None
            }
        );
        assert_eq!(
            from(&local),
            Install::Cargo {
                from_registry: false,
                root: None
            }
        );
        assert_eq!(
            from("[v1]\n\"ripgrep 14.0.0 (registry+x)\" = [\"rg.exe\"]"),
            Install::Unknown
        );

        let elsewhere = installed_by(&exe, Some(&registry), Some(Path::new("other")));
        assert_eq!(
            elsewhere,
            Install::Cargo {
                from_registry: true,
                root: Some(home)
            }
        );
    }

    #[test]
    fn each_installer_gets_its_own_command() {
        let v = Version(0, 2, 0);
        assert_eq!(
            commands(&Install::Scoop, v),
            ["scoop update", "scoop update tidyrust"]
        );
        let winget = "winget upgrade --id youssef-mhmd.tidyrust --exact";
        assert_eq!(commands(&Install::Winget, v), [winget]);
        let cargo = |from_registry, root| {
            commands(
                &Install::Cargo {
                    from_registry,
                    root,
                },
                v,
            )
        };
        assert_eq!(cargo(true, None), ["cargo install --locked tidyrust"]);
        assert_eq!(
            cargo(false, Some("my tools".into())),
            [
                "cargo install --locked --git https://github.com/youssef-mhmd/tidyrust --tag v0.2.0 \
              --root \"my tools\""
            ]
        );
        assert!(commands(&Install::Unknown, v).is_empty());
    }
}
