use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ready,
    Gone,
    Uncertain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    StartOwner,
    StartTunnel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pulse {
    Progress,
    Busy,
    Missing,
}

struct Stall {
    since: Instant,
    last: Instant,
    pulse: Pulse,
}

#[derive(Default)]
pub(crate) struct Health {
    stall: Option<Stall>,
}

impl Health {
    pub fn observe(&mut self, now: Instant, pulse: Pulse) -> bool {
        let limit = match pulse {
            Pulse::Progress => {
                self.stall = None;
                return false;
            }
            Pulse::Busy => Duration::from_secs(300),
            Pulse::Missing => Duration::from_secs(90),
        };
        let s = self.stall.get_or_insert(Stall {
            since: now,
            last: now,
            pulse,
        });
        // Suspend/resume or a blocked watcher cannot count as continuous observation.
        if s.pulse != pulse || now.saturating_duration_since(s.last) > Duration::from_secs(20) {
            s.since = now;
            s.pulse = pulse;
        }
        s.last = now;
        now.saturating_duration_since(s.since) >= limit
    }

    pub fn stalled(&self) -> bool {
        self.stall
            .as_ref()
            .is_some_and(|s| s.last.saturating_duration_since(s.since) >= Duration::from_secs(12))
    }
}

#[derive(Default)]
struct Backoff {
    failures: u8,
    next: Option<Instant>,
    stable: Option<Instant>,
}

impl Backoff {
    fn due(&mut self, now: Instant, observed: State) -> bool {
        if observed == State::Ready {
            let since = *self.stable.get_or_insert(now);
            if now.saturating_duration_since(since) >= Duration::from_secs(60) {
                self.failures = 0;
                self.next = None;
            }
        } else {
            self.stable = None;
        }
        observed == State::Gone && self.next.is_none_or(|next| now >= next)
    }

    fn attempted(&mut self, now: Instant) {
        let seconds = (6_u64 << self.failures).min(300);
        self.next = Some(now + Duration::from_secs(seconds));
        self.failures = (self.failures + 1).min(6);
    }
}

#[derive(Default)]
pub struct Policy {
    owner: Backoff,
    tunnel: Backoff,
}

impl Policy {
    pub fn decide(&mut self, now: Instant, owner: State, tunnel: State) -> Action {
        let restart_owner = self.owner.due(now, owner);
        let reconnect = self.tunnel.due(now, tunnel);
        if restart_owner {
            self.owner.attempted(now);
            Action::StartOwner
        } else if owner == State::Ready && reconnect {
            self.tunnel.attempted(now);
            Action::StartTunnel
        } else {
            Action::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use State::{Gone, Ready, Uncertain};

    #[test]
    fn a_stall_needs_sustained_evidence_and_the_last_pulse_wins() {
        let mut health = Health::default();
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        for sec in (0..90).step_by(3) {
            assert!(!health.observe(at(sec), Pulse::Missing));
        }
        assert!(health.stalled());
        assert!(!health.observe(at(90), Pulse::Progress));
        assert!(!health.stalled());
        for sec in (93..183).step_by(3) {
            assert!(!health.observe(at(sec), Pulse::Missing));
        }
        assert!(health.observe(at(183), Pulse::Missing));
        assert!(!health.observe(at(183), Pulse::Progress));
    }

    #[test]
    fn sleep_and_recovered_workers_reset_the_freeze_window() {
        let start = Instant::now();
        let mut health = Health::default();
        let mut check = |s, pulse| health.observe(start + Duration::from_secs(s), pulse);
        assert!(!check(0, Pulse::Missing));
        assert!(!check(3600, Pulse::Missing));
        for sec in (3603..3903).step_by(3) {
            assert!(!check(sec, Pulse::Busy));
        }
        assert!(!check(3903, Pulse::Progress));
        for sec in (3906..4206).step_by(3) {
            assert!(!check(sec, Pulse::Busy));
        }
        assert!(check(4206, Pulse::Busy));
    }

    #[test]
    fn cold_start_waits_for_verified_owner_before_connecting() {
        let now = Instant::now();
        let mut policy = Policy::default();
        assert_eq!(policy.decide(now, Gone, Gone), Action::StartOwner);
        assert_eq!(policy.decide(now, Uncertain, Gone), Action::None);
        assert_eq!(policy.decide(now, Ready, Gone), Action::StartTunnel);
        assert_eq!(policy.decide(now, Ready, Ready), Action::None);
    }

    #[test]
    fn an_ambiguous_or_live_process_is_not_duplicated() {
        for state in [
            (Ready, Ready),
            (Ready, Uncertain),
            (Uncertain, Ready),
            (Uncertain, Gone),
            (Uncertain, Uncertain),
        ] {
            assert_eq!(
                Policy::default().decide(Instant::now(), state.0, state.1),
                Action::None
            );
        }
    }

    #[test]
    fn independent_backoff_survives_short_crash_loops_and_resets_after_stability() {
        let origin = Instant::now();
        let at = |s| origin + Duration::from_secs(s);
        let mut policy = Policy::default();
        assert_eq!(policy.decide(at(0), Gone, Ready), Action::StartOwner);
        assert_eq!(policy.decide(at(1), Gone, Ready), Action::None);
        assert_eq!(policy.decide(at(2), Ready, Gone), Action::StartTunnel);
        assert_eq!(policy.decide(at(6), Gone, Ready), Action::StartOwner);
        assert_eq!(policy.decide(at(7), Ready, Ready), Action::None);
        assert_eq!(policy.decide(at(13), Gone, Ready), Action::None);
        assert_eq!(policy.decide(at(18), Gone, Ready), Action::StartOwner);
        assert_eq!(policy.decide(at(19), Ready, Ready), Action::None);
        assert_eq!(policy.decide(at(90), Ready, Ready), Action::None);
        assert_eq!(policy.decide(at(91), Gone, Ready), Action::StartOwner);
        assert_eq!(policy.decide(at(97), Gone, Ready), Action::StartOwner);
    }
}
