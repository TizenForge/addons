//! Makes a USB Ethernet adapter the wired connection of the TV. The TV loads the driver, but the adapter gets the name
//! `eth1`. connman has that name in its list of cellular interfaces, and the network services of Samsung use only `eth0`.
//! So the service gives the name of the built-in port to the adapter.
//!
//! It adapts the plugin `usb-ethernet` of vetro-plugins under the MIT license, see `LICENSE-vetro-plugins`.
mod links;
mod network;

use links::{Link, Step};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use tizenforge_app::Application;

tizenforge_app::app_main!(main);

const SCAN: Duration = Duration::from_secs(2);
/// An adapter that gets no address in this time gives the name back.
const ADDRESS: Duration = Duration::from_secs(60);
/// The index of the adapter that got no address. The folder is empty after a restart of the TV, as the indexes are new.
const FAILED: &str = "/run/tizenforge-usb-ethernet.failed";

fn main(app: &Application) -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        return Err("USB Ethernet needs the root context".into());
    }
    let sys = Path::new("/sys");
    log::info!("usb-ethernet: ready, {} network interfaces", links::read(sys).len());
    let mut service = Service::default();
    while !app.stopped() {
        service.work(&links::read(sys));
        app.wait(SCAN)?;
    }
    let links = links::read(sys);
    if let Some((step, index)) = links::next(&links, false) {
        service.take(step, index, &links);
    }
    Ok(())
}

/// The scans of a step that do it. udev can still be at work on a device in the first scan, and a step can fail.
const TRIES: [u32; 2] = [2, 10];

#[derive(Default)]
struct Tries(HashMap<(Step, u32), u32>);

impl Tries {
    /// If the service does this step in this scan.
    fn now(&mut self, step: Option<(Step, u32)>, links: &[Link]) -> bool {
        self.0.retain(|known, _| Some(*known) == step || known.0.once(links, known.1));
        let Some(step) = step else { return false };
        let scans = self.0.entry(step).or_default();
        *scans = scans.saturating_add(1);
        TRIES.contains(scans)
    }
}

#[derive(Default)]
struct Service {
    tries: Tries,
    /// The end of the wait for an address.
    waiting: Option<Instant>,
}

impl Service {
    fn work(&mut self, links: &[Link]) {
        let next = links::next(links, true);
        let now = self.tries.now(next, links);
        if let Some((step, index)) = next {
            self.waiting = None;
            if !now {
                return;
            }
            if step == Step::Swap && links::text(Path::new(FAILED)).is_some_and(|failed| failed == index.to_string()) {
                log::info!("usb-ethernet: the adapter {index} got no address before, so it must connect again first");
                return;
            }
            return self.take(step, index, links);
        }
        let Some(end) = self.waiting else { return };
        if network::has_address() {
            log::info!("usb-ethernet: the adapter has an address");
            self.waiting = None;
        } else if Instant::now() >= end {
            log::warn!("usb-ethernet: the adapter got no address in {ADDRESS:?}");
            // Without a cable the adapter had no chance, so it can try again.
            if let Some(adapter) = links.iter().find(|link| link.name == links::WIRED && link.carrier == Some(true)) {
                fail(adapter.index);
            }
            self.take(Step::Back, 0, links);
        }
    }

    fn take(&mut self, step: Step, index: u32, links: &[Link]) {
        self.waiting = None;
        let name = links.iter().find(|link| link.index == index).map_or("", |link| link.name.as_str());
        let result = match step {
            Step::Raise => network::up(name),
            Step::Swap => network::swap(name).inspect(|()| self.waiting = Some(Instant::now() + ADDRESS)).inspect_err(|_| fail(index)),
            Step::Back => network::back(links),
        };
        match result {
            Ok(()) => log::info!("usb-ethernet: {step:?} {name} done"),
            Err(e) => log::warn!("usb-ethernet: {step:?} {name} failed: {e}"),
        }
    }
}

fn fail(index: u32) {
    if let Err(e) = std::fs::write(FAILED, index.to_string()) {
        log::warn!("usb-ethernet: cannot write {FAILED}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use links::link;

    fn scans(tries: &mut Tries, links: &[Link]) -> Vec<usize> {
        (1..=20).filter(|_| tries.now(links::next(links, true), links)).collect()
    }

    #[test]
    fn an_adapter_gets_two_tries_each_time_it_connects() {
        let mut tries = Tries::default();
        let port = || link("eth0", 2, false, Some(false));
        assert!(scans(&mut tries, &[port()]).is_empty());
        assert_eq!(scans(&mut tries, &[port(), link("eth1", 7, true, Some(true))]), [2, 10]);
        assert_eq!(scans(&mut tries, &[port(), link("eth1", 8, true, Some(true))]), [2, 10], "the adapter connected again");
    }

    #[test]
    fn an_interface_that_goes_down_again_and_again_gets_no_more_tries() {
        let mut tries = Tries::default();
        let mut count = 0;
        for _ in 0..5 {
            for carrier in [None, Some(false)] {
                count += scans(&mut tries, &[link("eth0", 2, false, Some(false)), link("eth1", 7, true, carrier)]).len();
            }
        }
        assert_eq!(count, 2);
    }
}
