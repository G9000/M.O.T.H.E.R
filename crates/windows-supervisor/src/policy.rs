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
