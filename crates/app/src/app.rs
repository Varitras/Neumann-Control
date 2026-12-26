//! The window: owns the settings, one worker per speaker and the scan, and wires the views to
//! them. Worker events are drained once per frame; workers wake the window when they have news.

use std::collections::HashMap;
use std::net::SocketAddrV6;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Context, Id, Key, KeyboardShortcut, Modifiers, Ui, Vec2, ViewportCommand, ViewportId,
    ViewportInfo,
};
use neumann_control_core::address::parse_address;
use neumann_control_core::catalog::Catalog;
use neumann_control_core::discovery::{merge_found, Found};
use neumann_control_core::mask::mask_host;
use neumann_control_core::settings::{
    self, Language, LoadOutcome, Loaded, ManualSpeaker, Settings, WindowGeometry, WindowPosition,
};
use neumann_control_core::speaker::{Command, Event, Events, SpeakerHandle, Target};

use crate::desktop_entry::{self, EntryState, Places, Refusal, WriteError};
use crate::display;
use crate::file_dialog::{FileDialog, NativeFileDialog};
use crate::frame_limit::FrameLimit;
use crate::frame_stats::{FrameSample, FrameStats};
use crate::global_keys::{GlobalKeys, GlobalListener, SystemGlobalKeys};
use crate::groups::{delete_group, group_tint, member_id, set_membership, set_strip_color, Tint};
use crate::help::{Help, SystemHelp, UpdateCheck, MANUAL_FILE, WIKI_URL};
use crate::layout_owner::stored;
use crate::log_detail;
use crate::meter::MeterState;
use crate::panel_tabs::PanelTab;
use crate::rediscovery::Rediscovery;
use crate::scan_choice::ScanChoice;
use crate::shortcuts::{self, DeskShortcut};
use crate::spawner::{ScanResult, SpeakerSpawner};
use crate::state::{AllValuesState, SpeakerKey, SpeakerState};
use crate::status_leds::average_response_time;
use crate::strip_layout;
use crate::system_audio::{AudioDevice, SystemAudio};
use crate::targets::{
    duplicate_speakers, follow_moves, follow_reach, forget, is_found, remember_identity,
    remember_serial, same_speaker, targets,
};
use crate::texts;
use crate::ui_kit::eq_palette::{curve_key, CURVE_KEYS};
use crate::ui_kit::{fonts, labels, theme};
use crate::views::about::{self, AboutAction, UpdateView};
use crate::views::add_address::{self, AddAddressAction, AddAddressForm};
use crate::views::group_settings::{GroupEdit, MemberChoice};
use crate::views::groups_window::{self, GroupsAction, GroupsView};
use crate::views::remove_speaker::{self, RemoveAction};
use crate::views::scan_choice::{self as scan_choice_view, ScanChoiceAction};
use crate::views::settings_dialog::{
    self, MenuEntryRequest, MenuEntryView, Offered, SettingsAction,
};
use crate::views::toolbar::{self, ToolbarAction, ToolbarFacts};
use crate::views::{all_values, panel, wheel};
use crate::window_fit::WindowFit;
use crate::window_placement::{min_size, monitor_areas, MonitorArea};

mod clips;
mod compact;
mod desk;
mod desk_shortcuts;
mod eq;
mod eq_files;
mod full_scan;
mod history;
mod member_settings;
use member_settings::{forget_member_settings, rename_member_settings};
mod preset_dialogs;
mod system_volume;
mod window_places;

use window_places::WindowKind;

pub use history::TakeBackNotice;

const DESK_SCROLL_ID: &str = "desk";
const COMPACT_SCROLL_ID: &str = "compact";
const PANEL_VIEWPORT_ID: &str = "device_panel";
/// News from the workers is drawn at the meters' frame rate; drawing it sooner shows nothing more.
const NEWS_FRAME: Duration = crate::views::METER_FRAME;
const COMPACT_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::K);

struct Speaker {
    state: SpeakerState,
    handle: SpeakerHandle,
    events: Events,
    /// The old workers of a moved speaker, by the number their state gave them, read until they
    /// end: their answers to writes count.
    retired: Vec<(u64, Events)>,
}

/// A speaker's device panel, open in a window of its own.
struct OpenPanel {
    key: SpeakerKey,
    /// Fixed when it opens: the key can change while the speaker connects, the window stays.
    viewport: ViewportId,
    /// Opened again while open: the window comes to the front.
    focus: bool,
    /// The tab it shows; a panel opens on the overview.
    tab: PanelTab,
}

/// The speaker "Entfernen" was clicked for, while the confirmation is open. Key and address both,
/// because connecting can change the key meanwhile.
struct Removal {
    key: SpeakerKey,
    address: SocketAddrV6,
    name: String,
}

pub struct NeumannApp {
    settings_path: PathBuf,
    settings: Settings,
    spawner: Box<dyn SpeakerSpawner>,
    wake: Arc<dyn Fn() + Send + Sync>,
    speakers: Vec<Speaker>,
    /// Everything scans reported this session; names and models for the strips.
    found: Vec<Found>,
    scan: Option<Receiver<ScanResult>>,
    /// The running scan was started by the app itself: it opens no dialog and reports no failure.
    scan_silent: bool,
    rediscovery: Rediscovery,
    scan_choice: Option<ScanChoice>,
    notice: Option<texts::Text>,
    /// Why the settings are not saved in this run; `None` while they are. A file at the start
    /// that could be neither read nor set aside would be overwritten with what this run holds;
    /// without the folder's lock another app may hold the same file.
    unsaved_because: Option<texts::Text>,
    /// `main` started the log; not in a run without the folder's lock.
    writes_log: bool,
    add_address: Option<AddAddressForm>,
    removal: Option<Removal>,
    panels: Vec<OpenPanel>,
    groups_window: Option<desk::GroupsWindow>,
    settings_open: bool,
    /// A setting changed while the pointer was held (a colour dragged in its picker): saved
    /// once it is let go.
    settings_unsaved: bool,
    /// The desk's strips are being customized; not saved, a new start shows the desk as usual.
    editing: bool,
    window: Option<WindowGeometry>,
    awaited_window: Option<AwaitedWindow>,
    /// Own windows just opened at a place, in screen pixels, until they are seen there.
    placing: HashMap<ViewportId, WindowGeometry>,
    /// Own windows' places as seen the frame before.
    seen_places: HashMap<ViewportId, WindowGeometry>,
    /// Without a saved desk window, the window is sized to the desk until the user sizes it.
    window_fit: Option<WindowFit>,
    history: history::HistoryState,
    /// The clip list window is open.
    clip_list_open: bool,
    /// When (UI seconds) all clips were last reset; 0 is the app's start.
    clips_since: f64,
    eq_windows: Vec<eq::EqWindow>,
    preset_dialog: Option<preset_dialogs::PresetDialog>,
    system_audio: Box<dyn SystemAudio>,
    file_dialog: Box<dyn FileDialog>,
    help: Arc<dyn Help>,
    /// The "Über" dialog while it is open, with its update check.
    about: Option<UpdateView>,
    update_check: Option<UpdateCheck>,
    /// The Windows strip's meters, one per channel of the device.
    system_meters: Vec<MeterState>,
    /// The monitors there are now, so a window of its own opens on one of them.
    monitors: Vec<MonitorArea>,
    /// While dim is on: each speaker's level before.
    dimmed: Option<desk_shortcuts::DimmedLevels>,
    /// Dim is off again, but these speakers were not reached: their level once they are.
    dim_returns: desk_shortcuts::DimmedLevels,
    /// Hears the shortcuts from other programs; listening while the settings ask for it.
    global_keys: Box<dyn GlobalKeys>,
    global_listener: Option<GlobalListener>,
    /// Windows had none of the keys: not asked again until the setting is switched on anew.
    global_keys_taken: bool,
    frame_stats: FrameStats,
    /// Off in tests, whose frames would only wait.
    frame_limit: Option<FrameLimit>,
    /// How long the frame limit held this frame back, so the frame time logged next leaves it out.
    paused: Duration,
    /// The playback devices for the settings dialog, listed when it opens.
    audio_devices: Vec<AudioDevice>,
    /// What "like Windows" means, asked of Windows at the start.
    system_language: Language,
    /// Linux only: `None` where the app offers no menu entry.
    menu_entry: Option<MenuEntry>,
}

/// The Linux application menu entry: where it goes, its state as last read and what the last
/// button did.
struct MenuEntry {
    places: Places,
    state: EntryState,
    message: Option<String>,
}

impl MenuEntry {
    fn new(places: Places) -> MenuEntry {
        MenuEntry {
            places,
            state: EntryState::Absent,
            message: None,
        }
    }

    fn read(&mut self) {
        self.state = match std::env::current_exe() {
            Ok(executable) => desktop_entry::read_state(&self.places, &executable),
            Err(_) => EntryState::Refused {
                refusal: Refusal::NotAFile,
                removable: desktop_entry::is_removable(&self.places),
            },
        };
    }
}

/// Only Linux offers the entry: Windows shows the executable's own icon.
fn default_menu_entry_places() -> Option<Places> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    desktop_entry::places(
        std::env::var_os("XDG_DATA_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

impl NeumannApp {
    /// Loads the settings and starts a worker for every remembered speaker.
    pub fn new(
        context: &Context,
        settings_path: PathBuf,
        spawner: Box<dyn SpeakerSpawner>,
        system_audio: Box<dyn SystemAudio>,
        system_language: Language,
    ) -> NeumannApp {
        let loaded = settings::load_checked(&settings_path);
        NeumannApp::with_settings(
            context,
            settings_path,
            loaded,
            spawner,
            system_audio,
            system_language,
        )
    }

    /// With settings already loaded from `settings_path`, as the start does to place the window:
    /// a second load would set a file with values it does not understand aside a second time.
    pub fn with_settings(
        context: &Context,
        settings_path: PathBuf,
        loaded: Loaded,
        spawner: Box<dyn SpeakerSpawner>,
        system_audio: Box<dyn SystemAudio>,
        system_language: Language,
    ) -> NeumannApp {
        let Loaded { settings, outcome } = loaded;
        fonts::install(context);
        theme::apply(context, &theme::ColorChoices::of(&settings.desk));
        context.set_theme(theme::preference(settings.desk.theme));
        log_detail::apply(settings.desk.detailed_log);
        let repaint_context = context.clone();
        let mut app = NeumannApp {
            window: settings.window_of_mode(),
            awaited_window: AwaitedWindow::at_start(settings.window_of_mode()),
            placing: HashMap::new(),
            seen_places: HashMap::new(),
            window_fit: (settings.window_of_mode().is_none())
                .then(|| WindowFit::for_mode(settings.desk.compact, settings.desk.design)),
            settings_path,
            settings,
            spawner,
            wake: news_wake(repaint_context),
            speakers: Vec::new(),
            found: Vec::new(),
            scan: None,
            scan_silent: false,
            rediscovery: Rediscovery::default(),
            scan_choice: None,
            notice: texts::settings_notice(outcome),
            unsaved_because: match outcome {
                LoadOutcome::Untouchable => Some(texts::SETTINGS_UNTOUCHABLE),
                LoadOutcome::NotCopied => Some(texts::SETTINGS_NOT_COPIED),
                LoadOutcome::Read | LoadOutcome::PartlyUnderstood | LoadOutcome::SetAside => None,
            },
            writes_log: true,
            menu_entry: default_menu_entry_places().map(MenuEntry::new),
            add_address: None,
            removal: None,
            panels: Vec::new(),
            groups_window: None,
            settings_open: false,
            settings_unsaved: false,
            editing: false,
            history: history::HistoryState::default(),
            clip_list_open: false,
            clips_since: 0.0,
            eq_windows: Vec::new(),
            preset_dialog: None,
            system_audio,
            file_dialog: Box::new(NativeFileDialog),
            help: Arc::new(SystemHelp),
            about: None,
            update_check: None,
            system_meters: Vec::new(),
            monitors: Vec::new(),
            dimmed: None,
            dim_returns: Vec::new(),
            global_keys: Box::new(SystemGlobalKeys),
            global_listener: None,
            global_keys_taken: false,
            frame_stats: FrameStats::default(),
            frame_limit: None,
            paused: Duration::ZERO,
            audio_devices: Vec::new(),
            system_language,
        };
        app.sync_targets();
        app
    }

    /// The dialog the EQ import and export choose their files with; the tests' stand-in.
    pub fn set_file_dialog(&mut self, file_dialog: Box<dyn FileDialog>) {
        self.file_dialog = file_dialog;
    }

    /// What opens the manual and web pages and asks GitHub; the tests' stand-in.
    pub fn set_help(&mut self, help: Arc<dyn Help>) {
        self.help = help;
    }

    /// Keeps frames at least `MIN_FRAME_INTERVAL` apart, for the real window.
    pub fn limit_frame_rate(&mut self) {
        self.frame_limit = Some(FrameLimit::default());
    }

    /// Where the Linux menu entry goes; `None` offers none. The tests' stand-in for the home folder.
    pub fn set_menu_entry_places(&mut self, places: Option<Places>) {
        self.menu_entry = places.map(MenuEntry::new);
    }

    fn change_menu_entry(&mut self, request: MenuEntryRequest) {
        let Some(menu_entry) = &mut self.menu_entry else {
            return;
        };
        let message = match request {
            MenuEntryRequest::Write => {
                match std::env::current_exe()
                    .map_err(|_| WriteError::Refused(Refusal::NotAFile))
                    .and_then(|executable| desktop_entry::write(&menu_entry.places, &executable))
                {
                    Ok(()) => texts::MENU_ENTRY_WRITTEN.get().to_owned(),
                    Err(error) => {
                        log::warn!("menu entry not written: {error:?}");
                        texts::menu_entry_not_written(&error)
                    }
                }
            }
            MenuEntryRequest::Remove => match desktop_entry::remove(&menu_entry.places) {
                Ok(()) => texts::MENU_ENTRY_REMOVED.get().to_owned(),
                Err(error) => {
                    log::warn!("menu entry not removed: {error:?}");
                    texts::menu_entry_not_removed(&error)
                }
            },
        };
        menu_entry.message = Some(message);
        menu_entry.read();
    }

    pub fn set_global_keys(&mut self, global_keys: Box<dyn GlobalKeys>) {
        self.global_listener = None;
        self.global_keys = global_keys;
    }

    /// Starts workers for remembered speakers not shown yet and moves speakers whose entry now
    /// points at another address.
    fn sync_targets(&mut self) {
        for (key, address) in targets(&self.settings.manual) {
            let discovered = self
                .found
                .iter()
                .find(|found| is_found(found, &key, address));
            let existing = self.speakers.iter().position(|speaker| {
                same_speaker(&speaker.state.key, speaker.state.address, &key, address)
            });
            let Some(position) = existing else {
                let mut state = SpeakerState::new(key.clone(), address);
                state.discovered = discovered.cloned();
                if let SpeakerKey::Serial(serial) = &key {
                    state.remembered = self.settings.known.get(serial).cloned();
                }
                let (handle, events) = self.spawn(&key, address);
                self.speakers.push(Speaker {
                    state,
                    handle,
                    events,
                    retired: Vec::new(),
                });
                continue;
            };
            if discovered.is_some() {
                self.speakers[position].state.discovered = discovered.cloned();
            }
            if self.speakers[position].state.address != address {
                self.respawn(position, &key, address);
            }
        }
    }

    fn spawn(&self, key: &SpeakerKey, address: SocketAddrV6) -> (SpeakerHandle, Events) {
        let expected_serial = match key {
            SpeakerKey::Serial(serial) => Some(serial.clone()),
            SpeakerKey::Address(_) => None,
        };
        let target = Target {
            address,
            expected_serial,
        };
        self.spawner.spawn(target, Arc::clone(&self.wake))
    }

    fn respawn(&mut self, position: usize, key: &SpeakerKey, address: SocketAddrV6) {
        log::info!("speaker moved to {}", mask_host(&address));
        let (handle, events) = self.spawn(key, address);
        let speaker = &mut self.speakers[position];
        speaker.state.address = address;
        let worker = speaker.state.retire_outstanding();
        let old_events = std::mem::replace(&mut speaker.events, events);
        speaker.retired.push((worker, old_events));
        // What still waits in its inbox is dropped and so never answered: not written. What it
        // already took is answered on its own channel, read on until it ends.
        let old = std::mem::replace(&mut speaker.handle, handle);
        thread::spawn(move || old.abandon());
    }

    fn drain_events(&mut self, now: f64) {
        let mut connected = Vec::new();
        let mut renamed = Vec::new();
        let mut reached = Vec::new();
        for speaker in &mut self.speakers {
            drain_retired(speaker);
            while let Ok(event) = speaker.events.try_recv() {
                if let Event::Connected(identity) = &event {
                    connected.push((identity.clone(), speaker.state.address));
                }
                if let Event::Reached(address) = &event {
                    reached.push((speaker.state.address, *address));
                }
                let before = speaker.state.key.clone();
                speaker.state.apply(event, now);
                if speaker.state.key != before {
                    renamed.push((before, speaker.state.key.clone()));
                }
            }
        }
        let mut changed = false;
        for (before, after) in &reached {
            changed |= follow_reach(&mut self.settings.manual, *before, *after);
        }
        for (identity, address) in &connected {
            changed |= remember_serial(&mut self.settings.manual, &identity.serial, *address);
            changed |= remember_identity(&mut self.settings.known, identity);
        }
        for (before, after) in &renamed {
            changed |= self.follow_key(before, after);
        }
        if changed {
            self.save_settings();
        }
        if !connected.is_empty() {
            self.drop_duplicate_speakers();
        }
    }

    /// A speaker's key changed (its serial became known): everything that names the speaker by
    /// its key goes with it — its group, its place in the order, its open windows, its history
    /// and a dim waiting to go back.
    fn follow_key(&mut self, before: &SpeakerKey, after: &SpeakerKey) -> bool {
        for panel in self.panels.iter_mut().filter(|panel| panel.key == *before) {
            panel.key = after.clone();
        }
        for window in &mut self.eq_windows {
            window.rename_speaker(before, after);
        }
        if let Some(dialog) = &mut self.preset_dialog {
            dialog.rename_speaker(before, after);
        }
        if let Some(removal) = self
            .removal
            .as_mut()
            .filter(|removal| removal.key == *before)
        {
            removal.key = after.clone();
        }
        self.history.rename_speaker(before, after);
        let dim_levels = self
            .dimmed
            .iter_mut()
            .flatten()
            .chain(&mut self.dim_returns);
        for (key, _) in dim_levels.filter(|(key, _)| *key == *before) {
            *key = after.clone();
        }
        let (old, new) = (member_id(before), member_id(after));
        rename_member_settings(&mut self.settings, &old, &new)
    }

    /// One speaker reached at two addresses shows up twice until both connected.
    fn drop_duplicate_speakers(&mut self) {
        let keys: Vec<SpeakerKey> = self
            .speakers
            .iter()
            .map(|speaker| speaker.state.key.clone())
            .collect();
        for position in duplicate_speakers(&keys).into_iter().rev() {
            let speaker = self.speakers.remove(position);
            log::info!(
                "{} is a speaker already shown",
                mask_host(&speaker.state.address)
            );
            retire(speaker.handle);
        }
    }

    /// Starts a silent scan when the start or a speaker that stays unreachable calls for one; it
    /// follows remembered speakers to their new address and adds none.
    fn rediscover(&mut self, now: f64) {
        let followable = self
            .settings
            .manual
            .iter()
            .any(|entry| entry.serial.is_some());
        let unreachable_for = self
            .speakers
            .iter()
            .filter_map(|speaker| speaker.state.unreachable_since)
            .map(|since| now - since)
            .reduce(f64::max);
        let scanning = self.scan.is_some();
        if self
            .rediscovery
            .due(now, followable, unreachable_for, scanning)
        {
            log::info!("looking for remembered speakers again");
            self.scan = Some(self.spawner.scan());
            self.scan_silent = true;
        }
    }

    fn poll_scan(&mut self) {
        let Some(receiver) = &self.scan else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("the scan ended without a result".to_owned()),
        };
        self.scan = None;
        let silent = std::mem::take(&mut self.scan_silent);
        let found = match result {
            Ok(found) => merge_found(found),
            Err(reason) => {
                log::warn!("scan failed: {reason}");
                if !silent {
                    self.show_scan_failure();
                }
                return;
            }
        };
        log::info!("scan found {} speakers", found.len());
        let mut all = std::mem::take(&mut self.found);
        all.extend(found.iter().cloned());
        self.found = merge_found(all);
        if follow_moves(&mut self.settings.manual, &found) {
            self.save_settings();
        }
        self.sync_targets();
        if let Some(choice) = &self.scan_choice {
            self.scan_choice = Some(choice.again(&found, &self.shown_speakers()));
        }
    }

    /// The dialog shows the failure; after it was cancelled, the toolbar does.
    fn show_scan_failure(&mut self) {
        match &mut self.scan_choice {
            Some(choice) => *choice = choice.failed(),
            None => self.notice = Some(texts::SCAN_FAILED),
        }
    }

    fn shown_speakers(&self) -> Vec<(SpeakerKey, SocketAddrV6)> {
        self.speakers
            .iter()
            .map(|speaker| (speaker.state.key.clone(), speaker.state.address))
            .collect()
    }

    /// The dialogs already refused unparsable and listed addresses.
    fn add_speakers(&mut self, entries: Vec<ManualSpeaker>) {
        if entries.is_empty() {
            return;
        }
        for entry in &entries {
            if let Ok(address) = parse_address(&entry.address, entry.port) {
                log::info!("speaker added at {}", mask_host(&address));
            }
        }
        self.settings.manual.extend(entries);
        self.save_settings();
        self.sync_targets();
    }

    /// Stops the speaker's worker and forgets it in the settings: its manual entry, its group and
    /// its place in the order.
    fn remove_speaker(&mut self, removal: Removal) {
        // The shared rule: two serials at one address are two speakers.
        let position = self.speakers.iter().position(|speaker| {
            same_speaker(
                &speaker.state.key,
                speaker.state.address,
                &removal.key,
                removal.address,
            )
        });
        let (key, address) = match position {
            Some(position) => {
                let speaker = self.speakers.remove(position);
                retire(speaker.handle);
                (speaker.state.key, speaker.state.address)
            }
            None => (removal.key, removal.address),
        };
        log::info!("speaker at {} removed", mask_host(&address));
        let ids = [member_id(&key), member_id(&SpeakerKey::Address(address))];
        let settings = &mut self.settings;
        let mut forgotten = forget_member_settings(settings, &ids);
        if let SpeakerKey::Serial(serial) = &key {
            forgotten |= settings.known.remove(serial).is_some();
        }
        if forget(&mut settings.manual, &key, address) | forgotten {
            self.save_settings();
        }
    }

    /// For a run without the folder's lock: another app may hold the same settings file. What
    /// loading found stays said; it is the more particular reason.
    pub fn save_nothing(&mut self) {
        self.writes_log = false;
        let reason = *self
            .unsaved_because
            .get_or_insert(texts::FOLDER_NOT_WRITABLE);
        self.notice = self.notice.or(Some(reason));
    }

    fn save_settings(&mut self) {
        if let Some(reason) = self.unsaved_because {
            self.notice = Some(reason);
            return;
        }
        if let Err(error) = settings::save(&self.settings, &self.settings_path) {
            log::warn!("settings could not be saved ({})", error.kind());
            self.notice = Some(texts::SETTINGS_NOT_SAVED);
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let facts = ToolbarFacts {
            compact: self.settings.desk.compact,
            editing: self.editing,
            scanning: self.scan.is_some(),
            notice: self.notice,
            average_response_time: self.average_response_time(),
            // The plain design's master has a button for it.
            dimmed: self.is_dimmed() && !self.master_shows_dim(),
            clips: self.counted_clips(),
            clip_list_open: self.clip_list_open,
        };
        match toolbar::show(ui, &facts) {
            ToolbarAction::Scan => self.start_scan(),
            ToolbarAction::AddAddress => self.add_address = Some(AddAddressForm::default()),
            ToolbarAction::Groups => self.open_groups(None, false),
            ToolbarAction::Settings => {
                self.settings_open = true;
                self.audio_devices = self.system_audio.devices();
                if let Some(menu_entry) = &mut self.menu_entry {
                    menu_entry.message = None;
                    menu_entry.read();
                }
            }
            ToolbarAction::History => self.open_history(),
            ToolbarAction::Clips => self.toggle_clip_list(),
            ToolbarAction::ToggleCompact => self.toggle_compact(ui.ctx()),
            ToolbarAction::ToggleEditing => self.editing = !self.editing,
            ToolbarAction::Manual => self.open_manual(),
            ToolbarAction::Wiki => self.open_web(WIKI_URL),
            ToolbarAction::About => self.about = Some(UpdateView::NotAsked),
            ToolbarAction::Dim => {
                let now = ui.input(|input| input.time);
                self.apply_shortcut(DeskShortcut::Dim, now);
            }
            ToolbarAction::None => {}
        }
        // A field being edited keeps its keys (Ctrl+arrows, typed letters, Ctrl+K); a button
        // reached with Tab takes none.
        let editing_a_field = ui.ctx().text_edit_focused();
        if !editing_a_field && ui.input_mut(|input| input.consume_shortcut(&COMPACT_SHORTCUT)) {
            self.toggle_compact(ui.ctx());
        }
        if !editing_a_field {
            let now = ui.input(|input| input.time);
            for shortcut in ui.input_mut(shortcuts::pressed) {
                self.apply_shortcut(shortcut, now);
            }
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if self.settings.desk.compact {
                self.show_compact(ui);
            } else {
                self.show_desk(ui);
            }
        });
        self.show_panels(ui.ctx());
        self.show_dialog(ui);
        self.show_scan_choice(ui);
        self.show_removal(ui);
        self.show_about(ui);
        self.show_preset_dialog(ui);
        self.show_settings(ui);
        self.show_groups_window(ui);
        self.show_clip_list(ui);
        self.show_all_values(ui.ctx());
        self.show_eq_windows(ui.ctx());
        // After the EQ windows: where one is embedded in this window, its Ctrl+Z comes first.
        self.undo_shortcut(ui);
        self.show_history(ui);
        self.show_take_back_question(ui);
        let now = ui.input(|input| input.time);
        self.finish_history_frame(now);
    }

    fn show_all_values(&mut self, context: &Context) {
        let catalog = Catalog::embedded();
        for index in 0..self.speakers.len() {
            if self.speakers[index].state.all_values == AllValuesState::Idle {
                continue;
            }
            let viewport = all_values::viewport_of(&self.speakers[index].state);
            let open_before = self.speakers[..index]
                .iter()
                .filter(|speaker| speaker.state.all_values != AllValuesState::Idle)
                .count();
            let size = Vec2::from(all_values::DEFAULT_WINDOW_SIZE);
            let opening = self.opening(context, viewport, WindowKind::AllValues, open_before, size);
            let speaker = &mut self.speakers[index];
            for command in all_values::show(context, &mut speaker.state, catalog, opening) {
                speaker.handle.send(command);
            }
            self.remember_place(context, viewport, WindowKind::AllValues);
        }
    }

    /// Opens the speaker's panel, or brings it to the front when it is open.
    fn open_panel(&mut self, key: SpeakerKey) {
        if let Some(open) = self.panels.iter_mut().find(|panel| panel.key == key) {
            open.focus = true;
            return;
        }
        let viewport = ViewportId::from_hash_of(Id::unique(PANEL_VIEWPORT_ID).with(&key));
        self.panels.push(OpenPanel {
            key,
            viewport,
            focus: false,
            tab: PanelTab::default(),
        });
    }

    /// Every open device panel; one closes when its speaker is gone. It stays open while the
    /// speaker cannot be reached: its state history shows the gap, and writes are refused.
    fn show_panels(&mut self, context: &Context) {
        let speakers = &self.speakers;
        self.panels.retain(|panel| {
            speakers
                .iter()
                .any(|speaker| speaker.state.key == panel.key)
        });
        let mut closed = Vec::new();
        for panel in 0..self.panels.len() {
            if self.show_panel(context, panel) {
                closed.push(panel);
            }
        }
        for panel in closed.into_iter().rev() {
            self.panels.remove(panel);
        }
    }

    /// One panel; true when it is to close.
    fn show_panel(&mut self, context: &Context, panel: usize) -> bool {
        let open = &mut self.panels[panel];
        let Some(index) = self
            .speakers
            .iter()
            .position(|speaker| speaker.state.key == open.key)
        else {
            return true;
        };
        let viewport = open.viewport;
        let size = Vec2::from(panel::PANEL_WINDOW_SIZE);
        let opening = self.opening(context, viewport, WindowKind::Panel, panel, size);
        let open = &mut self.panels[panel];
        if std::mem::take(&mut open.focus) {
            context.send_viewport_cmd_to(viewport, ViewportCommand::Focus);
        }
        let catalog = Catalog::embedded();
        let ids = self.member_ids();
        let names: Vec<String> = self
            .settings
            .groups
            .iter()
            .map(|group| group.name.clone())
            .collect();
        let current = desk::group_of(&self.settings.groups, &ids[index]);
        let linked = current.map_or(Vec::new(), |group| {
            self.settings.groups[group].linked.clone()
        });
        let group_tint =
            current.map_or(Tint::None, |group| group_tint(&self.settings.groups[group]));
        let choice = panel::GroupChoice {
            names: &names,
            current,
            linked: &linked,
            color: self
                .settings
                .strip_colors
                .get(&ids[index])
                .cloned()
                .unwrap_or_default(),
            start_color: theme::tint_color(context, &group_tint)
                .unwrap_or(theme::Tokens::current(context).accent),
        };
        let group_copy = current.map(|group| self.settings.groups[group].clone());
        let mut members = current.map_or_else(Vec::new, |group| self.member_choices(group, &ids));
        let state = &mut self.speakers[index].state;
        let owner = desk::layout_owner_of(state, &ids[index]);
        let desk_settings = &self.settings.desk;
        let stored = stored(
            &desk_settings.strip_layouts,
            &desk_settings.speaker_strip_layouts,
            desk_settings.layouts_per_speaker,
            &owner,
        );
        let layout = state
            .identity
            .is_some()
            .then(|| strip_layout::resolve(stored, &owner.product, catalog));
        let wall_now = local_now();
        let clip_line = self.clip_line(index, context.input(|input| input.time), wall_now);
        let state = &mut self.speakers[index].state;
        let view = panel::PanelView {
            groups: &choice,
            layout: layout.as_ref(),
            tab: self.panels[panel].tab,
            wall_now,
            clip_line: clip_line.as_deref(),
            outputs_view: self.settings.desk.outputs_view,
            meter_floor: self.settings.desk.meter_floor.db(),
        };
        // A copy: the speaker's state is borrowed meanwhile; it goes back when it changed.
        let mut group = group_copy;
        let edit = group.as_mut().map(|settings| GroupEdit {
            palette: theme::group_color(context, settings.color),
            settings,
            members: &mut members,
        });
        let response = panel::show(context, viewport, opening, state, catalog, &view, edit);
        if let Some(tab) = response.tab {
            self.panels[panel].tab = tab;
        }
        self.remember_place(context, viewport, WindowKind::Panel);
        if let Some(change) = &response.layout {
            self.change_layout(&owner, change, catalog);
        }
        let now = context.input(|input| input.time);
        for command in response.commands {
            self.send_with_links(index, command, catalog, &ids, now);
        }
        if let (true, Some(current), Some(edited)) = (response.group_changed, current, group) {
            self.settings.groups[current] = edited;
            self.apply_members(current, &ids, &members);
            self.save_settings();
        }
        if let Some(group) = response.group {
            set_membership(&mut self.settings.groups, &ids[index], group);
            self.save_settings();
        }
        if response.manage_groups {
            self.open_groups(current, false);
        }
        if let Some(color) = response.color {
            set_strip_color(&mut self.settings.strip_colors, &ids[index], color);
            self.save_settings();
        }
        if let Some(linkable) = response.copy_to_group {
            self.copy_to_group(index, linkable, catalog, &ids, now);
        }
        if let Some(view) = response.outputs_view {
            self.settings.desk.outputs_view = view;
            self.save_settings();
        }
        if response.reset_clips {
            self.speakers[index].state.clips.clear(now);
        }
        let speaker = &self.speakers[index].state;
        if response.remove {
            self.removal = Some(Removal {
                key: speaker.key.clone(),
                address: speaker.address,
                name: speaker.display_name(),
            });
        }
        let key = speaker.key.clone();
        if response.open_eq {
            self.open_eq(key.clone());
        }
        if let Some(container) = &response.open_eq_on {
            self.open_eq_on(key.clone(), container);
        }
        if response.save_preset {
            self.open_preset_save(key.clone());
        }
        if response.load_preset {
            self.open_preset_load(key);
        }
        response.close || response.remove
    }

    /// Every speaker as the settings of group `index` list it, in desk order.
    fn member_choices(&self, index: usize, ids: &[String]) -> Vec<MemberChoice> {
        let groups = &self.settings.groups;
        self.speakers
            .iter()
            .zip(ids)
            .map(|(speaker, id)| {
                let current = desk::group_of(groups, id);
                MemberChoice {
                    name: speaker.state.display_name(),
                    elsewhere: current
                        .filter(|group| *group != index)
                        .map(|group| groups[group].name.clone()),
                    checked: current == Some(index),
                }
            })
            .collect()
    }

    /// Puts the speakers checked for group `index` in it and the others out of it.
    fn apply_members(&mut self, index: usize, ids: &[String], members: &[MemberChoice]) {
        let groups = &mut self.settings.groups;
        for (id, member) in ids.iter().zip(members) {
            let in_group = desk::group_of(groups, id) == Some(index);
            if member.checked != in_group {
                set_membership(groups, id, member.checked.then_some(index));
            }
        }
    }

    fn show_groups_window(&mut self, ui: &mut Ui) {
        let Some(window) = &self.groups_window else {
            return;
        };
        let count = self.settings.groups.len();
        let selected = window.selected.filter(|index| *index < count);
        let deleting = window.deleting;
        let context = ui.ctx().clone();
        let viewport = groups_window::viewport();
        let size = Vec2::from(groups_window::GROUPS_WINDOW_SIZE);
        let opening = self.opening(&context, viewport, WindowKind::Groups, 0, size);
        let ids = self.member_ids();
        let names: Vec<String> = self
            .settings
            .groups
            .iter()
            .map(|group| group.name.clone())
            .collect();
        let mut members = selected.map_or_else(Vec::new, |index| self.member_choices(index, &ids));
        let edit = selected.map(|index| {
            let settings = &mut self.settings.groups[index];
            GroupEdit {
                palette: theme::group_color(&context, settings.color),
                settings,
                members: &mut members,
            }
        });
        let view = GroupsView {
            names: &names,
            selected,
            deleting,
            edit,
        };
        let action = groups_window::show(&context, opening, view);
        self.remember_place(&context, viewport, WindowKind::Groups);
        if let Some(index) = selected {
            self.apply_members(index, &ids, &members);
        }
        let Some(window) = &mut self.groups_window else {
            return;
        };
        match action {
            GroupsAction::None => {}
            GroupsAction::Close => self.groups_window = None,
            GroupsAction::Select(index) => {
                window.selected = Some(index);
                window.deleting = false;
            }
            GroupsAction::Add => self.add_group(),
            GroupsAction::Changed => self.save_settings(),
            GroupsAction::Delete => window.deleting = true,
            GroupsAction::CancelDelete => window.deleting = false,
            GroupsAction::ConfirmDelete => {
                if let Some(index) = selected {
                    delete_group(&mut self.settings.groups, index);
                }
                self.open_groups(None, false);
                self.save_settings();
            }
        }
    }

    /// A scan from the toolbar or the empty desk: its choices show in the scan dialog.
    pub(super) fn start_scan(&mut self) {
        self.notice = None;
        self.scan = Some(self.spawner.scan());
        self.scan_silent = false;
        self.scan_choice = Some(ScanChoice::Scanning);
    }

    fn average_response_time(&self) -> Option<Duration> {
        if !self.settings.desk.show_response_times {
            return None;
        }
        average_response_time(self.speakers.iter().map(|speaker| &speaker.state))
    }

    fn show_settings(&mut self, ui: &mut Ui) {
        if !self.settings_open {
            return;
        }
        let labels = curve_labels();
        let context = ui.ctx().clone();
        let counting_before = self.settings.desk.clip_history;
        let design_before = self.settings.desk.design;
        let viewport = settings_dialog::viewport();
        let size = Vec2::from(settings_dialog::SETTINGS_WINDOW_SIZE);
        let opening = self.opening(&context, viewport, WindowKind::Settings, 0, size);
        let offered = Offered {
            global_shortcuts: self.global_keys.offered(),
            system_audio: self.system_audio.offered(),
            detailed_log: self.writes_log,
        };
        let action = settings_dialog::show(
            &context,
            opening,
            &mut self.settings,
            offered,
            &self.audio_devices,
            &labels,
            self.menu_entry.as_ref().map(|menu_entry| MenuEntryView {
                state: &menu_entry.state,
                message: menu_entry.message.as_deref(),
            }),
        );
        self.remember_place(&context, viewport, WindowKind::Settings);
        match action {
            SettingsAction::Changed => {
                theme::apply(ui.ctx(), &theme::ColorChoices::of(&self.settings.desk));
                ui.ctx()
                    .set_theme(theme::preference(self.settings.desk.theme));
                log_detail::apply(self.settings.desk.detailed_log);
                let now = ui.input(|input| input.time);
                self.clip_counting_changed(counting_before, now);
                if self.settings.desk.design != design_before {
                    self.refit_for_design(ui.ctx());
                }
                self.settings_unsaved = true;
            }
            SettingsAction::Close => self.settings_open = false,
            SettingsAction::MenuEntry(request) => self.change_menu_entry(request),
            SettingsAction::None => {}
        }
        // The dialog is embedded in the main window where there are no windows of their own.
        let held = |viewport| context.input_for(viewport, |input| input.pointer.any_down());
        let held = held(viewport) || held(ViewportId::ROOT);
        if settings_due(self.settings_unsaved, held, !self.settings_open) {
            self.settings_unsaved = false;
            self.save_settings();
        }
    }

    /// Another design needs another size: the window is fitted anew where it stands, unless it is
    /// maximized.
    fn refit_for_design(&mut self, context: &Context) {
        // Its strips are drawn at other places, so a customizing drag would land wrong.
        self.editing = false;
        self.keep_window();
        self.settings.forget_window_sizes();
        self.window = self.settings.window_of_mode();
        let compact = self.settings.desk.compact;
        let least = Vec2::from(min_size(compact, self.settings.desk.design));
        context.send_viewport_cmd(ViewportCommand::MinInnerSize(least));
        self.window_fit = self
            .window
            .is_none()
            .then(|| WindowFit::for_mode(compact, self.settings.desk.design));
    }

    /// From the exe's folder, where the release puts it next to the settings.
    fn open_manual(&mut self) {
        let manual = self.settings_path.with_file_name(MANUAL_FILE);
        if !manual.is_file() {
            log::warn!("the manual is not next to the executable");
            self.notice = Some(texts::MANUAL_MISSING);
            return;
        }
        if !self.help.open(&manual.to_string_lossy()) {
            log::warn!("the manual could not be opened");
            self.notice = Some(texts::MANUAL_NOT_OPENED);
        }
    }

    fn show_about(&mut self, ui: &mut Ui) {
        let Some(view) = &mut self.about else {
            return;
        };
        if let Some(result) = self.update_check.as_ref().and_then(UpdateCheck::result) {
            *view = UpdateView::Done(result);
            self.update_check = None;
        }
        match about::show(ui, view) {
            AboutAction::None => {}
            AboutAction::Close => {
                // A check still out finishes on its own; its answer is dropped.
                self.about = None;
                self.update_check = None;
            }
            AboutAction::CheckForUpdates => {
                *view = UpdateView::Checking;
                let wake = Arc::clone(&self.wake);
                self.update_check = Some(UpdateCheck::start(Arc::clone(&self.help), wake));
            }
            AboutAction::Open(url) => self.open_web(&url),
        }
    }

    fn open_web(&mut self, url: &str) {
        if !self.help.open(url) {
            log::warn!("the browser could not be started");
            self.notice = Some(texts::LINK_NOT_OPENED);
        }
    }

    fn show_removal(&mut self, ui: &mut Ui) {
        let Some(removal) = &self.removal else {
            return;
        };
        match remove_speaker::show(ui, &removal.name) {
            RemoveAction::None => {}
            RemoveAction::Cancel => self.removal = None,
            RemoveAction::Confirm => {
                if let Some(removal) = self.removal.take() {
                    self.remove_speaker(removal);
                }
            }
        }
    }

    fn show_dialog(&mut self, ui: &mut Ui) {
        let Some(form) = &mut self.add_address else {
            return;
        };
        match add_address::show(ui, form, &self.settings.manual) {
            AddAddressAction::None => {}
            AddAddressAction::Cancel => self.add_address = None,
            AddAddressAction::Add(manual) => {
                self.add_address = None;
                self.add_speakers(vec![manual]);
            }
        }
    }

    fn show_scan_choice(&mut self, ui: &mut Ui) {
        let Some(choice) = &mut self.scan_choice else {
            return;
        };
        // What its manual button may have run into; other notices stay in the toolbar.
        let manual_notices = [texts::MANUAL_MISSING, texts::MANUAL_NOT_OPENED];
        let notice = self.notice.filter(|notice| manual_notices.contains(notice));
        match scan_choice_view::show(ui, choice, self.scan.is_some(), notice) {
            ScanChoiceAction::None => {}
            ScanChoiceAction::ScanAgain => {
                if self.scan.is_none() {
                    self.scan = Some(self.spawner.scan());
                }
                // A silent scan that runs already now reports to the dialog, failures too.
                self.scan_silent = false;
            }
            ScanChoiceAction::Toggle(index) => choice.toggle(index),
            ScanChoiceAction::Cancel => self.scan_choice = None,
            ScanChoiceAction::OpenManual => self.open_manual(),
            ScanChoiceAction::Add => {
                let chosen = choice.chosen();
                self.scan_choice = None;
                self.add_speakers(chosen);
            }
        }
    }
}

/// The local time for the history and the scan report; UTC when the offset cannot be told.
fn local_now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc())
}

/// Reads a moved speaker's old workers; once one has ended, what it left unanswered was not
/// written.
fn drain_retired(speaker: &mut Speaker) {
    let state = &mut speaker.state;
    let handle = &speaker.handle;
    speaker.retired.retain(|(worker, events)| loop {
        match events.try_recv() {
            Ok(event) => {
                if let Some(command) = state.apply_retired(*worker, &event) {
                    handle.send(command);
                }
            }
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => {
                state.end_retired(*worker);
                return false;
            }
        }
    });
}

/// Dropping a handle joins its worker, which can sit in a connect of up to 3 s; not on the UI
/// thread.
fn retire(handle: SpeakerHandle) {
    thread::spawn(move || drop(handle));
}

/// A window exists: egui gives its scale with every frame, also where the system tells no
/// position (Wayland), and none for a window not open (or one drawn inside another).
fn is_open(viewport: &ViewportInfo) -> bool {
    viewport.native_pixels_per_point.is_some()
}

/// Outer position and inner size in physical pixels, as `window_placement` takes them back.
/// Minimized, the window stays as `last` had it; maximized, it keeps `last`'s normal place and
/// size for when it is restored, marked maximized. `size` is the window's own, in points, as
/// egui gives it with every frame.
pub fn window_geometry(
    viewport: &ViewportInfo,
    size: Vec2,
    pixels_per_point: f32,
    last: Option<WindowGeometry>,
) -> Option<WindowGeometry> {
    if viewport.minimized == Some(true) {
        return last;
    }
    let maximized = viewport.maximized == Some(true);
    if let Some(normal) = last.filter(|_| maximized) {
        return Some(WindowGeometry {
            maximized: true,
            ..normal
        });
    }
    let physical = |points: f32| (points * pixels_per_point).round();
    let (Some(outer), Some(inner)) = (viewport.outer_rect, viewport.inner_rect) else {
        // Wayland tells no program where its windows are and places them itself: the size is
        // kept, at the last known position.
        let (x, y) = last.map_or((0.0, 0.0), |last| (last.x, last.y));
        return is_open(viewport).then_some(WindowGeometry {
            x,
            y,
            width: physical(size.x),
            height: physical(size.y),
            maximized,
        });
    };
    Some(WindowGeometry {
        x: physical(outer.min.x),
        y: physical(outer.min.y),
        width: physical(inner.width()),
        height: physical(inner.height()),
        maximized,
    })
}

/// Whether changed settings are written now: not on every frame of a drag, which wrote and
/// flushed the file each time, but once the pointer is let go or the dialog closes.
fn settings_due(unsaved: bool, held: bool, closing: bool) -> bool {
    unsaved && (!held || closing)
}

/// How long a window manager may take to maximize or restore the window as asked; one that
/// ignores the request leaves the window as it is.
const MAXIMIZE_WAIT_SECONDS: f64 = 1.0;

/// A maximize or restore the app asked for that the window manager has not applied yet: X11 and
/// Wayland apply it frames later, Windows at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AwaitedWindow {
    pub window: WindowGeometry,
    /// `input.time` after which the window counts as measured again.
    pub until: f64,
}

impl AwaitedWindow {
    pub fn new(window: WindowGeometry, now: f64) -> AwaitedWindow {
        AwaitedWindow {
            window,
            until: now + MAXIMIZE_WAIT_SECONDS,
        }
    }

    /// A start in a maximized window: `place_window` asks for it, and X11 and Wayland report
    /// the default size in the frames before, which was kept as the normal place.
    pub fn at_start(window: Option<WindowGeometry>) -> Option<AwaitedWindow> {
        let start = 0.0;
        window
            .filter(|window| window.maximized)
            .map(|window| AwaitedWindow::new(window, start))
    }
}

/// The main window's geometry for this frame: the one asked for while `awaited` has not
/// arrived, so that the rectangle measured before it is never kept as the normal place; else
/// `window_geometry`'s.
pub fn next_window(
    viewport: &ViewportInfo,
    size: Vec2,
    pixels_per_point: f32,
    last: Option<WindowGeometry>,
    awaited: &mut Option<AwaitedWindow>,
    now: f64,
) -> Option<WindowGeometry> {
    *awaited = awaited.filter(|awaited| {
        viewport.maximized != Some(awaited.window.maximized) && now < awaited.until
    });
    match awaited {
        Some(awaited) => Some(awaited.window),
        None => window_geometry(viewport, size, pixels_per_point, last),
    }
}

impl eframe::App for NeumannApp {
    fn logic(&mut self, context: &Context, frame: &mut eframe::Frame) {
        let pause = self
            .frame_limit
            .as_mut()
            .map_or(Duration::ZERO, |limit| limit.pause(Instant::now()));
        if !pause.is_zero() {
            thread::sleep(pause);
        }
        // eframe times a frame from its start, so the previous frame's time holds its pause.
        let paused_before = std::mem::replace(&mut self.paused, pause);
        let now = context.input(|input| input.time);
        self.log_frame(context, frame, now, paused_before);
        self.drain_events(now);
        if !self.dim_returns.is_empty() {
            self.return_from_dim(Catalog::embedded(), now);
        }
        for shortcut in self.global_shortcuts() {
            self.apply_shortcut(shortcut, now);
        }
        self.write_scan_reports();
        self.rediscover(now);
        self.poll_scan();
        self.finish_logic_history();
        let pixels_per_point = context.pixels_per_point();
        let (last, awaited) = (self.window, &mut self.awaited_window);
        self.window = context.input(|input| {
            let size = input.viewport_rect().size();
            next_window(input.viewport(), size, pixels_per_point, last, awaited, now)
        });
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        texts::set_language(self.settings.desk.language.resolve(self.system_language));
        display::set_delay_unit(self.settings.desk.delay_unit);
        labels::set(self.settings.desk.button_labels);
        wheel::track_burst(ui.ctx());
        let now = ui.input(|input| input.time);
        self.keep_system_meters_moving(ui.ctx(), now);
        if let Some(window) = frame.winit_window() {
            self.monitors = monitor_areas(window);
        }
        self.show(ui);
    }

    fn on_exit(&mut self) {
        // All workers hear Stop first, so the joins in Drop overlap instead of queueing.
        for speaker in &self.speakers {
            speaker.handle.send(Command::Stop);
        }
        self.speakers.clear();
        self.keep_window();
        // Also while the main window is fitted: own windows note their places in memory only.
        self.save_settings();
    }
}

impl NeumannApp {
    /// The window as the user left it; none while it is still fitted to its content: a fitted
    /// size is no choice, and kept it ended the fit at the next start or mode switch.
    fn chosen_window(&self) -> Option<WindowGeometry> {
        let fitting = self.window_fit.as_ref().is_some_and(|fit| !fit.is_over());
        self.window.filter(|_| !fitting)
    }

    /// Notes the current mode's window: as the user left it, else only where it stands, so a
    /// window still fitted to its content comes back there and goes on fitting.
    pub(super) fn keep_window(&mut self) {
        match (self.chosen_window(), self.window) {
            (Some(chosen), _) => self.settings.remember_window(chosen),
            (None, Some(fitted)) => self.settings.remember_place(WindowPosition {
                x: fitted.x,
                y: fitted.y,
            }),
            (None, None) => {}
        }
    }
}

/// The EQ curves the settings offer colours for, named as the EQ window's tabs name them.
fn curve_labels() -> Vec<(String, String)> {
    let catalog = Catalog::embedded();
    CURVE_KEYS
        .iter()
        .filter_map(|key| {
            let container = catalog
                .eq
                .iter()
                .find(|container| curve_key(&container.path) == *key)?;
            Some((
                key.to_string(),
                container.label(texts::language()).to_owned(),
            ))
        })
        .collect()
}

impl NeumannApp {
    /// Counts the frame for the detailed log's summary; outside the detailed log nothing is
    /// asked of egui or Windows.
    fn log_frame(&mut self, context: &Context, frame: &eframe::Frame, now: f64, paused: Duration) {
        if !log::log_enabled!(log::Level::Debug) {
            self.frame_stats.pause();
            return;
        }
        let causes = crate::views::take_repaint_causes(context);
        let sample = FrameSample {
            now,
            frame_seconds: frame
                .info()
                .cpu_usage
                .map(|seconds| (seconds - paused.as_secs_f32()).max(0.0)),
            causes: &causes,
            process_cpu_seconds: crate::process_time::cpu_seconds(),
        };
        let Some(summary) = self.frame_stats.record(sample) else {
            return;
        };
        let asked: Vec<String> = summary
            .causes
            .iter()
            .map(|(cause, frames)| format!("{cause} ({frames})"))
            .collect();
        let process = summary
            .process_cpu_percent
            .map_or_else(String::new, |percent| {
                format!(", process {percent:.1} % of a core")
            });
        log::debug!(
            "frames: {:.1} per second, frame time {:.2} ms on average, {:.2} ms at most{process}; asked most by {}",
            summary.frames_per_second,
            summary.average_milliseconds,
            summary.longest_milliseconds,
            asked.join(", ")
        );
    }
}

/// What a worker runs when it has news: the window draws it with the next meter frame. A
/// request before that frame is due does not move it, so news from all speakers shares a frame.
fn news_wake(context: Context) -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(move || context.request_repaint_after(NEWS_FRAME))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2, Rect};
    use std::sync::Mutex;

    /// A colour dragged in its picker changes the settings on every frame: they are written once
    /// the pointer is let go, or when the dialog closes meanwhile.
    #[test]
    fn settings_changed_while_held_wait_for_the_release() {
        assert!(!settings_due(true, true, false));
        assert!(settings_due(true, false, false));
        assert!(settings_due(true, true, true));
        assert!(!settings_due(false, false, true));
    }

    /// Each speaker reports its meters ten times a second; drawing every report at once made the
    /// frame rate grow with the number of speakers.
    #[test]
    fn worker_news_is_drawn_at_most_once_a_meter_frame() {
        let context = Context::default();
        let delays = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&delays);
        context.set_request_repaint_callback(move |info| recorded.lock().unwrap().push(info.delay));
        let wake = news_wake(context.clone());
        wake();
        wake();
        let delays = delays.lock().unwrap();
        assert!(!delays.is_empty());
        assert!(
            delays.iter().all(|delay| *delay == NEWS_FRAME),
            "{delays:?}"
        );
    }

    /// The window's size as egui gives it with every frame, also without a position.
    const SIZE: Vec2 = Vec2::new(800.0, 500.0);

    /// Wayland tells no program where its windows are: no geometry was kept, so every start
    /// fitted the window anew and set the user's size back, and windows of their own opened at
    /// their default size. The size is kept, at the last known position.
    #[test]
    fn a_window_without_a_position_keeps_its_size() {
        let wayland = ViewportInfo {
            native_pixels_per_point: Some(1.25),
            maximized: Some(false),
            minimized: Some(false),
            ..ViewportInfo::default()
        };
        assert_eq!(
            window_geometry(&wayland, SIZE, 1.25, Some(LAST_NORMAL)),
            Some(WindowGeometry {
                width: 1000.0,
                height: 625.0,
                ..LAST_NORMAL
            })
        );
        let first = window_geometry(&wayland, SIZE, 1.0, None).unwrap();
        assert_eq!((first.width, first.height), (800.0, 500.0));
    }

    /// X11 and Wayland maximize frames after the request: a mode switch onto a maximized window
    /// kept the old mode's rectangle, measured in between, as the new mode's normal place.
    /// Started maximized on X11 or Wayland, the frames before the maximize arrives showed the
    /// default size, which was kept as the normal place.
    #[test]
    fn a_maximized_start_waits_for_its_maximize() {
        let saved = WindowGeometry {
            maximized: true,
            ..LAST_NORMAL
        };
        let mut awaited = AwaitedWindow::at_start(Some(saved));
        let not_yet = ViewportInfo {
            maximized: Some(false),
            ..viewport()
        };
        assert_eq!(
            next_window(&not_yet, SIZE, 1.0, None, &mut awaited, 0.1),
            Some(saved)
        );
        assert_eq!(AwaitedWindow::at_start(Some(LAST_NORMAL)), None);
        assert_eq!(AwaitedWindow::at_start(None), None);
    }

    #[test]
    fn a_late_maximize_keeps_the_place_asked_for() {
        let target = WindowGeometry {
            maximized: true,
            ..LAST_NORMAL
        };
        let mut awaited = Some(AwaitedWindow {
            window: target,
            until: 1.0,
        });
        let not_yet = ViewportInfo {
            maximized: Some(false),
            ..viewport()
        };
        let first = next_window(&not_yet, SIZE, 1.0, Some(target), &mut awaited, 0.1);
        assert_eq!(first, Some(target));
        let arrived = ViewportInfo {
            maximized: Some(true),
            ..viewport()
        };
        let second = next_window(&arrived, SIZE, 1.0, first, &mut awaited, 0.2);
        assert_eq!(second, Some(target));
        assert_eq!(awaited, None);
    }

    /// A window manager that ignores the request leaves the window as it is: after a while its
    /// measured place counts again.
    #[test]
    fn an_ignored_maximize_is_given_up() {
        let target = WindowGeometry {
            maximized: true,
            ..LAST_NORMAL
        };
        let mut awaited = Some(AwaitedWindow {
            window: target,
            until: 1.0,
        });
        let ignored = ViewportInfo {
            maximized: Some(false),
            ..viewport()
        };
        let measured = window_geometry(&ignored, SIZE, 1.0, Some(target));
        assert_eq!(
            next_window(&ignored, SIZE, 1.0, Some(target), &mut awaited, 1.5),
            measured
        );
        assert_eq!(awaited, None);
    }

    /// A window not open has no geometry: neither a size of its own nor the last one is kept
    /// for it.
    #[test]
    fn a_window_not_open_has_no_geometry() {
        assert_eq!(
            window_geometry(&ViewportInfo::default(), SIZE, 1.0, None),
            None
        );
        assert_eq!(
            window_geometry(&ViewportInfo::default(), SIZE, 1.0, Some(LAST_NORMAL)),
            None
        );
    }

    fn viewport() -> ViewportInfo {
        ViewportInfo {
            outer_rect: Some(Rect::from_min_size(pos2(-10.0, 20.0), vec2(812.0, 534.0))),
            inner_rect: Some(Rect::from_min_size(pos2(-6.0, 50.0), vec2(800.0, 500.0))),
            ..ViewportInfo::default()
        }
    }

    #[test]
    fn geometry_is_outer_position_and_inner_size_in_physical_pixels() {
        assert_eq!(
            window_geometry(&viewport(), SIZE, 1.5, None),
            Some(WindowGeometry {
                x: -15.0,
                y: 30.0,
                width: 1200.0,
                height: 750.0,
                maximized: false,
            })
        );
    }

    const LAST_NORMAL: WindowGeometry = WindowGeometry {
        x: 100.0,
        y: 80.0,
        width: 640.0,
        height: 480.0,
        maximized: false,
    };

    #[test]
    fn a_minimized_window_keeps_how_it_was() {
        let minimized = ViewportInfo {
            minimized: Some(true),
            ..viewport()
        };
        assert_eq!(
            window_geometry(&minimized, SIZE, 1.0, Some(LAST_NORMAL)),
            Some(LAST_NORMAL)
        );
        let unknown = ViewportInfo {
            minimized: Some(true),
            ..ViewportInfo::default()
        };
        assert_eq!(window_geometry(&unknown, SIZE, 1.0, None), None);
    }

    /// Full screen used to be forgotten: the window opened at its normal size again.
    #[test]
    fn a_maximized_window_is_remembered_maximized_over_its_normal_place() {
        let maximized = ViewportInfo {
            maximized: Some(true),
            ..viewport()
        };
        let remembered = window_geometry(&maximized, SIZE, 1.0, Some(LAST_NORMAL)).unwrap();
        assert!(remembered.maximized);
        assert_eq!(
            (remembered.x, remembered.width),
            (LAST_NORMAL.x, LAST_NORMAL.width)
        );
        let first = window_geometry(&maximized, SIZE, 1.0, None).unwrap();
        assert!(first.maximized);
        assert_eq!(first.width, 800.0);
    }
}
