//! Shared by the window tests: the app with real speaker workers talking to the simulator.
//! Threads deliver the events, so tests step frames until a condition holds (bounded by a
//! deadline) instead of `run()`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use neumann_control_app::app::NeumannApp;
use neumann_control_app::file_dialog::FileDialog;
use neumann_control_app::global_keys::{GlobalKeys, GlobalListener, Wake};
use neumann_control_app::help::{Help, LookupError, Release};
use neumann_control_app::panel_tabs::PanelTab;
use neumann_control_app::paths;
use neumann_control_app::shortcuts::DeskShortcut;
use neumann_control_app::spawner::{ScanResult, SpeakerSpawner};
use neumann_control_app::system_audio::{AudioDevice, AudioState, SystemAudio};
use neumann_control_app::texts;
use neumann_control_core::catalog::Catalog;
use neumann_control_core::discovery::Found;
use neumann_control_core::settings::{
    self, ColorChoice, CrossoverGuard, DeskSettings, GroupSettings, GroupStrip, Language, Linkable,
    ManualSpeaker, Settings, SettingsPreset, StoredStripLayout, StripElement, WindowGeometry,
};
use neumann_control_core::simulator::{SimulatedModel, Simulator};
use neumann_control_core::speaker::{self, Events, SpeakerHandle, Target, Timing};
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

/// For the tests that read the settings file the app wrote.
pub use neumann_control_core::settings::SETTINGS_FILE;

pub const SIMULATED_SERIAL: &str = "SIM0001234";
pub const KH750_SERIAL: &str = "SIM0007500";
pub const KH120_DEVICE_NAME: &str = "Simulated KH 120 II";
pub const KH750_DEVICE_NAME: &str = "Simulated KH 750";
/// `paths::MUTE` as a JSON pointer into the simulator's requests.
pub const MUTE_POINTER: &str = "/audio/out/mute";
/// The device panel's names (paths.toml), which the strips' knobs carry too.
pub const DELAY_LABEL: &str = "Verzögerung";
pub const STANDBY_TIME_LABEL: &str = "Standby-Zeit";
pub const LOGO_LABEL: &str = "Logo-Helligkeit";
pub const WAIT_LIMIT: Duration = Duration::from_secs(15);
// Paces the polling loop only; every outcome is decided by the condition.
pub const POLL_PAUSE: Duration = Duration::from_millis(10);
pub const WINDOW_SIZE: [f32; 2] = [900.0, 700.0];
/// Tall enough for an open device panel, so every control in it can be clicked.
pub const EXPANDED_WINDOW_SIZE: [f32; 2] = [1200.0, 1600.0];
pub const LOOPBACK: &str = "::1";
const DIALOG_SETTLE_FRAMES: usize = 2;
pub const KH120_PRODUCT: &str = "KH 120 II";
pub const KH750_PRODUCT: &str = "KH 750";
/// Real speakers take tens of milliseconds per reply; an instant simulator hid tests that
/// acted before the connect-time read had arrived.
pub const REPLY_DELAY: Duration = Duration::from_millis(5);

/// Long enough to keep a write unconfirmed while a test acts, short of the client's response
/// timeout, after which the write would count as failed.
pub const UNCONFIRMED_WRITE_DELAY: Duration = Duration::from_secs(2);
const _: () = assert!(
    UNCONFIRMED_WRITE_DELAY.as_millis()
        < neumann_control_core::ssc::client::RESPONSE_TIMEOUT.as_millis()
);

/// What every scan finds; a test may change it while the app runs.
pub type SharedScan = Arc<Mutex<ScanResult>>;

pub struct SimulatorSpawner {
    pub scan_result: SharedScan,
}

/// The real polling pauses (values every 2 s, reconnect after 10 s) made tests wait for them;
/// shorter ones keep the order of events and save minutes over the suite.
pub fn test_timing() -> Timing {
    Timing {
        fast: Duration::from_millis(200),
        slow: Duration::from_millis(1000),
        reconnect: Duration::from_millis(500),
        ..Timing::default()
    }
}

impl SpeakerSpawner for SimulatorSpawner {
    fn spawn(&self, target: Target, wake: Arc<dyn Fn() + Send + Sync>) -> (SpeakerHandle, Events) {
        speaker::spawn(target, test_timing(), wake)
    }

    fn scan(&self) -> Receiver<ScanResult> {
        let (sender, receiver) = mpsc::channel();
        let result = self.scan_result.lock().unwrap().clone();
        sender.send(result).unwrap();
        receiver
    }
}

pub fn manual_for(simulator: &Simulator) -> ManualSpeaker {
    ManualSpeaker {
        address: LOOPBACK.to_owned(),
        port: simulator.address().port(),
        serial: None,
    }
}

/// The strip of the window tests: the delay and standby time knobs their gestures turn, mute,
/// identify and EQ. The default strip (working values, no knobs on the KH 750) is tested on its
/// own with `desk_of`.
pub fn knob_strip_layouts() -> BTreeMap<String, StoredStripLayout> {
    let path = |text: &str| StripElement::Path(SscPath::parse(text).unwrap());
    let layout = StoredStripLayout {
        above: vec![path(paths::DELAY), path(paths::STANDBY_TIME)],
        below: vec![path(paths::MUTE), path(paths::IDENTIFY), StripElement::Eq],
    };
    [KH120_PRODUCT, KH750_PRODUCT]
        .into_iter()
        .map(|product| (product.to_owned(), layout.clone()))
        .collect()
}

/// A window the user sized before, as every start after the first has: the window keeps the
/// test's size instead of being fitted to the desk (`a_first_window_fits_the_desk` has none).
pub const SAVED_WINDOW: WindowGeometry = WindowGeometry {
    x: 0.0,
    y: 0.0,
    width: WINDOW_SIZE[0],
    height: WINDOW_SIZE[1],
    maximized: false,
};

/// The desk the tests start from: the master strip shown and the crossovers protected, so both
/// are there to be tested (out of the box both are off).
pub fn test_desk() -> DeskSettings {
    DeskSettings {
        show_master: true,
        crossovers: CrossoverGuard::Protected,
        ..DeskSettings::default()
    }
}

pub fn settings_file(directory: &Path, manual: Vec<ManualSpeaker>) -> PathBuf {
    let path = directory.join(SETTINGS_FILE);
    let settings = Settings {
        manual,
        window: Some(SAVED_WINDOW),
        desk: DeskSettings {
            strip_layouts: knob_strip_layouts(),
            ..test_desk()
        },
        ..Settings::default()
    };
    settings::save(&settings, &path).unwrap();
    path
}

pub fn harness(settings_path: PathBuf, found: Vec<Found>) -> Harness<'static, NeumannApp> {
    harness_scanning(settings_path, Ok(found))
}

pub fn harness_scanning(
    settings_path: PathBuf,
    scan_result: ScanResult,
) -> Harness<'static, NeumannApp> {
    // The tests read the German texts; "like Windows" must not depend on the machine.
    harness_in(settings_path, scan_result, Language::German)
}

/// The app on a Windows whose display language is `system`.
pub fn harness_in(
    settings_path: PathBuf,
    scan_result: ScanResult,
    system: Language,
) -> Harness<'static, NeumannApp> {
    build(settings_path, scan_result, system, FakeAudio::default())
}

/// The app with `audio` standing in for Windows' playback devices.
pub fn harness_with_audio(
    settings_path: PathBuf,
    audio: FakeAudio,
) -> Harness<'static, NeumannApp> {
    build(settings_path, Ok(Vec::new()), Language::German, audio)
}

fn build(
    settings_path: PathBuf,
    scan_result: ScanResult,
    system: Language,
    audio: FakeAudio,
) -> Harness<'static, NeumannApp> {
    build_shared(
        settings_path,
        Arc::new(Mutex::new(scan_result)),
        system,
        audio,
    )
}

/// The app with a scan result the test can change while it runs.
pub fn harness_with_shared_scan(
    settings_path: PathBuf,
    shared: SharedScan,
) -> Harness<'static, NeumannApp> {
    build_shared(
        settings_path,
        shared,
        Language::German,
        FakeAudio::default(),
    )
}

fn build_shared(
    settings_path: PathBuf,
    shared: SharedScan,
    system: Language,
    audio: FakeAudio,
) -> Harness<'static, NeumannApp> {
    build_scaled(settings_path, shared, system, audio, 1.0)
}

/// The app on a display of `pixels_per_point` (1.25 for a 125 % screen).
pub fn harness_at_scale(
    settings_path: PathBuf,
    pixels_per_point: f32,
) -> Harness<'static, NeumannApp> {
    build_scaled(
        settings_path,
        Arc::new(Mutex::new(Ok(Vec::new()))),
        Language::German,
        FakeAudio::default(),
        pixels_per_point,
    )
}

fn build_scaled(
    settings_path: PathBuf,
    shared: SharedScan,
    system: Language,
    audio: FakeAudio,
    pixels_per_point: f32,
) -> Harness<'static, NeumannApp> {
    Harness::builder()
        .with_size(WINDOW_SIZE)
        .with_pixels_per_point(pixels_per_point)
        .build_eframe(move |creation_context| {
            let mut app = NeumannApp::new(
                &creation_context.egui_ctx,
                settings_path,
                Box::new(SimulatorSpawner {
                    scan_result: shared,
                }),
                Box::new(audio),
                system,
            );
            // Never Windows' dialog in a test: it would wait for a click nobody makes.
            app.set_file_dialog(Box::new(FakeFiles::default()));
            // Nor a browser or a question to GitHub.
            app.set_help(Arc::new(FakeHelp::default()));
            // Nor Windows' hot keys, which would take Ctrl+Shift+Alt keys from the machine.
            app.set_global_keys(Box::new(FakeGlobalKeys::default()));
            // Nor the real home folder's application menu.
            app.set_menu_entry_places(None);
            app
        })
}

/// Where a pressed shortcut goes, and how the app is woken for it.
type Listening = Option<(mpsc::Sender<DeskShortcut>, Wake)>;

/// Stands in for Windows' hot keys: a test presses a shortcut "in another program", and sees
/// whether the app listens.
#[derive(Clone, Default)]
pub struct FakeGlobalKeys {
    listening: Arc<Mutex<Listening>>,
    /// A system without shortcuts from other programs, as Linux.
    pub missing: bool,
}

impl FakeGlobalKeys {
    pub fn press(&self, shortcut: DeskShortcut) {
        let listening = self.listening.lock().unwrap();
        let (sender, wake) = listening.as_ref().expect("the app listens");
        sender.send(shortcut).unwrap();
        wake();
    }

    pub fn is_listening(&self) -> bool {
        self.listening.lock().unwrap().is_some()
    }
}

impl GlobalKeys for FakeGlobalKeys {
    fn offered(&self) -> bool {
        !self.missing
    }

    fn listen(&self, wake: Wake) -> Option<GlobalListener> {
        let (sender, pressed) = mpsc::channel();
        *self.listening.lock().unwrap() = Some((sender, wake));
        let listening = Arc::clone(&self.listening);
        let stop = Box::new(move || {
            *listening.lock().unwrap() = None;
        });
        Some(GlobalListener::new(pressed, stop))
    }
}

/// Stands in for the file dialog: hands out the paths the test chose (`None` is a cancel) and
/// keeps the names the app suggested for saving.
#[derive(Clone, Default)]
pub struct FakeFiles {
    pub open: Option<PathBuf>,
    pub save: Option<PathBuf>,
    pub suggested: Arc<Mutex<Vec<String>>>,
}

impl FileDialog for FakeFiles {
    fn open(&mut self) -> Option<PathBuf> {
        self.open.clone()
    }

    fn save(&mut self, suggested: &str) -> Option<PathBuf> {
        self.suggested.lock().unwrap().push(suggested.to_owned());
        self.save.clone()
    }
}

/// Stands in for the browser and GitHub: keeps what the app opened and answers the update
/// question with `release` (`None`: nothing published).
#[derive(Clone, Default)]
pub struct FakeHelp {
    pub opened: Arc<Mutex<Vec<String>>>,
    pub release: Option<Release>,
    /// As without a program to open files with (no `xdg-open`).
    pub cannot_open: bool,
}

impl Help for FakeHelp {
    fn open(&self, target: &str) -> bool {
        self.opened.lock().unwrap().push(target.to_owned());
        !self.cannot_open
    }

    fn latest_release(&self) -> Result<Option<Release>, LookupError> {
        Ok(self.release.clone())
    }
}

/// What the fake playback devices hold and what the app asked of them.
#[derive(Default)]
pub struct FakeAudioState {
    pub devices: Vec<AudioDevice>,
    /// The device's state; `None`: gone.
    pub state: Option<AudioState>,
    pub volume_sets: Vec<f32>,
    pub mute_sets: Vec<bool>,
    /// The device each read asked for.
    pub asked: Vec<Option<String>>,
    /// The device each volume or mute change went to.
    pub set_on: Vec<Option<String>>,
    /// A system without the volume strip, as Linux.
    pub missing: bool,
}

#[derive(Clone, Default)]
pub struct FakeAudio(pub Arc<Mutex<FakeAudioState>>);

impl SystemAudio for FakeAudio {
    fn offered(&self) -> bool {
        !self.0.lock().unwrap().missing
    }

    fn devices(&mut self) -> Vec<AudioDevice> {
        self.0.lock().unwrap().devices.clone()
    }

    fn state(&mut self, device: Option<&str>) -> Option<AudioState> {
        let mut held = self.0.lock().unwrap();
        held.asked.push(device.map(str::to_owned));
        held.state.clone()
    }

    fn set_volume(&mut self, device: Option<&str>, volume: f32) {
        let mut held = self.0.lock().unwrap();
        held.volume_sets.push(volume);
        held.set_on.push(device.map(str::to_owned));
        if let Some(state) = &mut held.state {
            state.volume = volume;
        }
    }

    fn set_mute(&mut self, device: Option<&str>, mute: bool) {
        let mut held = self.0.lock().unwrap();
        held.mute_sets.push(mute);
        held.set_on.push(device.map(str::to_owned));
        if let Some(state) = &mut held.state {
            state.mute = mute;
        }
    }
}

pub fn wait_until(
    harness: &mut Harness<'static, NeumannApp>,
    what: &str,
    condition: impl Fn(&Harness<'static, NeumannApp>) -> bool,
) {
    let deadline = Instant::now() + WAIT_LIMIT;
    loop {
        harness.step();
        if condition(harness) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(POLL_PAUSE);
    }
}

/// Also steps the frames a newly opened dialog needs to settle: egui sizes a new modal in its
/// first frame and centres it in a later one, so a click right away lands beside the widget.
pub fn wait_for_label(harness: &mut Harness<'static, NeumannApp>, label: &str) {
    wait_until(harness, label, |harness| {
        harness.query_by_label(label).is_some()
    });
    harness.run_steps(DIALOG_SETTLE_FRAMES);
}

/// The groups window, opened from the toolbar.
pub fn open_groups(harness: &mut Harness<'static, NeumannApp>) {
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, texts::GROUPS.get())
        .click();
    wait_for_label(harness, texts::ADD_GROUP.get());
}

/// Closes the window in front by Escape, as the user would.
pub fn close_window(harness: &mut Harness<'static, NeumannApp>) {
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
}

/// Scans, checks the named speakers in the dialog and adds them.
pub fn scan_and_add(harness: &mut Harness<'static, NeumannApp>, names: &[&str]) {
    harness.get_by_label(texts::SCAN.get()).click();
    for name in names {
        wait_for_label(harness, name);
        harness.get_by_label(name).click();
        harness.run_steps(2);
    }
    harness.get_by_label(texts::ADD.get()).click();
    harness.run_steps(2);
}

pub fn readout(value: f64) -> String {
    texts::readout(value, "dB SPL")
}

/// The first readout of `value`: the speakers' strips and rows come before the group and master
/// ones, which show their loudest member's level with the same unit.
pub fn level_readout<'tree>(
    harness: &'tree Harness<'static, NeumannApp>,
    value: f64,
) -> egui_kittest::Node<'tree> {
    // The query borrows its label as long as the node it returns.
    let label: &'static str = Box::leak(readout(value).into_boxed_str());
    harness
        .query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no readout {label}"))
}

pub fn wait_for_level(harness: &mut Harness<'static, NeumannApp>, value: f64) {
    let label = readout(value);
    wait_until(harness, &label, |harness| {
        harness.query_all_by_label(&label).next().is_some()
    });
}

/// Requests the simulator must receive after a frame before "nothing was sent" can be
/// asserted: the worker runs commands before polls, so one request still in flight plus one
/// more mean anything the frame sent has arrived.
pub const BARRIER_REQUESTS: usize = 2;

/// The speaker answered every write sent so far and the app read the answers: a write only
/// received when the speaker goes away counts as not written, and closes its change.
pub fn writes_answered(harness: &mut Harness<'static, NeumannApp>, simulator: &Simulator) {
    barrier(simulator);
    harness.run_steps(2);
}

/// Waits without drawing frames, so the window sends nothing new meanwhile.
pub fn barrier(simulator: &Simulator) {
    let start = simulator.requests().len();
    let deadline = Instant::now() + WAIT_LIMIT;
    while simulator.requests().len() < start + BARRIER_REQUESTS {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for later polls"
        );
        thread::sleep(POLL_PAUSE);
    }
}

pub fn level_sets(simulator: &Simulator) -> Vec<f64> {
    simulator
        .requests()
        .iter()
        .filter_map(|request| request.pointer("/audio/out/level").and_then(Value::as_f64))
        .collect()
}

pub fn connected_speaker(
    model: SimulatedModel,
) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    connected_speaker_with(model, |_| {})
}

/// Like `connected_speaker`, with settings presets in the file the app starts from (one written
/// by hand or by another version can hold what the app would not save).
pub fn connected_speaker_with_presets(
    model: SimulatedModel,
    presets: Vec<SettingsPreset>,
) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let simulator = Simulator::start(model);
    let directory = tempfile::tempdir().unwrap();
    let path = settings_file(directory.path(), vec![manual_for(&simulator)]);
    let mut stored = settings::load(&path);
    stored.presets = presets;
    settings::save(&stored, &path).unwrap();
    let mut harness = harness(path, Vec::new());
    wait_for_level(&mut harness, 100.0);
    wait_for_initial_read(&mut harness, &simulator);
    (simulator, directory, harness)
}

/// Selects the stored preset `name` of `product` in the load dialog of the speaker `speaker`.
pub fn open_stored_preset(
    harness: &mut Harness<'static, NeumannApp>,
    speaker: &str,
    name: &str,
    product: &str,
) {
    open_panel(harness, speaker);
    scroll_to_and_click(harness, texts::LOAD_PRESET.get());
    harness.run_steps(3);
    harness
        .get_by_label(&texts::preset_entry(name, product))
        .click();
    // The preview grows the dialog, which centres itself again over a few frames.
    harness.run_steps(6);
}

/// Like `connected_speaker`, with values set on the simulator before the app first reads them.
pub fn connected_speaker_with(
    model: SimulatedModel,
    prepare: impl FnOnce(&Simulator),
) -> (Simulator, tempfile::TempDir, Harness<'static, NeumannApp>) {
    let simulator = Simulator::start(model);
    simulator.set_reply_delay(REPLY_DELAY);
    prepare(&simulator);
    let directory = tempfile::tempdir().unwrap();
    let path = settings_file(directory.path(), vec![manual_for(&simulator)]);
    let mut harness = harness(path, Vec::new());
    wait_for_level(&mut harness, 100.0);
    wait_for_initial_read(&mut harness, &simulator);
    (simulator, directory, harness)
}

/// Steps frames until the window holds every value the worker reads on connecting, which is
/// one read per catalog path of the model, in catalog order. The worker sends its next request
/// only after handing the previous reply to the window, so a request after the read of the
/// last path means all those values are in the channel; one more frame applies them.
pub fn wait_for_initial_read(harness: &mut Harness<'static, NeumannApp>, simulator: &Simulator) {
    let product = simulator
        .value(paths::PRODUCT)
        .and_then(|product| product.as_str().map(str::to_owned))
        .expect("the simulator reports a product");
    let entries = Catalog::embedded().entries_for(&product);
    let last = entries.last().expect("the catalog has paths for the model");
    let pointer = format!("/{}", last.path);
    wait_until(harness, "the initial read", |_| {
        let requests = simulator.requests();
        let last_read = requests
            .iter()
            .position(|request| request.pointer(&pointer).is_some_and(Value::is_null));
        last_read.is_some_and(|index| requests.len() > index + 1)
    });
    harness.step();
}

/// Readouts of 100 dB in a speaker's strip or row; group and master ones are not counted.
pub fn readouts(harness: &Harness<'static, NeumannApp>) -> usize {
    speaker_readouts(harness, 100.0)
}

/// Readouts of `value` in a speaker's strip or row (the fader's own while dragged included).
pub fn speaker_readouts(harness: &Harness<'static, NeumannApp>, value: f64) -> usize {
    let speaker_regions = [
        texts::strip_region(SIMULATED_PREFIX),
        texts::row_region(SIMULATED_PREFIX),
    ];
    harness
        .query_all_by_label(&readout(value))
        .filter(|node| {
            std::iter::successors(node.parent(), |parent| parent.parent()).any(|parent| {
                let label = parent.accesskit_node().label().unwrap_or_default();
                speaker_regions
                    .iter()
                    .any(|region| label.starts_with(region.as_str()))
            })
        })
        .count()
}

/// The speakers on the desk: each strip has one grip to move it.
pub fn speaker_strips(harness: &Harness<'static, NeumannApp>) -> usize {
    harness.query_all_by_label(texts::MOVE_STRIP.get()).count()
}

/// The start of every simulated speaker's name.
const SIMULATED_PREFIX: &str = "Simulated";

pub fn shows_one_speaker(harness: &Harness<'static, NeumannApp>) -> bool {
    readouts(harness) == 1 && speaker_strips(harness) == 1
}

pub fn serials_remembered(path: &Path, count: usize) -> bool {
    let manual = settings::load(path).manual;
    manual.len() == count
        && manual
            .iter()
            .all(|entry| entry.serial.as_deref() == Some(SIMULATED_SERIAL))
}

pub fn device_name(model: SimulatedModel) -> &'static str {
    match model {
        SimulatedModel::Kh120Ii => KH120_DEVICE_NAME,
        SimulatedModel::Kh750 => KH750_DEVICE_NAME,
    }
}

/// Panels and dialogs scroll; a widget below what they show at first is scrolled to (the
/// scroll is animated) before the click.
pub fn scroll_to_and_click(harness: &mut Harness<'static, NeumannApp>, label: &str) {
    harness.get_by_label(label).scroll_to_me();
    harness.run_steps(SCROLL_FRAMES);
    harness.get_by_label(label).click();
}

pub const SCROLL_FRAMES: usize = 4;

/// Clicks the strip's name and waits until the device panel shows its settings.
pub fn open_panel(harness: &mut Harness<'static, NeumannApp>, name: &str) {
    // The panel takes its size from the window it opens in.
    harness.set_size(EXPANDED_WINDOW_SIZE.into());
    harness.run_steps(2);
    // The first of a name: two speakers may carry the same.
    harness.query_all_by_label(name).next().unwrap().click();
    wait_until(harness, "the device panel", |harness| {
        harness.query_by_label(texts::TAB_OVERVIEW.get()).is_some()
    });
    harness.run_steps(1);
}

/// Opens the panel of `name` on `tab`.
pub fn open_panel_on(harness: &mut Harness<'static, NeumannApp>, name: &str, tab: PanelTab) {
    open_panel(harness, name);
    show_tab(harness, tab);
}

/// Switches the open panel to `tab`.
pub fn show_tab(harness: &mut Harness<'static, NeumannApp>, tab: PanelTab) {
    harness.get_by_label(tab.title().get()).click();
    harness.run_steps(2);
}

/// The settings keys of `SIMULATED_SERIAL` and `KH750_SERIAL` (a const cannot be built from
/// another const's text).
pub const KH120_ID: &str = "serial:SIM0001234";
pub const KH750_ID: &str = "serial:SIM0007500";
pub const GROUP_NAME: &str = "Front";

/// A KH 120 II and a KH 750 in one group "Front", linking `linked`, both connected.
pub fn grouped(
    linked: Vec<Linkable>,
) -> (
    Simulator,
    Simulator,
    tempfile::TempDir,
    Harness<'static, NeumannApp>,
) {
    let group = GroupSettings {
        name: GROUP_NAME.to_owned(),
        color: 0,
        color_choice: ColorChoice::Default,
        members: vec![KH120_ID.to_owned(), KH750_ID.to_owned()],
        linked,
        strip: GroupStrip::Shown,
    };
    two_speakers(vec![group])
}

/// Wide enough for two speakers' strips and a group's side by side.
pub const TWO_STRIP_WINDOW: [f32; 2] = [1200.0, 900.0];

/// A KH 120 II and a KH 750, both read, in `groups`.
pub fn two_speakers(
    groups: Vec<GroupSettings>,
) -> (
    Simulator,
    Simulator,
    tempfile::TempDir,
    Harness<'static, NeumannApp>,
) {
    let kh120 = Simulator::start(SimulatedModel::Kh120Ii);
    let kh750 = Simulator::start(SimulatedModel::Kh750);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut first = manual_for(&kh120);
    first.serial = Some(SIMULATED_SERIAL.to_owned());
    let mut second = manual_for(&kh750);
    second.serial = Some(KH750_SERIAL.to_owned());
    let settings = Settings {
        manual: vec![first, second],
        window: Some(SAVED_WINDOW),
        groups,
        desk: test_desk(),
        ..Settings::default()
    };
    settings::save(&settings, &path).unwrap();
    let mut harness = harness(path, Vec::new());
    harness.set_size(TWO_STRIP_WINDOW.into());
    wait_until(&mut harness, "both strips connected", |harness| {
        harness.query_by_label(KH120_DEVICE_NAME).is_some()
            && harness.query_by_label(KH750_DEVICE_NAME).is_some()
            && readouts(harness) == 2
    });
    wait_for_initial_read(&mut harness, &kh120);
    wait_for_initial_read(&mut harness, &kh750);
    (kh120, kh750, directory, harness)
}

pub fn sets(simulator: &Simulator, pointer: &str) -> Vec<Value> {
    simulator
        .requests()
        .iter()
        .filter_map(|request| request.pointer(pointer).filter(|value| !value.is_null()))
        .cloned()
        .collect()
}

pub fn delay_sets(simulator: &Simulator) -> Vec<Value> {
    sets(simulator, &pointer(paths::DELAY))
}

/// The harness clock moves a quarter second per frame, more than egui allows between the two
/// clicks of a double click, so the allowance is widened for the test.
pub const TEST_DOUBLE_CLICK_SECONDS: f64 = 2.0;
/// egui_kittest's default step.
pub const FRAME_SECONDS: f64 = 0.25;

pub fn double_click_at(harness: &mut Harness<'static, NeumannApp>, position: egui::Pos2) {
    harness.ctx.options_mut(|options| {
        options.input_options.max_double_click_delay = TEST_DOUBLE_CLICK_SECONDS;
    });
    harness.hover_at(position);
    for pressed in [true, false, true, false] {
        harness.event(egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run_steps(2);
}

/// Point on a circle of `radius` around `center` at `degrees` clockwise from the top.
pub fn around(center: egui::Pos2, radius: f32, degrees: f32) -> egui::Pos2 {
    let radians = degrees.to_radians();
    center + radius * egui::vec2(radians.sin(), -radians.cos())
}

/// Presses at `from` degrees on the knob's rim and moves clockwise to `to` without releasing.
pub fn turn_knob(
    harness: &mut Harness<'static, NeumannApp>,
    label: &str,
    from: f32,
    to: f32,
) -> egui::Pos2 {
    let center = harness
        .get_by_role_and_label(eframe::egui::accesskit::Role::Slider, label)
        .rect()
        .center();
    let radius = 14.0;
    harness.drag_at(around(center, radius, from));
    let steps = 6;
    for step in 1..=steps {
        let degrees = from + (to - from) * step as f32 / steps as f32;
        harness.hover_at(around(center, radius, degrees));
        harness.step();
    }
    around(center, radius, to)
}

/// One simulator per model, each with its own serial (the app keeps one strip per serial), all
/// on the desk with `strip_layouts` stored, connected and read once.
pub fn desk_of(
    models: &[SimulatedModel],
    strip_layouts: BTreeMap<String, StoredStripLayout>,
) -> Desk {
    desk_prepared(models, strip_layouts, |_| {})
}

/// The simulators, the folder of the settings file and the app.
pub type Desk = (
    Vec<Simulator>,
    tempfile::TempDir,
    Harness<'static, NeumannApp>,
);

/// Like `desk_of`, with the simulators changed before the app first reads them.
pub fn desk_prepared(
    models: &[SimulatedModel],
    strip_layouts: BTreeMap<String, StoredStripLayout>,
    prepare: impl FnOnce(&[Simulator]),
) -> Desk {
    desk_with(models, prepare, |settings| {
        settings.desk.strip_layouts = strip_layouts;
    })
}

/// Like `desk_prepared`, with the settings changed before the app first reads them. Without a
/// saved window it is fitted to the desk, else it is wide enough for every strip.
pub fn desk_with(
    models: &[SimulatedModel],
    prepare: impl FnOnce(&[Simulator]),
    change: impl FnOnce(&mut Settings),
) -> Desk {
    let simulators: Vec<Simulator> = models
        .iter()
        .enumerate()
        .map(|(index, model)| {
            let simulator = Simulator::start(*model);
            simulator.set_reply_delay(REPLY_DELAY);
            simulator.set_value(paths::SERIAL, Value::from(format!("SIM000000{index}")));
            simulator
        })
        .collect();
    prepare(&simulators);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETTINGS_FILE);
    let mut settings = Settings {
        manual: simulators.iter().map(manual_for).collect(),
        window: Some(SAVED_WINDOW),
        desk: test_desk(),
        ..Settings::default()
    };
    change(&mut settings);
    settings::save(&settings, &path).unwrap();
    let mut harness = harness(path, Vec::new());
    if settings.window.is_some() {
        harness.set_size(egui::vec2(1400.0, 900.0));
    }
    // By name: a strip with a long layout can push its readout out of the window.
    wait_until(&mut harness, "every strip connected", |harness| {
        models.iter().all(|model| {
            let same_model = models.iter().filter(|other| *other == model).count();
            harness.query_all_by_label(device_name(*model)).count() >= same_model
        })
    });
    for simulator in &simulators {
        wait_for_initial_read(&mut harness, simulator);
    }
    (simulators, directory, harness)
}

#[test]
fn the_speaker_ids_are_their_serials_keys() {
    assert_eq!(KH120_ID, format!("serial:{SIMULATED_SERIAL}"));
    assert_eq!(KH750_ID, format!("serial:{KH750_SERIAL}"));
}

/// The JSON pointer of an SSC path, as the simulator's requests are searched.
pub fn pointer(path: &str) -> String {
    format!("/{path}")
}

/// Mouse wheel notches at the pointer.
pub fn wheel(harness: &mut Harness<'static, NeumannApp>, notches: f32) {
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, notches),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
}

pub fn slider_center(harness: &Harness<'static, NeumannApp>, label: &str) -> egui::Pos2 {
    harness
        .get_by_role_and_label(egui::accesskit::Role::Slider, label)
        .rect()
        .center()
}

/// Lower than the KH 750's list of settings a menu offers.
pub const LOW_WINDOW: [f32; 2] = [900.0, 400.0];

/// Opens a submenu with `open`, then scrolls its last entry into the window. Its entries are
/// the buttons it adds.
pub fn last_menu_entry_comes_into_view(
    harness: &mut Harness<'static, NeumannApp>,
    open: impl FnOnce(&mut Harness<'static, NeumannApp>),
) {
    let buttons = |harness: &Harness<'static, NeumannApp>| -> Vec<(String, egui::Rect)> {
        harness
            .query_all_by_role(Role::Button)
            .filter_map(|node| Some((node.accesskit_node().label()?, node.rect())))
            .collect()
    };
    let before: Vec<String> = buttons(harness)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    open(harness);
    let window = harness.ctx.content_rect();
    let last = buttons(harness)
        .into_iter()
        .filter(|(label, _)| !before.contains(label))
        .max_by(|one, other| one.1.bottom().total_cmp(&other.1.bottom()))
        .map(|(label, _)| label)
        .expect("entries in the submenu");
    harness
        .get_by_role_and_label(Role::Button, &last)
        .scroll_to_me();
    harness.run_steps(SCROLL_FRAMES);
    let rect = harness.get_by_role_and_label(Role::Button, &last).rect();
    assert!(
        window.contains_rect(rect),
        "{last}: {rect:?} outside {window:?}"
    );
}

pub fn open_settings(harness: &mut Harness<'static, NeumannApp>) {
    harness.get_by_label(texts::SETTINGS.get()).click();
    wait_for_label(harness, texts::THEME.get());
}

/// Opens the settings on the tab named `tab`.
pub fn open_settings_tab(harness: &mut Harness<'static, NeumannApp>, tab: &str) {
    open_settings(harness);
    harness.get_by_label(tab).click();
    harness.run_steps(2);
}
