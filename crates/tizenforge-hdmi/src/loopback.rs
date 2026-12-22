//! Turns the HDMI-in to eARC audio loopback of `sdp_hdmi.ko` on and off.
//!
//! The stock firmware of the Samsung S90C (PontusM, Tizen 7, kernel 5.4.77, armv7) carries the
//! control for the loopback but never turns it on, so a DTS bitstream from an HDMI input does not
//! reach the eARC transmitter. This service loads a small one-shot kernel module that flips the
//! driver flag and drives the state machine, then unloads at once.
//!
//! The loading method, the pointer discovery and the enable sequence follow vetro-audio-bridge
//! (<https://github.com/swiezaczek/vetro-audio-bridge>, MIT), `helper/KoHollower.cs` and
//! `helper/HdmiKernelDiscovery.cs`. See `LICENSE-vetro-audio-bridge`.
//!
//! Loading a kernel module needs `CAP_SYS_MODULE`, so the operations need root. The module reads
//! the vermagic string and the module template from the live `sdp_hdmi.ko` at load time. A firmware
//! change of the driver code stops the loading, because the offsets in the module are only for known code.

use sha2::{Digest, Sha256};
use std::ffi::CString;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::path::PathBuf;

const PROBE_KO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hdmi_loopback_probe.ko"));
const ENABLE_KO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hdmi_loopback_enable.ko"));
const DISABLE_KO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hdmi_loopback_disable.ko"));
const FORGET_KO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hdmi_loopback_forget.ko"));

/// The module name that the loader writes into the template, at offset `NAME` of the section.
const MODULE_NAME: &[u8] = b"tf_hdmi_loop";
const THIS_MODULE_SIZE: usize = 0x200;
const NAME_OFF: usize = 0x0C;
const NAME_LEN: usize = 60;
const INIT_OFF: usize = 0xD8;
const EXIT_OFF: usize = 0x1D8;

/// Turns the loopback on. HDMI-in bitstream audio then reaches the eARC transmitter.
pub fn enable() -> io::Result<()> {
    load(ENABLE_KO)
}

/// Turns the loopback off and restores the stock audio path.
pub fn disable() -> io::Result<()> {
    load(DISABLE_KO)
}

/// Clears the flag of the driver in memory only. In standby the HDMI block has no clock, and an access to its registers
/// stops the bus.
pub fn forget() -> io::Result<()> {
    load(FORGET_KO)
}

/// Loads the read-only probe. It checks that the driver has the known layout, writes the driver pointers to the kernel
/// log and changes nothing.
pub fn probe() -> io::Result<()> {
    load(PROBE_KO)
}

/// The SHA-256 of the code of each `sdp_hdmi.ko` that has the offsets of `kmod/hdmi_loopback.c`. With other code the
/// module would read and write wrong addresses in the kernel.
const DRIVERS: [&str; 1] = [
    // Samsung S90C, Tizen 7, kernel 5.4.77
    "81268e8330c9aadf33b95a19b7bb4e065d7891cae2a5d7f4a2427a4141b95964",
];

/// Gives an error when the driver of this TV is not in the list.
pub fn known() -> io::Result<()> {
    check(&read_live_module()?)
}

fn check(live: &[u8]) -> io::Result<()> {
    let (offset, size) = section(live, b".text").ok_or_else(|| err("no code in the live sdp_hdmi.ko"))?;
    let code = live.get(offset..offset + size).ok_or_else(|| err("the live sdp_hdmi.ko is not complete"))?;
    let hash: String = Sha256::digest(code).iter().map(|byte| format!("{byte:02x}")).collect();
    if DRIVERS.contains(&hash.as_str()) {
        return Ok(());
    }
    Err(io::Error::other(format!("the driver sdp_hdmi.ko with the code {hash} is not known")))
}

/// Builds the final module from the embedded object and the live driver, then loads it.
fn load(object: &[u8]) -> io::Result<()> {
    let live = read_live_module()?;
    check(&live)?;
    let vermagic = section(&live, b".modinfo")
        .and_then(|s| vermagic_token(&live[s.0..s.0 + s.1]))
        .ok_or_else(|| err("no vermagic in the live sdp_hdmi.ko"))?;
    let template = section(&live, b".gnu.linkonce.this_module")
        .filter(|s| s.1 == THIS_MODULE_SIZE)
        .map(|s| &live[s.0..s.0 + s.1])
        .ok_or_else(|| err("no module template in the live sdp_hdmi.ko"))?;

    let mut ko = object.to_vec();
    patch_vermagic(&mut ko, vermagic)?;
    patch_this_module(&mut ko, template)?;
    finit(&ko)
}

/// Reads the on-disk `sdp_hdmi.ko` of the running kernel.
fn read_live_module() -> io::Result<Vec<u8>> {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease")?;
    let release = release.trim();
    let known = PathBuf::from(format!("/usr/lib/modules/{release}/kernel/soc/sdp_hdmi.ko"));
    if known.is_file() {
        return std::fs::read(known);
    }
    let root = PathBuf::from(format!("/usr/lib/modules/{release}"));
    find(&root, "sdp_hdmi.ko").ok_or_else(|| err("cannot find sdp_hdmi.ko for the running kernel")).and_then(std::fs::read)
}

fn find(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(hit) = find(&path, name) {
                return Some(hit);
            }
        } else if path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
    }
    None
}

/// Finds the file offset and size of a section by name in an ELF32 little-endian object.
fn section(data: &[u8], name: &[u8]) -> Option<(usize, usize)> {
    if data.len() < 0x34 || &data[..4] != b"\x7fELF" || data[4] != 1 || data[5] != 1 {
        return None;
    }
    let u16 = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]) as usize;
    let u32 = |o: usize| u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
    let shoff = u32(0x20);
    let shentsize = u16(0x2E);
    let shnum = u16(0x30);
    let shstrndx = u16(0x32);
    let sh = |i: usize| {
        let b = shoff + i * shentsize;
        (u32(b), u32(b + 0x10), u32(b + 0x14)) // name offset, file offset, size
    };
    let (_, stroff, strsize) = sh(shstrndx);
    let strtab = data.get(stroff..stroff + strsize)?;
    (0..shnum).find_map(|i| {
        let (nameoff, off, size) = sh(i);
        let s = strtab.get(nameoff..)?;
        let end = s.iter().position(|&b| b == 0)?;
        (&s[..end] == name).then_some((off, size))
    })
}

/// Returns the whole `vermagic=...` token, without the terminating NUL.
fn vermagic_token(modinfo: &[u8]) -> Option<Vec<u8>> {
    modinfo.split(|&b| b == 0).find(|t| t.starts_with(b"vermagic=")).map(<[u8]>::to_vec)
}

/// Overwrites the placeholder vermagic in our `.modinfo` with the live one.
fn patch_vermagic(ko: &mut [u8], vermagic: Vec<u8>) -> io::Result<()> {
    let (off, size) = section(ko, b".modinfo").ok_or_else(|| err("no .modinfo in the module"))?;
    let modinfo = &ko[off..off + size];
    let start = modinfo.windows(9).position(|w| w == b"vermagic=").ok_or_else(|| err("no vermagic placeholder in the module"))?;
    // The placeholder reaches to its NUL. The live vermagic and its NUL must fit.
    let room = modinfo[start..].iter().position(|&b| b == 0).unwrap_or(0);
    if vermagic.len() >= room {
        return Err(err("vermagic placeholder too small"));
    }
    let base = off + start;
    ko[base..base + vermagic.len()].copy_from_slice(&vermagic);
    ko[base + vermagic.len()] = 0;
    Ok(())
}

/// Replaces our module template with the live one, keeping our name and zero relocation addends.
fn patch_this_module(ko: &mut [u8], template: &[u8]) -> io::Result<()> {
    let (off, _) = section(ko, b".gnu.linkonce.this_module")
        .filter(|s| s.1 == THIS_MODULE_SIZE)
        .ok_or_else(|| err("no module template section in the module"))?;
    let dst = &mut ko[off..off + THIS_MODULE_SIZE];
    dst.copy_from_slice(template);
    dst[NAME_OFF..NAME_OFF + NAME_LEN].fill(0);
    dst[NAME_OFF..NAME_OFF + MODULE_NAME.len()].copy_from_slice(MODULE_NAME);
    // The kernel applies the init and exit relocations with the section bytes as addend.
    dst[INIT_OFF..INIT_OFF + 4].fill(0);
    dst[EXIT_OFF..EXIT_OFF + 4].fill(0);
    Ok(())
}

/// Loads the module from an anonymous file. The module returns -ENOENT on success, so the loader
/// treats ENOENT as success. A guard failure returns EINVAL, ENODEV or EBUSY.
fn finit(ko: &[u8]) -> io::Result<()> {
    let name = CString::new("tf_hdmi_loop").unwrap();
    // SAFETY: memfd_create has no preconditions. The name is a valid C string.
    let raw = unsafe { libc::memfd_create(name.as_ptr(), 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: raw is a fresh owned file descriptor from memfd_create.
    let mut file = unsafe { std::fs::File::from_raw_fd(raw) };
    file.write_all(ko)?;

    let params = CString::new("").unwrap();
    // SAFETY: file is open; params is a valid C string; finit_module takes (fd, params, flags).
    let ret = unsafe { libc::syscall(libc::SYS_finit_module, file.as_raw_fd(), params.as_ptr(), 0) };
    if ret == 0 {
        return Ok(());
    }
    match io::Error::last_os_error().raw_os_error() {
        Some(libc::ENOENT) => Ok(()), // One-shot init returned -ENOENT after it ran.
        Some(libc::EINVAL) => Err(err("the driver layout did not match (guard failed)")),
        Some(libc::ENODEV) => Err(err("no eARC context, or a One Connect path")),
        Some(libc::EBUSY) => Err(err("the driver state machine was busy or halted")),
        _ => Err(io::Error::last_os_error()),
    }
}

fn err(message: &str) -> io::Error {
    io::Error::other(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modules_have_the_sections_that_the_loader_changes() {
        for object in [PROBE_KO, ENABLE_KO, DISABLE_KO, FORGET_KO] {
            let mut ko = object.to_vec();
            patch_vermagic(&mut ko, b"vermagic=5.4.77 SMP".to_vec()).unwrap();
            let mut template = [0xaa; THIS_MODULE_SIZE];
            template[NAME_OFF..NAME_OFF + 8].copy_from_slice(b"sdp_hdmi");
            patch_this_module(&mut ko, &template).unwrap();
            let (offset, size) = section(&ko, b".modinfo").unwrap();
            assert_eq!(vermagic_token(&ko[offset..offset + size]).unwrap(), b"vermagic=5.4.77 SMP");
            let (offset, _) = section(&ko, b".gnu.linkonce.this_module").unwrap();
            assert_eq!(&ko[offset + NAME_OFF..offset + NAME_OFF + 13], b"tf_hdmi_loop\0");
        }
    }

    #[test]
    fn refuses_other_drivers() {
        assert!(check(b"").is_err());
        // The probe has code, but it is not a known driver.
        assert!(check(PROBE_KO).is_err());
    }
}
