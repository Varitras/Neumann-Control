//! Which channels of a speaker clipped, how often and when, since the log was last cleared. A
//! clip counts when a channel's entry of the clip list turns true; one held over several polls
//! counts once.

use std::collections::{BTreeMap, VecDeque};

use serde_json::Value;

/// The newest clip events kept per speaker; the counts go on beyond them.
pub const CLIP_EVENT_LIMIT: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MeterSide {
    Input,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipEvent {
    /// UI seconds.
    pub time: f64,
    pub side: MeterSide,
    pub channel: usize,
}

/// How often one channel clipped, and when last (UI seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelClips {
    pub count: u32,
    pub latest: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ClipLog {
    channels: BTreeMap<(MeterSide, usize), ChannelClips>,
    events: VecDeque<ClipEvent>,
    /// The channels clipping at the last reading, per side; empty when unknown.
    clipping: BTreeMap<MeterSide, Vec<bool>>,
    /// Events dropped beyond `CLIP_EVENT_LIMIT` since the last clear.
    dropped: usize,
    /// From when (UI seconds) the log counts: the first connection or the last clear.
    since: Option<f64>,
}

impl ClipLog {
    /// Takes a reading of a clip list (`m/in/clip`, `m/out/clip`).
    pub fn observe(&mut self, side: MeterSide, value: &Value, now: f64) {
        let Some(entries) = value.as_array() else {
            self.clipping.remove(&side);
            return;
        };
        let now_clipping: Vec<bool> = entries
            .iter()
            .map(|entry| entry.as_bool().unwrap_or(false))
            .collect();
        let before = self.clipping.get(&side).cloned().unwrap_or_default();
        for (channel, clipping) in now_clipping.iter().enumerate() {
            let was_clipping = before.get(channel).copied().unwrap_or(false);
            if *clipping && !was_clipping {
                self.count(side, channel, now);
            }
        }
        self.clipping.insert(side, now_clipping);
    }

    fn count(&mut self, side: MeterSide, channel: usize, now: f64) {
        let clips = self
            .channels
            .entry((side, channel))
            .or_insert(ChannelClips {
                count: 0,
                latest: now,
            });
        clips.count += 1;
        clips.latest = now;
        self.events.push_back(ClipEvent {
            time: now,
            side,
            channel,
        });
        if self.events.len() > CLIP_EVENT_LIMIT {
            self.events.pop_front();
            self.dropped += 1;
        }
    }

    /// The connection went away: the next clip reported counts as a new one.
    pub fn forget_edges(&mut self) {
        self.clipping.clear();
    }

    /// Forgets counts and events; a clip still going on is not counted again.
    pub fn clear(&mut self, now: f64) {
        self.channels.clear();
        self.events.clear();
        self.dropped = 0;
        self.since = Some(now);
    }

    /// The speaker connected; its first connection is where the counting begins. A new
    /// connection knows nothing of the clips before it, also after a move to another address
    /// that never went through a lost connection.
    pub fn start(&mut self, now: f64) {
        self.since.get_or_insert(now);
        self.forget_edges();
    }

    pub fn since(&self) -> Option<f64> {
        self.since
    }

    pub fn channel(&self, side: MeterSide, channel: usize) -> Option<ChannelClips> {
        self.channels.get(&(side, channel)).copied()
    }

    pub fn total(&self) -> u32 {
        self.channels.values().map(|clips| clips.count).sum()
    }

    /// Oldest first.
    pub fn events(&self) -> impl Iterator<Item = &ClipEvent> {
        self.events.iter()
    }

    /// Whether older events were dropped to keep the newest `CLIP_EVENT_LIMIT`.
    pub fn dropped_any(&self) -> bool {
        self.dropped > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn count(log: &ClipLog, side: MeterSide, channel: usize) -> u32 {
        log.channel(side, channel).map_or(0, |clips| clips.count)
    }

    #[test]
    fn a_held_clip_counts_once() {
        let mut log = ClipLog::default();
        log.observe(MeterSide::Input, &json!([false, false]), 0.0);
        log.observe(MeterSide::Input, &json!([true, false]), 0.1);
        log.observe(MeterSide::Input, &json!([true, false]), 0.2);
        assert_eq!(count(&log, MeterSide::Input, 0), 1);
        assert_eq!(log.channel(MeterSide::Input, 0).unwrap().latest, 0.1);
        assert_eq!(log.total(), 1);
    }

    #[test]
    fn a_new_clip_after_a_gap_counts_again() {
        let mut log = ClipLog::default();
        for (reading, time) in [
            ([true, false], 0.0),
            ([false, false], 0.1),
            ([true, true], 0.2),
        ] {
            log.observe(MeterSide::Output, &json!(reading), time);
        }
        assert_eq!(count(&log, MeterSide::Output, 0), 2);
        assert_eq!(count(&log, MeterSide::Output, 1), 1);
        assert_eq!(log.events().count(), 3);
    }

    #[test]
    fn a_clip_after_a_lost_connection_counts_again() {
        let mut log = ClipLog::default();
        log.observe(MeterSide::Input, &json!([true]), 0.0);
        log.forget_edges();
        log.observe(MeterSide::Input, &json!([true]), 5.0);
        assert_eq!(count(&log, MeterSide::Input, 0), 2);
    }

    /// A reading that is no list says nothing about the channels: the next true counts.
    #[test]
    fn a_reading_that_is_no_list_forgets_the_clipping_channels() {
        let mut log = ClipLog::default();
        log.observe(MeterSide::Input, &json!([true]), 0.0);
        log.observe(MeterSide::Input, &Value::Null, 0.1);
        log.observe(MeterSide::Input, &json!([true]), 0.2);
        assert_eq!(count(&log, MeterSide::Input, 0), 2);
    }

    #[test]
    fn the_sides_count_apart() {
        let mut log = ClipLog::default();
        log.observe(MeterSide::Input, &json!([true]), 0.0);
        log.observe(MeterSide::Output, &json!([false]), 0.0);
        assert_eq!(count(&log, MeterSide::Input, 0), 1);
        assert_eq!(count(&log, MeterSide::Output, 0), 0);
    }

    #[test]
    fn clear_forgets_counts_and_events() {
        let mut log = ClipLog::default();
        log.observe(MeterSide::Input, &json!([true]), 0.0);
        log.clear(0.05);
        assert_eq!(log.total(), 0);
        assert_eq!(log.since(), Some(0.05));
        assert_eq!(log.events().count(), 0);
        // Still clipping after the clear: a clip that goes on is not counted again.
        log.observe(MeterSide::Input, &json!([true]), 0.1);
        assert_eq!(log.total(), 0);
    }

    #[test]
    fn the_event_list_keeps_the_newest() {
        let mut log = ClipLog::default();
        for index in 0..=CLIP_EVENT_LIMIT {
            let time = index as f64;
            log.observe(MeterSide::Input, &json!([true]), time);
            log.observe(MeterSide::Input, &json!([false]), time + 0.5);
        }
        assert_eq!(log.events().count(), CLIP_EVENT_LIMIT);
        assert_eq!(log.events().next().unwrap().time, 1.0);
        assert!(log.dropped_any());
        assert_eq!(log.total(), CLIP_EVENT_LIMIT as u32 + 1);
    }
}
