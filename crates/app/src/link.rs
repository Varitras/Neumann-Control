//! Whether a speaker was reachable, in standby or unreachable, over the trend's window. A speaker
//! in standby does not answer either, so standby is inferred from the standby countdown: only a
//! countdown seen falling to its last minute, read just before the loss, makes a gap standby.

use crate::trend::Trend;

/// The last reported countdown (minutes left) at or below which a loss counts as standby. The
/// countdown reports whole minutes and is read every two seconds, so the last reading before
/// standby shows 1 or 0.
const STANDBY_EDGE_MINUTES: f64 = 1.0;
/// A countdown reading older than this (UI seconds) says nothing about the moment of the loss.
const COUNTDOWN_FRESH_SECONDS: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Reachable,
    /// Probably: the countdown ran out just before the speaker stopped answering.
    Standby,
    Unreachable,
}

/// A countdown reading: minutes left, and when (UI seconds) it was read.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reading {
    minutes: f64,
    time: f64,
}

#[derive(Clone, Debug, Default)]
pub struct LinkTracker {
    trend: Trend<Link>,
    /// The countdown's last reading in the current connection.
    last: Option<Reading>,
    /// The countdown went down at least once in the current connection; a countdown that only
    /// ever read 0 (the simulator) or stood still tells nothing.
    fell: bool,
}

impl LinkTracker {
    pub fn trend(&self) -> &Trend<Link> {
        &self.trend
    }

    pub fn connected(&mut self, now: f64) {
        self.last = None;
        self.fell = false;
        self.trend.record(now, Some(Link::Reachable));
    }

    pub fn countdown(&mut self, minutes: f64, now: f64) {
        let went_down = self.last.is_some_and(|last| minutes < last.minutes);
        self.fell |= went_down;
        self.last = Some(Reading { minutes, time: now });
    }

    /// The speaker stopped answering. Only the change from reachable is classified: a second
    /// loss event of the same outage keeps the first one's verdict.
    pub fn lost(&mut self, now: f64, serial_mismatch: bool) {
        let reachable = self.trend.value_at(now) == Some(&Link::Reachable);
        if !reachable && !self.trend.is_empty() {
            return;
        }
        let standby = !serial_mismatch && self.countdown_ran_out(now);
        let link = if standby {
            Link::Standby
        } else {
            Link::Unreachable
        };
        self.trend.record(now, Some(link));
    }

    fn countdown_ran_out(&self, now: f64) -> bool {
        let Some(last) = self.last else {
            return false;
        };
        let fresh = now - last.time <= COUNTDOWN_FRESH_SECONDS;
        self.fell && fresh && last.minutes <= STANDBY_EDGE_MINUTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(tracker: &LinkTracker) -> Vec<Link> {
        tracker
            .trend()
            .points()
            .filter_map(|point| point.value)
            .collect()
    }

    fn counting_down(tracker: &mut LinkTracker, readings: &[(f64, f64)]) {
        for (minutes, time) in readings {
            tracker.countdown(*minutes, *time);
        }
    }

    #[test]
    fn a_loss_right_after_the_countdown_ran_out_counts_as_standby() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        counting_down(&mut tracker, &[(3.0, 10.0), (2.0, 70.0), (1.0, 130.0)]);
        tracker.lost(134.0, false);
        assert_eq!(kinds(&tracker), [Link::Reachable, Link::Standby]);
    }

    #[test]
    fn a_loss_with_time_left_counts_as_unreachable() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        counting_down(&mut tracker, &[(31.0, 10.0), (30.0, 70.0)]);
        tracker.lost(72.0, false);
        assert_eq!(kinds(&tracker), [Link::Reachable, Link::Unreachable]);
    }

    #[test]
    fn a_loss_without_a_countdown_counts_as_unreachable() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        tracker.lost(5.0, false);
        assert_eq!(kinds(&tracker), [Link::Reachable, Link::Unreachable]);
    }

    /// The simulator reports 0 all the time; a countdown that never fell tells nothing.
    #[test]
    fn a_countdown_that_never_fell_is_no_standby() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        counting_down(&mut tracker, &[(0.0, 2.0), (0.0, 4.0)]);
        tracker.lost(5.0, false);
        assert_eq!(kinds(&tracker), [Link::Reachable, Link::Unreachable]);
    }

    #[test]
    fn a_stale_countdown_is_no_standby() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        counting_down(&mut tracker, &[(2.0, 10.0), (1.0, 70.0)]);
        tracker.lost(200.0, false);
        assert_eq!(kinds(&tracker), [Link::Reachable, Link::Unreachable]);
    }

    #[test]
    fn a_second_loss_event_keeps_the_first_verdict() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        counting_down(&mut tracker, &[(2.0, 10.0), (1.0, 70.0)]);
        tracker.lost(72.0, false);
        tracker.lost(80.0, true);
        assert_eq!(kinds(&tracker), [Link::Reachable, Link::Standby]);
    }

    #[test]
    fn a_serial_mismatch_is_never_standby() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        counting_down(&mut tracker, &[(2.0, 10.0), (1.0, 70.0)]);
        tracker.lost(72.0, true);
        assert_eq!(kinds(&tracker), [Link::Reachable, Link::Unreachable]);
    }

    /// The new connection's countdown must not reach back into the gap before it.
    #[test]
    fn a_reconnect_marks_reachable_and_forgets_the_countdown() {
        let mut tracker = LinkTracker::default();
        tracker.connected(0.0);
        counting_down(&mut tracker, &[(2.0, 10.0), (1.0, 70.0)]);
        tracker.lost(72.0, false);
        tracker.connected(900.0);
        tracker.lost(905.0, false);
        assert_eq!(
            kinds(&tracker),
            [
                Link::Reachable,
                Link::Standby,
                Link::Reachable,
                Link::Unreachable
            ]
        );
    }
}
