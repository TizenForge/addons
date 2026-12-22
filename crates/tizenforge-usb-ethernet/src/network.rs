//! The changes of the network interfaces.
use crate::links::{Link, PARKED, WIRED, free_name};
use std::io;
use std::process::Command;

/// connman reads the name of an interface only when it finds the interface. The other network services need connman, and
/// connman needs 8 s after a restart. systemd runs the restart, because the TV gives the service only 5 s at its end.
const RESTART: &str = "systemctl restart connman.service; sleep 8; systemctl restart vd-net-config.service net-config.service";

pub fn has_address() -> bool {
    command("/usr/sbin/ip", &["-4", "-o", "addr", "show", "dev", WIRED]).is_ok_and(|text| routable(&text))
}

/// connman gives an address of 169.254.0.0/16 when no DHCP server answers.
fn routable(text: &str) -> bool {
    text.lines().any(|line| line.contains("inet ") && !line.contains("inet 169.254."))
}

pub fn up(name: &str) -> io::Result<()> {
    command("/usr/sbin/ip", &["link", "set", name, "up"]).map(drop)
}

/// The kernel renames only an interface that is down.
fn rename(from: &str, to: &str) -> io::Result<()> {
    command("/usr/sbin/ip", &["link", "set", from, "down"])?;
    command("/usr/sbin/ip", &["link", "set", from, "name", to]).map(drop).inspect_err(|_| {
        let _ = up(from);
    })
}

pub fn swap(adapter: &str) -> io::Result<()> {
    rename(WIRED, PARKED)?;
    if let Err(e) = rename(adapter, WIRED) {
        rename(PARKED, WIRED)?;
        up(WIRED)?;
        return Err(e);
    }
    up(WIRED)?;
    restart_network()
}

pub fn back(links: &[Link]) -> io::Result<()> {
    if links.iter().any(|link| link.name == WIRED) {
        rename(WIRED, &free_name(links))?;
    }
    rename(PARKED, WIRED)?;
    up(WIRED)?;
    restart_network()
}

fn restart_network() -> io::Result<()> {
    command("/usr/bin/systemd-run", &["--collect", "/bin/sh", "-c", RESTART]).map(drop)
}

fn command(program: &str, arguments: &[&str]) -> io::Result<String> {
    let output = Command::new(program).args(arguments).output()?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!("{program} {}: {} {}", arguments.join(" "), output.status, error.trim())));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_an_address_without_a_server() {
        assert!(routable("2: eth0    inet 192.0.2.7/24 brd 192.0.2.255 scope global eth0"));
        assert!(!routable("2: eth0    inet 169.254.3.4/16 brd 169.254.255.255 scope global eth0"));
        assert!(!routable(""));
    }
}
