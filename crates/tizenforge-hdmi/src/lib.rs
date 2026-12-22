//! Sends the sound of an HDMI input to an eARC receiver without a decode on the TV. While a receiver is connected with
//! eARC, the service tells the devices at the HDMI inputs that they can send DTS. While an HDMI input plays, it turns the
//! loopback of the HDMI driver on.
mod loopback;
mod policy;

use policy::{Policy, Reading, Route, Step};
use std::path::Path;
use std::time::{Duration, Instant};
use tizenforge_app::Application;
use tizenforge_system::{AudioDescriptor, EdidOverride, HdmiAudio, SoundOutput, Vconf};

tizenforge_app::app_main!(main);

/// The kernel gives no event for the source of the sound, so the service reads it while a receiver plays the sound.
const SCAN: Duration = Duration::from_secs(1);
/// An event ends this wait when the user selects another sound output or when the TV wakes up.
const REST: Duration = Duration::from_secs(60);
/// This file exists while the loopback can be on, so that the service finds it after a crash. A restart of the TV
/// empties the folder and also resets the driver.
const MARKER: &str = "/run/tizenforge-hdmi.loopback";
const POWER: &str = "memory/pm/state";
/// The value of the vconf key [`POWER`] while the TV is on. In standby it is 4.
const ON: i32 = 1;

fn main(app: &Application) -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        return Err("the HDMI passthrough needs the root context".into());
    }
    let formats = EdidOverride::installed().unwrap_or(false);
    let mut tv = Tv { formats: None };
    let mut policy = Policy::new(formats, Path::new(MARKER).exists());
    let known = loopback::known();
    match &known {
        Ok(()) => log::info!("hdmi: ready"),
        // An end of the service only causes a new start, so it stays and does nothing.
        Err(e) => log::error!("hdmi: no passthrough on this TV: {e}"),
    }
    let watch = |key| Vconf::watch(app, key).inspect_err(|e| log::warn!("hdmi: no events of {key}: {e}")).ok();
    let watches = [POWER, SoundOutput::KEY].map(watch);
    let events = watches.iter().all(Option::is_some);
    let mut shown = None;
    while !app.stopped() {
        let mut wait = if known.is_ok() { SCAN } else { REST };
        if known.is_ok() {
            let reading = read();
            if shown != Some(reading) {
                log::info!("hdmi: {reading:?}");
                shown = Some(reading);
            }
            while let Some(step) = policy.next(&reading, Instant::now()).filter(|_| !app.stopped()) {
                let result = tv.take(step);
                match &result {
                    Ok(()) => log::info!("hdmi: {step:?} done"),
                    Err(e) => log::warn!("hdmi: {step:?} failed: {e}"),
                }
                policy.done(step, result.is_ok(), Instant::now());
            }
            if events && reading.route == Route::Other && policy.is_usual() {
                wait = REST;
            }
        }
        app.wait(wait)?;
    }
    if known.is_ok() {
        for step in policy.restore(awake()) {
            match tv.take(step) {
                Ok(()) => log::info!("hdmi: {step:?} done at the end"),
                Err(e) => log::warn!("hdmi: {step:?} failed at the end: {e}"),
            }
        }
    }
    Ok(())
}

/// An error counts as standby, because the driver stops the TV when a program uses its registers in standby.
fn awake() -> bool {
    Vconf::get::<i32>(POWER).ok().flatten() == Some(ON)
}

fn read() -> Reading {
    if !awake() {
        return Reading { awake: false, route: Route::Other, input_plays: false };
    }
    let receiver = || Vconf::get::<i32>(SoundOutput::KEY).ok().flatten() == Some(SoundOutput::RECEIVER.0);
    let route = match HdmiAudio::earc_active() {
        Ok(true) => Route::Earc,
        _ if receiver() => Route::Receiver,
        _ => Route::Other,
    };
    Reading { awake: true, route, input_plays: HdmiAudio::input_plays().unwrap_or(false) }
}

struct Tv {
    formats: Option<EdidOverride>,
}

impl Tv {
    fn take(&mut self, step: Step) -> Result<(), Box<dyn std::error::Error>> {
        match step {
            Step::Formats(true) => {
                // Without the loopback, DTS gives no sound.
                loopback::probe()?;
                self.formats = Some(EdidOverride::install(&AudioDescriptor::ALL_DTS)?);
            }
            Step::Formats(false) => match self.formats.take() {
                Some(formats) => formats.remove()?,
                None => drop(EdidOverride::remove_stale()?),
            },
            Step::Loopback(true) => {
                std::fs::write(MARKER, "")?;
                loopback::enable()?;
            }
            Step::Loopback(false) => {
                loopback::disable()?;
                std::fs::remove_file(MARKER)?;
            }
            Step::Forget => {
                loopback::forget()?;
                std::fs::remove_file(MARKER)?;
            }
        }
        Ok(())
    }
}
