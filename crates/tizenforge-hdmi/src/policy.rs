//! Decides when the service changes the HDMI driver. The times follow vetro-audio-bridge
//! (<https://github.com/swiezaczek/vetro-audio-bridge>, MIT), `helper/HdmiPassthroughController.cs`.
use std::time::{Duration, Instant};
use tizenforge_system::Hysteresis;

/// The HDMI devices connect again after the TV wakes up.
const WAKE: Duration = Duration::from_secs(10);
/// A new video mode of an HDMI device can stop eARC for 2 to 5 s.
const EARC_GAP: Duration = Duration::from_secs(8);
/// The devices connect again after a change of the formats.
const RECONNECT: Duration = Duration::from_secs(3);
/// When eARC stops in this time after the change of the formats, the change is the cause.
const EFFECT: Duration = Duration::from_secs(60);
const LOSSES: u32 = 2;
const RETRY: Duration = Duration::from_secs(5);

/// Where the TV sends its sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Earc,
    /// The user selected the receiver, but eARC is not active.
    Receiver,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub awake: bool,
    pub route: Route,
    /// The TV plays the sound of an HDMI input.
    pub input_plays: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Give the DTS formats to the HDMI devices, or take them back.
    Formats(bool),
    Loopback(bool),
    /// Turn the loopback off without the registers of the driver, for standby.
    Forget,
}

pub struct Policy {
    earc: Hysteresis,
    input: Hysteresis,
    formats: bool,
    loopback: bool,
    /// No step before this time.
    quiet: Option<Instant>,
    formats_at: Option<Instant>,
    losses: u32,
    failures: u32,
}

fn earc_gate() -> Hysteresis {
    Hysteresis::new(Hysteresis::SOUND_PATH, EARC_GAP)
}

fn input_gate() -> Hysteresis {
    Hysteresis::new(Hysteresis::SOUND_PATH, Hysteresis::SOUND_PATH)
}

impl Policy {
    /// `formats` and `loopback` are the state that an earlier process left.
    pub fn new(formats: bool, loopback: bool) -> Policy {
        Policy { earc: earc_gate(), input: input_gate(), formats, loopback, quiet: None, formats_at: None, losses: 0, failures: 0 }
    }

    /// The step to do now. Call it again after `done`, until it gives none.
    pub fn next(&mut self, reading: &Reading, now: Instant) -> Option<Step> {
        if !reading.awake {
            (self.earc, self.input) = (earc_gate(), input_gate());
            self.formats_at = None;
            // A failed step sets a later time, and the wake-up must not shorten it.
            let failed = self.failures > 0 && self.quiet.is_some_and(|at| now < at);
            if !failed {
                self.quiet = Some(now + WAKE);
            }
            return (self.loopback && !failed).then_some(Step::Forget);
        }
        if reading.route == Route::Other {
            self.earc = earc_gate();
        } else {
            self.earc.update(reading.route == Route::Earc, now);
        }
        self.input.update(reading.input_plays, now);
        if self.quiet.is_some_and(|at| now < at) {
            return None;
        }
        let earc = self.earc.is_on();
        let loopback = earc && self.input.is_on();
        if self.loopback && !loopback {
            return Some(Step::Loopback(false));
        }
        if self.formats && !earc {
            return Some(Step::Formats(false));
        }
        if earc && !self.formats && self.losses < LOSSES {
            return Some(Step::Formats(true));
        }
        (loopback && !self.loopback).then_some(Step::Loopback(true))
    }

    pub fn done(&mut self, step: Step, ok: bool, now: Instant) {
        if !ok {
            self.quiet = Some(now + RETRY * 2u32.pow(self.failures.min(6)));
            self.failures += 1;
            return;
        }
        self.failures = 0;
        match step {
            Step::Loopback(on) => self.loopback = on,
            Step::Forget => self.loopback = false,
            Step::Formats(on) => {
                self.formats = on;
                self.quiet = Some(now + RECONNECT);
                if on {
                    self.formats_at = Some(now);
                } else if self.formats_at.take().is_some_and(|at| now.saturating_duration_since(at) < EFFECT) {
                    self.losses += 1;
                    if self.losses == LOSSES {
                        log::warn!("hdmi: eARC stops after each change of the formats, so the formats stay as they are");
                    }
                }
            }
        }
    }

    /// The driver has its usual state, so there is nothing to take back.
    pub fn is_usual(&self) -> bool {
        !self.formats && !self.loopback
    }

    /// The steps at the end of the service.
    pub fn restore(&self, awake: bool) -> Vec<Step> {
        if !awake {
            return if self.loopback { vec![Step::Forget] } else { Vec::new() };
        }
        let loopback = self.loopback.then_some(Step::Loopback(false));
        loopback.into_iter().chain(self.formats.then_some(Step::Formats(false))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYS: Reading = Reading { awake: true, route: Route::Earc, input_plays: true };
    const GAP: Reading = Reading { route: Route::Receiver, ..PLAYS };
    const SPEAKER: Reading = Reading { route: Route::Other, ..PLAYS };
    const HOME: Reading = Reading { input_plays: false, ..PLAYS };
    const STANDBY: Reading = Reading { awake: false, route: Route::Other, input_plays: false };

    struct Run {
        policy: Policy,
        now: Instant,
    }

    impl Run {
        fn new() -> Run {
            Run { policy: Policy::new(false, false), now: Instant::now() }
        }

        /// The steps in this number of seconds, with their second.
        fn run(&mut self, reading: Reading, seconds: u64) -> Vec<(u64, Step)> {
            let mut steps = Vec::new();
            for second in 1..=seconds {
                self.now += Duration::from_secs(1);
                while let Some(step) = self.policy.next(&reading, self.now) {
                    self.policy.done(step, true, self.now);
                    steps.push((second, step));
                }
            }
            steps
        }
    }

    #[test]
    fn a_receiver_and_an_input_turn_it_on() {
        let mut run = Run::new();
        assert_eq!(run.run(PLAYS, 20), [(3, Step::Formats(true)), (6, Step::Loopback(true))]);
        assert_eq!(run.run(HOME, 20), [(3, Step::Loopback(false))]);
        assert_eq!(run.run(PLAYS, 20), [(3, Step::Loopback(true))]);
    }

    #[test]
    fn nothing_happens_without_earc() {
        let mut run = Run::new();
        assert!(run.run(SPEAKER, 60).is_empty());
        assert!(run.run(GAP, 60).is_empty());
    }

    #[test]
    fn a_short_gap_changes_nothing_and_another_output_acts_at_once() {
        let mut run = Run::new();
        run.run(PLAYS, 90);
        assert!(run.run(GAP, 6).is_empty());
        assert!(run.run(PLAYS, 10).is_empty());
        assert_eq!(run.run(SPEAKER, 10), [(1, Step::Loopback(false)), (1, Step::Formats(false))]);
    }

    #[test]
    fn standby_uses_no_registers_and_the_wake_up_waits() {
        let mut run = Run::new();
        run.run(PLAYS, 90);
        assert_eq!(run.run(STANDBY, 60), [(1, Step::Forget)]);
        assert_eq!(run.policy.restore(false), []);
        assert_eq!(run.run(PLAYS, 30), [(10, Step::Loopback(true))]);
    }

    #[test]
    fn standby_turns_off_a_loopback_in_the_quiet_time() {
        let mut run = Run::new();
        run.policy.loopback = true;
        run.policy.quiet = Some(run.now + RECONNECT);
        assert_eq!(run.run(STANDBY, 5), [(1, Step::Forget)]);
    }

    #[test]
    fn it_stops_when_the_formats_stop_earc() {
        let mut run = Run::new();
        let mut changes = 0;
        for _ in 0..5 {
            changes += run.run(PLAYS, 10).iter().filter(|(_, step)| *step == Step::Formats(true)).count();
            run.run(GAP, 20);
        }
        assert_eq!(changes, 2);
    }

    #[test]
    fn a_failure_waits_longer_each_time() {
        let mut policy = Policy::new(false, true);
        let start = Instant::now();
        let mut tries = Vec::new();
        for second in 0..60 {
            let now = start + Duration::from_secs(second);
            for reading in [SPEAKER, STANDBY] {
                if let Some(step) = policy.next(&reading, now) {
                    policy.done(step, false, now);
                    tries.push(second);
                }
            }
        }
        assert_eq!(tries, [0, 5, 15, 35]);
    }

    #[test]
    fn the_end_gives_the_state_of_the_tv_back() {
        let mut run = Run::new();
        assert_eq!(run.policy.restore(true), []);
        run.run(PLAYS, 20);
        assert_eq!(run.policy.restore(true), [Step::Loopback(false), Step::Formats(false)]);
        assert_eq!(run.policy.restore(false), [Step::Forget]);
    }

    #[test]
    fn it_cleans_up_after_a_crash() {
        let mut run = Run { policy: Policy::new(true, true), now: Instant::now() };
        assert_eq!(run.run(SPEAKER, 5), [(1, Step::Loopback(false)), (1, Step::Formats(false))]);
    }
}
