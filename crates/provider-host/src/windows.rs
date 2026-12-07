//! What only a Windows machine has: its WSL distributions, read from `wsl.exe --list --verbose` under `@@wsl`, and
//! shown as the machine's children, so a k3s inside one is easy to place. Pure.

use hestia_core::{Health, Resource, ResourceKind};

use crate::map::{HOST, resource};
use crate::parse::Reading;

/// The distribution name Windows marks as the default with a leading `*`.
const DEFAULT_MARK: &str = "*";
/// The state `wsl.exe` prints for a distribution that is up.
const RUNNING: &str = "Running";
/// The brand of a Windows machine. Hestia bundles no Windows logo, so the window draws its host glyph.
pub const WINDOWS_BRAND: &str = "windows";

/// One WSL distribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distro {
    /// Its name, such as `Ubuntu-22.04`.
    pub name: String,
    /// `Running` or `Stopped`.
    pub state: String,
    /// WSL 1 or 2.
    pub version: String,
    /// True for the one `wsl` opens with no name.
    pub default: bool,
}

/// The distributions in the `@@wsl` lines; the first line with text is the column heading (in the machine's language).
#[must_use]
pub fn distros(lines: &[&str]) -> Vec<Distro> {
    // An older wsl.exe ignores WSL_UTF8 and prints UTF-16, which arrives with a NUL after every letter, blank lines
    // between rows and sometimes a byte-order mark; dropping those leaves the same text a newer one prints.
    let clean: Vec<String> = lines
        .iter()
        .map(|line| line.chars().filter(|c| !matches!(c, '\0' | '\u{feff}')).collect::<String>().trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    clean
        .iter()
        .skip(1)
        .filter_map(|line| {
            let line = line.as_str();
            let (default, rest) = match line.strip_prefix(DEFAULT_MARK) {
                Some(rest) => (true, rest.trim_start()),
                None => (false, line),
            };
            let mut fields = rest.split_whitespace();
            Some(Distro { name: fields.next()?.to_owned(), state: fields.next()?.to_owned(), version: fields.next().unwrap_or_default().to_owned(), default })
        })
        .collect()
}

/// The machine's WSL distributions as its children.
#[must_use]
pub fn resources(provider: &str, reading: &Reading) -> Vec<Resource> {
    reading
        .wsl
        .iter()
        .map(|distro| {
            let health = if distro.state == RUNNING { Health::Healthy } else { Health::Unknown };
            let facts = vec![
                ("State", distro.state.clone()),
                ("WSL", distro.version.clone()),
                ("Default", if distro.default { "Yes".to_owned() } else { String::new() }),
            ];
            resource(provider, &format!("wsl/{}", distro.name), Some(HOST), ResourceKind::Vm, &distro.name, health, facts)
        })
        .collect()
}

#[cfg(test)]
pub const RECORDED: &str = include_str!("windows.txt");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_windows_run_reads_whole() {
        let reading = crate::parse::reading(RECORDED);
        assert_eq!((reading.hostname.as_str(), reading.distro.as_str(), reading.cpus), ("WIN-LAB", "windows", 32));
        assert_eq!(reading.disks.iter().map(|disk| disk.mount.as_str()).collect::<Vec<_>>(), vec!["C:\\", "G:\\", "D:\\"]);
        assert!(reading.cpu_ticks.1 > reading.cpu_ticks.0);
        assert!(reading.memory.total > reading.memory.available);
        assert_eq!(reading.gpus.len(), 1);
        assert_eq!(reading.containers.len(), 4);
        // Hyper-V's virtual switches are left out, as Linux bridges are.
        assert_eq!(reading.network.0, 126_345_364_351);
    }

    #[test]
    fn wsl_distributions_are_read_with_the_default_marked() {
        let found = distros(&["  NAME   STATE   VERSION", "* Ubuntu-22.04   Running   2", "  docker-desktop   Stopped   2"]);
        assert_eq!(found.len(), 2);
        assert!(found[0].default && found[0].name == "Ubuntu-22.04" && found[0].state == "Running");
        assert!(!found[1].default && found[1].state == "Stopped");
    }

    #[test]
    fn an_older_wsl_printing_utf16_reads_the_same() {
        // What an inbox wsl.exe sends through PowerShell: a NUL after every character, a byte-order mark, NUL lines.
        let wide = |text: &str| text.chars().flat_map(|c| [c, '\0']).collect::<String>();
        let (heading, first, second) = (wide("\u{feff}  NAME   STATE   VERSION"), wide("* Ubuntu   Running   2"), wide("  docker-desktop-data   Stopped   2"));
        let found = distros(&[&heading, "\0", &first, "\0", &second]);
        assert_eq!(found.len(), 2);
        assert!(found[0].default && found[0].name == "Ubuntu" && found[0].state == "Running" && found[0].version == "2");
        assert!(!found[1].default && found[1].name == "docker-desktop-data" && found[1].state == "Stopped");
    }

    #[test]
    fn distributions_become_the_machines_children() {
        let reading = crate::parse::reading(RECORDED);
        let children = resources("win", &reading);
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].health, Health::Healthy);
        assert_eq!(children[0].parent, Some(hestia_core::ResourceId::new("win", HOST)));
    }
}
