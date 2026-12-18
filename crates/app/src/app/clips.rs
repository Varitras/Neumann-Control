//! The clip history on the app side: the count for the toolbar, the clip list window, and the
//! resets of one speaker, of all, and when counting is switched on again.

use eframe::egui::{Context, Ui, Vec2};
use time::OffsetDateTime;

use super::window_places::WindowKind;
use super::{local_now, NeumannApp};
use crate::clip_log::MeterSide;
use crate::state_history::clock_at;
use crate::texts;
use crate::views::clip_list::{self, ClipListAction, ClipListView, ClipRow};

impl NeumannApp {
    /// The clips of all speakers for the toolbar; `None` while there are none or clips are not
    /// counted.
    pub(super) fn counted_clips(&self) -> Option<usize> {
        if !self.settings.desk.clip_history {
            return None;
        }
        let total: u32 = self
            .speakers
            .iter()
            .map(|speaker| speaker.state.clips.total())
            .sum();
        (total > 0).then_some(total as usize)
    }

    pub(super) fn toggle_clip_list(&mut self) {
        self.clip_list_open = !self.clip_list_open;
    }

    /// Clears every speaker's clips; the list counts from `now`.
    pub(super) fn reset_all_clips(&mut self, now: f64) {
        for speaker in &mut self.speakers {
            speaker.state.clips.clear(now);
        }
        self.clips_since = now;
    }

    /// Counting switched on again: what was counted meanwhile does not show up.
    pub(super) fn clip_counting_changed(&mut self, before: bool, now: f64) {
        let switched_on = !before && self.settings.desk.clip_history;
        if switched_on {
            self.reset_all_clips(now);
        }
        if !self.settings.desk.clip_history {
            self.clip_list_open = false;
        }
    }

    /// "2 Clips seit 13:05" for a speaker's panel; `None` while clips are not counted.
    pub(super) fn clip_line(
        &self,
        index: usize,
        now: f64,
        wall_now: OffsetDateTime,
    ) -> Option<String> {
        if !self.settings.desk.clip_history {
            return None;
        }
        let clips = &self.speakers[index].state.clips;
        let since = clips.since().unwrap_or(self.clips_since);
        let since = clock_text(wall_now, now, since);
        Some(texts::clip_line(clips.total() as usize, &since))
    }

    pub(super) fn show_clip_list(&mut self, ui: &mut Ui) {
        let counting = self.settings.desk.clip_history;
        if !self.clip_list_open || !counting {
            return;
        }
        let context: Context = ui.ctx().clone();
        let now = ui.input(|input| input.time);
        let wall_now = local_now();
        let (rows, dropped) = self.clip_rows(now, wall_now);
        let since = clock_text(wall_now, now, self.clips_since);
        let viewport = clip_list::viewport();
        let size = Vec2::from(clip_list::CLIP_LIST_SIZE);
        let opening = self.opening(&context, viewport, WindowKind::ClipList, 0, size);
        let view = ClipListView {
            since: &since,
            rows: &rows,
            dropped,
        };
        let action = clip_list::show(&context, opening, view);
        self.remember_place(&context, viewport, WindowKind::ClipList);
        match action {
            ClipListAction::None => {}
            ClipListAction::Close => self.clip_list_open = false,
            ClipListAction::ResetAll => self.reset_all_clips(now),
        }
    }

    /// Every speaker's clips, newest first, and whether a speaker dropped older ones.
    fn clip_rows(&self, now: f64, wall_now: OffsetDateTime) -> (Vec<ClipRow>, bool) {
        let mut found = Vec::new();
        let mut dropped = false;
        for speaker in &self.speakers {
            let state = &speaker.state;
            dropped |= state.clips.dropped_any();
            let name = state.display_name();
            for event in state.clips.events() {
                found.push((event.time, name.clone(), event.side, event.channel));
            }
        }
        found.sort_by(|left, right| right.0.total_cmp(&left.0));
        let rows = found
            .into_iter()
            .map(|(time, speaker, side, channel)| ClipRow {
                time: clock_text(wall_now, now, time),
                speaker,
                channel: channel_text(side, channel),
            })
            .collect();
        (rows, dropped)
    }
}

fn clock_text(wall_now: OffsetDateTime, now: f64, time: f64) -> String {
    let clock = clock_at(wall_now, now, time);
    texts::clock_minutes(clock.hour, clock.minute)
}

/// "Eingang A", "Ausgang Sub".
fn channel_text(side: MeterSide, channel: usize) -> String {
    let input = side == MeterSide::Input;
    let names = if input {
        texts::INPUT_CHANNELS
    } else {
        texts::OUTPUT_CHANNELS
    };
    texts::clip_channel(input, &texts::channel_name(names, channel))
}
