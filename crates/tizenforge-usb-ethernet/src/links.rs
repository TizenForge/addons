//! The network interfaces of the TV and the next change of their names.
use std::path::Path;

const NET: &str = "class/net";
/// The drivers that are always an Ethernet adapter. The CDC drivers are also phones.
const DRIVERS: [&str; 3] = ["r8152", "asix", "ax88179_178a"];
pub const WIRED: &str = "eth0";
/// The built-in port while an adapter has its name.
pub const PARKED: &str = "ethb";

#[derive(Debug, Default)]
pub struct Link {
    pub name: String,
    /// It stays the same after a change of the name.
    pub index: u32,
    adapter: bool,
    /// `None` when the interface is down.
    pub carrier: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// The kernel gives the carrier only of an interface that is up.
    Raise,
    /// Give `eth0` to this adapter.
    Swap,
    /// Give `eth0` back to the built-in port.
    Back,
}

impl Step {
    /// Another program can take an interface down again, and only a new interface permits a new `Raise`.
    pub fn once(self, links: &[Link], index: u32) -> bool {
        self == Step::Raise && links.iter().any(|link| link.index == index)
    }
}

/// The next step and the index of its interface.
pub fn next(links: &[Link], on: bool) -> Option<(Step, u32)> {
    let find = |name: &str| links.iter().find(|link| link.name == name);
    if let Some(port) = find(PARKED) {
        return (!on || find(WIRED).is_none()).then_some((Step::Back, port.index));
    }
    let adapter = links.iter().find(|link| link.adapter && link.name != WIRED).filter(|_| on)?;
    let port = find(WIRED).filter(|port| !port.adapter)?;
    match (port.carrier, adapter.carrier) {
        // A cable in the built-in port wins.
        (Some(true), _) | (_, Some(false)) => None,
        (None, _) => Some((Step::Raise, port.index)),
        (_, None) => Some((Step::Raise, adapter.index)),
        (Some(false), Some(true)) => Some((Step::Swap, adapter.index)),
    }
}

pub fn read(sys: &Path) -> Vec<Link> {
    let net = sys.join(NET);
    let link = |name: String| {
        let folder = net.join(&name);
        Some(Link {
            index: text(&folder.join("ifindex"))?.parse().ok()?,
            adapter: driver(&folder.join("device")).is_some_and(|driver| DRIVERS.contains(&driver.as_str())),
            carrier: text(&folder.join("carrier")).map(|value| value == "1"),
            name,
        })
    };
    names(&net).into_iter().filter_map(link).collect()
}

pub fn free_name(links: &[Link]) -> String {
    let mut names = (1..).map(|number| format!("eth{number}"));
    names.find(|name| links.iter().all(|link| link.name != *name)).expect("an endless list")
}

/// The text of a sysfs file without the line end.
pub fn text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|text| text.trim().to_string())
}

/// The name of the driver of a device folder in sysfs.
fn driver(device: &Path) -> Option<String> {
    Some(std::fs::read_link(device.join("driver")).ok()?.file_name()?.to_string_lossy().into_owned())
}

/// The names in a folder, in order. A missing folder is empty.
fn names(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[cfg(test)]
pub fn link(name: &str, index: u32, adapter: bool, carrier: Option<bool>) -> Link {
    Link { name: name.into(), index, adapter, carrier }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn reads_the_links() {
        let sys = std::env::temp_dir().join(format!("tf-usb-ethernet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        for (name, index, carrier, driver) in
            [("eth0", 2, Some("0\n"), "sdp-gmac"), ("eth1", 7, Some("1\n"), "r8152"), ("usb0", 8, None, "rndis_host")]
        {
            let folder = sys.join(NET).join(name);
            std::fs::create_dir_all(folder.join("device")).unwrap();
            std::fs::write(folder.join("ifindex"), format!("{index}\n")).unwrap();
            if let Some(carrier) = carrier {
                std::fs::write(folder.join("carrier"), carrier).unwrap();
            }
            symlink(sys.join("drivers").join(driver), folder.join("device/driver")).unwrap();
        }
        let found: Vec<_> = read(&sys).into_iter().map(|l| (l.name, l.index, l.adapter, l.carrier)).collect();
        std::fs::remove_dir_all(&sys).unwrap();
        assert_eq!(found, [("eth0".into(), 2, false, Some(false)), ("eth1".into(), 7, true, Some(true)), ("usb0".into(), 8, false, None)]);
    }

    #[test]
    fn swaps_only_with_a_cable_in_the_adapter_alone() {
        let step = |port, adapter, on| next(&[link("eth0", 2, false, port), link("eth1", 7, true, adapter)], on);
        assert_eq!(step(Some(false), Some(true), true), Some((Step::Swap, 7)));
        assert_eq!(step(Some(false), Some(true), false), None);
        assert_eq!(step(Some(true), Some(true), true), None);
        assert_eq!(step(Some(false), Some(false), true), None);
        assert_eq!(step(Some(false), None, true), Some((Step::Raise, 7)));
        assert_eq!(step(None, Some(true), true), Some((Step::Raise, 2)));
        assert_eq!(next(&[link("eth0", 2, false, Some(false)), link("usb0", 7, false, Some(true))], true), None);
        assert_eq!(next(&[link("eth0", 2, true, Some(false)), link("eth1", 7, true, Some(true))], true), None);
    }

    #[test]
    fn gives_the_name_back_when_the_adapter_or_the_switch_is_gone() {
        let swapped = [link("ethb", 2, false, Some(false)), link("eth0", 7, true, Some(true))];
        assert_eq!(next(&swapped, true), None);
        assert_eq!(next(&swapped, false), Some((Step::Back, 2)));
        assert_eq!(next(&swapped[..1], true), Some((Step::Back, 2)));
    }

    #[test]
    fn finds_a_free_name() {
        assert_eq!(free_name(&[link("eth0", 2, true, None), link("eth1", 3, false, None)]), "eth2");
    }
}
