//! The compact mode: one row per ungrouped speaker and per group (in the plain design per member
//! too), the master at the bottom. The rows' gestures mean the same as on the desk and go the same
//! way to the speakers.

use eframe::egui::{Context, Id, ScrollArea, Ui, Vec2, ViewportCommand};
use neumann_control_core::catalog::Catalog;
use neumann_control_core::settings::Design;

use super::desk::{
    all_muted, keep_content, layout_owner_of, levels, members_of, scroll_bars, DeskAction,
    CONTENT_ID,
};
use super::{NeumannApp, COMPACT_SCROLL_ID};
use crate::compact_layout;
use crate::fader::output_level_range;
use crate::groups::{
    compact_rows, group_tint, layout, own_tint, plain_rows, reference_level, sections,
    shared_level, speaker_tint, CompactRow,
};
use crate::layout_owner::stored;
use crate::texts;
use crate::ui_kit::theme::tint_color;
use crate::views::compact::{self, SharedRow};
use crate::window_fit::WindowFit;
use crate::window_placement::min_size;

impl NeumannApp {
    pub(super) fn show_compact(&mut self, ui: &mut Ui) {
        if self.speakers.is_empty() {
            ui.weak(texts::NO_SPEAKERS_COMPACT);
            self.watch_fit(ui.ctx());
            return;
        }
        let catalog = Catalog::embedded();
        let desk = self.settings.desk.clone();
        let ids = self.member_ids();
        let items = layout(&self.settings.order, &self.settings.groups, &ids);
        let groups = &self.settings.groups;
        let rows = match desk.design {
            Design::Classic => compact_rows(&items, groups, &ids),
            Design::Plain => plain_rows(&sections(&items, groups, &ids)),
        };
        let floor = desk.meter_floor.db();
        let now = ui.input(|input| input.time);
        let mut actions = Vec::new();
        // auto_shrink off: the scroll area takes all of it.
        let room = ui.available_size();
        let content_id = Id::unique(COMPACT_SCROLL_ID).with(CONTENT_ID);
        // Both ways: below the rows' width the window scrolls instead of hiding mute.
        let scroll = ScrollArea::both()
            .id_salt(COMPACT_SCROLL_ID)
            .auto_shrink([false, false])
            .scroll_bar_visibility(scroll_bars(ui, content_id, room))
            .show(ui, |ui| {
                let plain = desk.design == Design::Plain;
                if plain {
                    ui.spacing_mut().item_spacing.y = compact::PLAIN_ROW_GAP;
                }
                for (place, row) in rows.iter().enumerate() {
                    if plain && place > 0 && matches!(row, CompactRow::Group(_)) {
                        compact::divider(ui);
                    }
                    match *row {
                        CompactRow::Speaker(index) => {
                            let colors = &self.settings.strip_colors;
                            let tint = match desk.design {
                                Design::Classic => {
                                    speaker_tint(&self.settings.groups, colors, &ids[index])
                                }
                                Design::Plain => own_tint(colors, &ids[index]),
                            };
                            let color = tint_color(ui.ctx(), &tint);
                            let speaker = &mut self.speakers[index];
                            let key = speaker.state.key.clone();
                            let owner = layout_owner_of(&speaker.state, &ids[index]);
                            let stored = stored(
                                &desk.compact_layouts,
                                &desk.speaker_compact_layouts,
                                desk.layouts_per_speaker,
                                &owner,
                            );
                            let buttons = compact_layout::resolve(
                                stored.map(Vec::as_slice),
                                &owner.product,
                                catalog,
                            );
                            let state = &mut speaker.state;
                            let response = ui
                                .push_id(state.instance, |ui| {
                                    compact::speaker(ui, state, catalog, &desk, &buttons, color)
                                })
                                .inner;
                            actions.push(DeskAction::Commands(index, response.commands));
                            if response.open_eq {
                                actions.push(DeskAction::OpenEq(key.clone()));
                            }
                            if response.open_panel {
                                actions.push(DeskAction::OpenPanel(key));
                            }
                            if let Some(change) = response.layout {
                                actions.push(DeskAction::CompactLayout(owner, change));
                            }
                        }
                        CompactRow::Group(group) => {
                            let settings = &self.settings.groups[group];
                            let members = members_of(settings, &ids);
                            let shown = self.shared_row(&members, floor, now);
                            let color = tint_color(ui.ctx(), &group_tint(settings));
                            let response = ui
                                .push_id((texts::GROUP, group), |ui| {
                                    compact::group(ui, settings, color, desk.design, shown)
                                })
                                .inner;
                            actions.push(DeskAction::Group(group, response));
                        }
                    }
                }
                if self.settings.desk.show_master {
                    if plain {
                        compact::divider(ui);
                    }
                    let everyone: Vec<usize> = (0..self.speakers.len()).collect();
                    let shown = self.shared_row(&everyone, floor, now);
                    let dimmed = self.is_dimmed();
                    let response = compact::master(ui, desk.design, shown, dimmed);
                    actions.push(DeskAction::Master(response));
                }
            });
        keep_content(ui, content_id, scroll.content_size);
        self.fit_window(ui.ctx(), room, scroll.content_size);
        for action in actions {
            self.apply_desk_action(action, catalog, &ids, now);
        }
    }

    fn shared_row(&self, members: &[usize], floor: f64, now: f64) -> SharedRow {
        let states = self.states(members);
        let inputs: Vec<f64> = states
            .iter()
            .filter_map(|state| state.loudest_input(now))
            .collect();
        let range = output_level_range();
        let message = states.iter().find_map(|state| {
            let message = texts::describe_message(state.message.as_ref()?);
            Some(texts::member_message(&state.display_name(), &message))
        });
        SharedRow {
            level: shared_level(&levels(&states), &range),
            muted: all_muted(&states),
            loudest: reference_level(&inputs),
            range,
            floor,
            message,
        }
    }

    /// Desk to compact or back: the window the new mode last had comes back, fitted onto the
    /// monitors there are now, else it is fitted to the content.
    pub(super) fn toggle_compact(&mut self, context: &Context) {
        // Edit mode drags strip elements; compact buttons change by right click instead.
        self.editing = false;
        self.keep_window();
        let target = self.settings.switch_mode(None);
        log::debug!(
            "mode switch (compact {}): now {target:?}",
            self.settings.desk.compact
        );
        self.save_settings();
        // Only a geometry of the new mode may be kept for it; a maximised window reports none
        // and would otherwise leave the old mode's geometry to be saved for the new one.
        self.window = target;
        let compact = self.settings.desk.compact;
        self.window_fit = target
            .is_none()
            .then(|| WindowFit::for_mode(compact, self.settings.desk.design));
        // Each mode has its least size: the desk's toolbar needs more room.
        context.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::from(min_size(
            compact,
            self.settings.desk.design,
        ))));
        // Without a size of its own the fit sizes the window: a first size sent beside it looked
        // like the user's and ended the fit.
        match (target, self.settings.place_of_mode()) {
            (Some(geometry), _) => self.restore_window(context, geometry),
            (None, Some(place)) => self.restore_place(context, place),
            (None, None) => {}
        }
    }
}
