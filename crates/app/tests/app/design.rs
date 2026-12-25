//! The second design: chosen in the settings, with the same speakers, gestures and layouts as the
//! classic one.

use crate::support::*;
use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::paths;
use neumann_control_app::texts;
use neumann_control_core::settings::{
    self, ColorChoice, Design, GroupSettings, GroupStrip, Linkable, Settings, StripElement,
    WindowPosition, SETTINGS_FILE,
};
use neumann_control_core::simulator::SimulatedModel;
use serde_json::json;

/// The other design's strips are wider or narrower: with the old size kept, the window would cut
/// them off or stand half empty.
#[test]
fn another_design_is_saved_and_the_window_fitted_anew_where_it_stands() {
    let (_simulator, directory, mut harness) = connected_speaker(SimulatedModel::Kh120Ii);
    harness.get_by_label(texts::SETTINGS.get()).click();
    harness.run_steps(3);
    harness.get_by_label(texts::DESIGN_PLAIN.get()).click();
    harness.run_steps(6);
    let stored = settings::load(&directory.path().join(SETTINGS_FILE));
    assert_eq!(stored.desk.design, Design::Plain);
    assert_eq!(stored.window, None, "the size of the other design");
    let place = WindowPosition {
        x: SAVED_WINDOW.x,
        y: SAVED_WINDOW.y,
    };
    assert_eq!(stored.window_place, Some(place));
}

/// The app with `models` on the desk in the plain design, all read once.
fn plain_desk(models: &[SimulatedModel], change: impl FnOnce(&mut Settings)) -> Desk {
    desk_with(
        models,
        |_| {},
        |settings| {
            settings.desk.design = Design::Plain;
            change(settings);
        },
    )
}

const GROUP: &str = "Front";

fn group_of_first_two(linked: Vec<Linkable>, strip: GroupStrip) -> GroupSettings {
    GroupSettings {
        name: GROUP.to_owned(),
        color: 0,
        color_choice: ColorChoice::Default,
        members: vec![
            "serial:SIM0000000".to_owned(),
            "serial:SIM0000001".to_owned(),
        ],
        linked,
        strip,
    }
}

fn button(harness: &Harness<'static, NeumannApp>, label: &str) -> egui::Rect {
    harness.get_by_role_and_label(Role::Button, label).rect()
}

fn level_faders(harness: &Harness<'static, NeumannApp>) -> Vec<egui::Rect> {
    harness
        .query_all_by_role_and_label(Role::Slider, texts::LEVEL.get())
        .map(|node| node.rect())
        .collect()
}

/// Every control of the default strip is there in the plain design too, by the same name, and
/// writes what it writes in the classic one.
#[test]
fn the_plain_strip_offers_and_writes_what_the_classic_one_does() {
    let (simulators, _directory, mut harness) = plain_desk(&[SimulatedModel::Kh750], |_| {});
    let words = [
        texts::MUTE_OUTPUT_A,
        texts::MUTE_OUTPUT_B,
        texts::IDENTIFY,
        texts::EQ,
        texts::DETAILS,
    ];
    for word in words {
        button(&harness, word.get());
    }
    harness.get_by_role_and_label(Role::ComboBox, "Eingangs-Interface");
    harness
        .get_by_role_and_label(Role::Button, texts::MUTE_OUTPUT_B.get())
        .click();
    harness.run_steps(2);
    writes_answered(&mut harness, &simulators[0]);
    assert_eq!(sets(&simulators[0], "/audio/out2/mute"), [json!(true)]);
}

/// The spoken text of a gathered value starting with `label`, once the speaker reported it.
fn gathered_value(harness: &mut Harness<'static, NeumannApp>, label: &str) -> String {
    let find = |harness: &Harness<'static, NeumannApp>| {
        harness
            .query_all_by_role(Role::Label)
            .filter_map(|node| node.accesskit_node().value())
            .find(|text| text.starts_with(label) && text.trim_end().len() > label.len())
    };
    wait_until(harness, label, |harness| find(harness).is_some());
    find(harness).expect("just seen")
}

/// Without the captions of the classic strip the values still say what they are.
#[test]
fn the_plain_strip_names_its_values_for_screen_readers() {
    let (_simulators, _directory, mut harness) = plain_desk(&[SimulatedModel::Kh750], |_| {});
    gathered_value(&mut harness, "Aktueller Eingang");
    gathered_value(&mut harness, "Temperatur");
}

/// What is wrong stands below the fader: above it, a line that comes and goes would move the
/// faders of the whole desk.
#[test]
fn a_warning_is_shown_in_words_without_moving_the_faders() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
    let (simulators, _directory, mut harness) = plain_desk(&models, |_| {});
    let before = level_faders(&harness);
    simulators[0].set_value(paths::WARNINGS, json!(["OVERTEMPERATURE"]));
    wait_for_label(&mut harness, "OVERTEMPERATURE");
    harness.run_steps(2);
    assert_eq!(level_faders(&harness), before);
}

#[test]
fn the_faders_of_different_models_stand_on_one_line() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
    let (_simulators, _directory, mut harness) = plain_desk(&models, |stored| {
        stored.groups = vec![GroupSettings {
            members: vec!["serial:SIM0000000".to_owned()],
            ..group_of_first_two(Vec::new(), GroupStrip::Shown)
        }];
    });
    harness.run_steps(3);
    let faders = level_faders(&harness);
    assert_eq!(faders.len(), 2);
    assert_eq!(
        faders[0].top(),
        faders[1].top(),
        "below a head and without one"
    );
    let master = harness
        .get_by_role_and_label(Role::Slider, texts::MASTER_LEVEL.get())
        .rect();
    assert_eq!(master.top(), faders[0].top());
}

/// The head takes the place of the group's strip: it mutes and moves every member.
#[test]
fn a_groups_head_mutes_and_moves_its_members() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
    let (simulators, _directory, mut harness) = plain_desk(&models, |stored| {
        stored.groups = vec![group_of_first_two(Vec::new(), GroupStrip::Shown)];
    });
    let head = harness
        .get_by_role_and_label(Role::Slider, &texts::group_level(GROUP))
        .rect();
    assert!(
        head.width() > head.height(),
        "it lies over the strips: {head:?}"
    );
    let first = level_faders(&harness)[0];
    assert!(head.bottom() < first.top());
    // The head spans its strips: its mute ends where the last strip's own mutes end, give or
    // take the strip's margin.
    let mute = button(&harness, &texts::group_mute(GROUP));
    let last_strip = button(&harness, texts::MUTE_OUTPUT_B.get());
    let beyond = mute.right() - last_strip.right();
    assert!(
        (0.0..10.0).contains(&beyond),
        "{mute:?} over {last_strip:?}"
    );
    harness
        .get_by_role_and_label(Role::Button, &texts::group_mute(GROUP))
        .click();
    harness.run_steps(2);
    harness.drag_at(head.center());
    harness.run_steps(1);
    harness.hover_at(head.center() - egui::vec2(30.0, 0.0));
    harness.run_steps(1);
    harness.drop_at(head.center() - egui::vec2(30.0, 0.0));
    harness.run_steps(2);
    for simulator in &simulators {
        writes_answered(&mut harness, simulator);
        assert_eq!(sets(simulator, MUTE_POINTER), [json!(true)]);
        let levels = level_sets(simulator);
        assert!(levels.len() == 1 && levels[0] < 100.0, "{levels:?}");
    }
}

/// A group of one has no fader on its head: its only strip has the same one right below.
#[test]
fn a_group_of_one_has_a_head_without_a_fader() {
    let (_simulators, _directory, harness) = plain_desk(&[SimulatedModel::Kh120Ii], |stored| {
        stored.groups = vec![group_of_first_two(Vec::new(), GroupStrip::Shown)];
    });
    let label = texts::group_level(GROUP);
    assert!(harness
        .query_by_role_and_label(Role::Slider, &label)
        .is_none());
    button(&harness, &texts::group_mute(GROUP));
}

/// "Show group strip" off takes the head away as it takes the classic strip.
#[test]
fn a_hidden_group_strip_has_no_head() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
    let (_simulators, _directory, harness) = plain_desk(&models, |stored| {
        stored.groups = vec![group_of_first_two(Vec::new(), GroupStrip::Hidden)];
    });
    assert!(harness.query_by_label(GROUP).is_none());
    assert_eq!(level_faders(&harness).len(), 2);
}

#[test]
fn the_masters_dim_button_lowers_every_speaker_and_brings_the_levels_back() {
    for compact in [false, true] {
        let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
        let (simulators, _directory, mut harness) =
            plain_desk(&models, |stored| stored.desk.compact = compact);
        for _ in 0..2 {
            // One button: the toolbar's own would stand beside the master's.
            harness
                .get_by_role_and_label(Role::Button, texts::DIM.get())
                .click();
            harness.run_steps(2);
            for simulator in &simulators {
                writes_answered(&mut harness, simulator);
            }
            harness.run_steps(4);
        }
        for simulator in &simulators {
            assert_eq!(level_sets(simulator), [80.0, 100.0], "compact {compact}");
        }
    }
}

/// The classic rows let a group stand for its members; the plain ones show both, and a linked
/// setting still goes to every member.
#[test]
fn plain_rows_show_a_groups_members_below_it() {
    let models = [SimulatedModel::Kh120Ii, SimulatedModel::Kh750];
    let (simulators, _directory, mut harness) = plain_desk(&models, |stored| {
        stored.desk.compact = true;
        stored.groups = vec![group_of_first_two(vec![Linkable::Mute], GroupStrip::Shown)];
    });
    let group = button(&harness, GROUP);
    let monitor = button(&harness, KH120_DEVICE_NAME);
    let subwoofer = button(&harness, KH750_DEVICE_NAME);
    assert!(group.top() < monitor.top() && monitor.top() < subwoofer.top());
    assert_eq!(monitor.left(), subwoofer.left());
    harness
        .query_all_by_role_and_label(Role::Button, texts::MUTE.get())
        .next()
        .expect("the first member's mute")
        .click();
    harness.run_steps(2);
    for simulator in &simulators {
        writes_answered(&mut harness, simulator);
        assert_eq!(sets(simulator, MUTE_POINTER), [json!(true)]);
    }
}

/// While customising, each value stands at its place in the layout, so it can be hidden there.
#[test]
fn a_gathered_value_can_be_hidden_by_its_menu() {
    let (_simulators, directory, mut harness) = plain_desk(&[SimulatedModel::Kh750], |_| {});
    let name = gathered_value(&mut harness, "Temperatur");
    harness.get_by_label(&name).click_secondary();
    harness.run_steps(2);
    harness.get_by_label(texts::HIDE.get()).click();
    harness.run_steps(3);
    let stored = settings::load(&directory.path().join(SETTINGS_FILE));
    let layout = &stored.desk.strip_layouts[KH750_PRODUCT];
    let temperature = StripElement::Path(paths::path(paths::TEMPERATURE));
    assert!(!layout.below.contains(&temperature), "{name:?} {layout:?}");
}

/// A first window is as large as the desk needs, also in the plain design.
#[test]
fn a_first_plain_window_shows_the_whole_strip_and_little_more() {
    let (_simulators, _directory, mut harness) = plain_desk(&[SimulatedModel::Kh120Ii], |stored| {
        stored.window = None;
    });
    harness.run_steps(8);
    let window = harness.ctx.content_rect();
    let eq = button(&harness, texts::EQ.get());
    assert!(window.contains_rect(eq), "{eq:?} in {window:?}");
    assert!(window.bottom() - eq.bottom() < 40.0, "{eq:?} in {window:?}");
}
