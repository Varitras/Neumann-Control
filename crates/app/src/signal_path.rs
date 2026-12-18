//! What the picture of a speaker's signal path shows: which input reaches which output at what
//! share, and the stages between the sum and the output. The KH 750's stages follow Neumann's
//! technical block diagram; other models have none, so their stages are the catalog's, in an
//! order that is not documented. Only what a speaker reported counts; a value not yet read stays
//! unknown.

use neumann_control_core::catalog::{Catalog, Group};
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use crate::panel_tabs::PanelTab;
use crate::paths::path;
use crate::state::SpeakerState;

/// The inputs in the order of a mix list: entry 0 is input A, entry 1 input B (measured).
pub const INPUTS: usize = 2;
/// The level a mix entry reads when that input is off; the catalog's lowest value.
pub const MIX_OFF_DB: f64 = -100.0;

/// A speaker's outputs: the KH 750's sockets A and B, and the speaker's own driver (the KH 750's
/// woofer, a monitor itself). Their order is the KH 750's output meters'.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Socket {
    A,
    B,
    Own,
}

impl Socket {
    pub const ALL: [Socket; 3] = [Socket::A, Socket::B, Socket::Own];

    /// The SSC node of the output (measured: `out` is the woofer, `out1`/`out2` the sockets).
    pub fn node(self) -> &'static str {
        match self {
            Socket::A => "audio/out1",
            Socket::B => "audio/out2",
            Socket::Own => "audio/out",
        }
    }

    pub fn meter_index(self) -> usize {
        match self {
            Socket::A => 0,
            Socket::B => 1,
            Socket::Own => 2,
        }
    }

    pub fn leaf(self, name: &str) -> SscPath {
        path(&format!("{}/{name}", self.node()))
    }

    pub fn mix_path(self) -> SscPath {
        self.leaf("mixer/levels")
    }

    pub fn level_path(self) -> SscPath {
        self.leaf("level")
    }

    pub fn delay_path(self) -> SscPath {
        self.leaf("delay")
    }

    pub fn mute_path(self) -> SscPath {
        self.leaf("mute")
    }

    /// The output's EQ the block diagram calls acoustical controls; the window shows EQ 3 beside it.
    pub fn eq_path(self) -> SscPath {
        self.leaf("eq2")
    }

    /// The crossover the input passes on its way into this output.
    pub fn crossover_path(self, input: usize) -> SscPath {
        self.leaf(&format!("eq1/in{}", input + 1))
    }

    /// A monitor's polarity switch.
    pub fn polarity_path(self) -> SscPath {
        self.leaf("phaseinversion")
    }
}

/// Whether the catalog has `path` for `product`, as a setting or as an EQ container.
pub fn has(catalog: &Catalog, product: &str, path: &SscPath) -> bool {
    let entry = catalog
        .entries_for(product)
        .iter()
        .any(|entry| entry.path == *path);
    let container = catalog
        .eq_containers(product)
        .iter()
        .any(|container| container.path == *path);
    entry || container
}

/// Whether the speaker has the KH 750's output sockets.
pub fn with_sockets(catalog: &Catalog, product: &str) -> bool {
    let entries = catalog.entries_for(product);
    let has_group = |group: Group| entries.iter().any(|entry| entry.group == group);
    has_group(Group::Output1) && has_group(Group::Output2)
}

/// The speaker's outputs, in the order the picture draws them.
pub fn outputs(catalog: &Catalog, product: &str) -> Vec<Socket> {
    match with_sockets(catalog, product) {
        true => Socket::ALL.to_vec(),
        false => vec![Socket::Own],
    }
}

// The KH 750's controls on its back: read over the network, writes refused (measured).
/// The SUBWOOFER PHASE switch.
pub const PHASE_SWITCH: &str = "ui/subwoofer_phase";
/// The low cut control.
pub const LOW_CUT_SWITCH: &str = "ui/subwoofer_low_cut";
/// The polarity switch, 0° or 180°.
pub const POLARITY_SWITCH: &str = "ui/subwoofer_phase_inversion";
/// What that switch reports while the phase is inverted: degrees as text, `"0"` otherwise.
const POLARITY_INVERTED: &str = "-180";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StageKind {
    Eq,
    Phase,
    Fir,
    Delay,
    Level,
    LowCut,
    Polarity,
    Limiter,
}

/// What clicking a stage or a part of the picture leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The output's own settings next to the picture.
    Editor(Socket),
    /// The speaker's EQ window on this container.
    Eq(SscPath),
    /// Another tab of the device panel.
    Tab(PanelTab),
}

/// One stage between the sum and the socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub kind: StageKind,
    /// Where its value is read, if the speaker reports one.
    pub value: Option<SscPath>,
    /// False where the block diagram does not draw it and its place is a guess.
    pub documented: bool,
    pub target: Option<Target>,
}

fn stage(kind: StageKind, value: Option<SscPath>, target: Option<Target>) -> Stage {
    Stage {
        kind,
        value,
        documented: true,
        target,
    }
}

/// The stages after the sum. With the KH 750's sockets in the block diagram's order, where the
/// level of sockets A and B is not drawn: it is put last and marked as a guess. Without them the
/// catalog's stages of the output, all marked as a guess, since no block diagram is known.
pub fn stages(socket: Socket, catalog: &Catalog, product: &str) -> Vec<Stage> {
    let eq = stage(StageKind::Eq, None, Some(Target::Eq(socket.eq_path())));
    let delay = stage(
        StageKind::Delay,
        Some(socket.delay_path()),
        Some(Target::Editor(socket)),
    );
    let level = stage(
        StageKind::Level,
        Some(socket.level_path()),
        Some(Target::Editor(socket)),
    );
    if !with_sockets(catalog, product) {
        let polarity = stage(
            StageKind::Polarity,
            Some(socket.polarity_path()),
            Some(Target::Editor(socket)),
        );
        // A stage is shown where the catalog has what it reads or opens for this model.
        let kept = |stage: &Stage| {
            let needed = match stage.kind {
                StageKind::Eq => Some(socket.eq_path()),
                _ => stage.value.clone(),
            };
            needed.is_some_and(|path| has(catalog, product, &path))
        };
        return [eq, delay, level, polarity]
            .into_iter()
            .filter(kept)
            .map(|stage| Stage {
                documented: false,
                ..stage
            })
            .collect();
    }
    let phase = stage(StageKind::Phase, Some(path(PHASE_SWITCH)), None);
    match socket {
        Socket::Own => vec![
            eq,
            phase,
            stage(StageKind::LowCut, Some(path(LOW_CUT_SWITCH)), None),
            delay,
            level,
            stage(StageKind::Polarity, Some(path(POLARITY_SWITCH)), None),
            stage(
                StageKind::Limiter,
                None,
                Some(Target::Tab(PanelTab::Device)),
            ),
        ],
        Socket::A | Socket::B => vec![
            eq,
            phase,
            stage(StageKind::Fir, None, None),
            delay,
            Stage {
                documented: false,
                ..level
            },
        ],
    }
}

/// Where a click on a route leads: the crossover the input passes into that output, where the
/// model has one, else the output's settings.
pub fn route_target(route: &Route, catalog: &Catalog, product: &str) -> Target {
    let crossover = route.socket.crossover_path(route.input);
    match has(catalog, product, &crossover) {
        true => Target::Eq(crossover),
        false => Target::Editor(route.socket),
    }
}

/// Whether the picture is offered: once the speaker said what it is, and its catalog has a mix.
pub fn offered(catalog: &Catalog, product: &str) -> bool {
    !product.is_empty() && has(catalog, product, &Socket::Own.mix_path())
}

/// The output's mix as the speaker will hold it, when both entries are known numbers.
pub fn mix(speaker: &SpeakerState, socket: Socket) -> Option<[f64; INPUTS]> {
    let entries = speaker.latest(&socket.mix_path())?.as_array()?;
    match entries.as_slice() {
        [a, b] => Some([a.as_f64()?, b.as_f64()?]),
        _ => None,
    }
}

/// Whether a mix entry lets its input through.
pub fn passes(share_db: f64) -> bool {
    share_db > MIX_OFF_DB
}

/// One input reaching one output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    pub input: usize,
    pub socket: Socket,
    pub share_db: f64,
}

/// Every route the mixes of `outputs` open; an output whose mix is unknown has none.
pub fn routes(speaker: &SpeakerState, outputs: &[Socket]) -> Vec<Route> {
    outputs
        .iter()
        .copied()
        .filter_map(|socket| mix(speaker, socket).map(|mix| (socket, mix)))
        .flat_map(|(socket, mix)| {
            mix.into_iter()
                .enumerate()
                .filter(|(_, share_db)| passes(*share_db))
                .map(move |(input, share_db)| Route {
                    input,
                    socket,
                    share_db,
                })
        })
        .collect()
}

/// The mix with one input switched on (0 dB) or off, to be written as a whole; `None` while
/// the mix is unknown, so an unread entry is never written with a made-up value.
pub fn switched_mix(
    speaker: &SpeakerState,
    socket: Socket,
    input: usize,
    on: bool,
) -> Option<Value> {
    let mut mix = mix(speaker, socket)?;
    mix[input] = if on { 0.0 } else { MIX_OFF_DB };
    Some(Value::from(mix.to_vec()))
}

/// The output's mute as the speaker will hold it.
/// Whether the polarity stage among an output's `stages` reports its phase inverted; unknown
/// counts as not inverted.
pub fn inverted(speaker: &SpeakerState, stages: &[Stage]) -> bool {
    stages
        .iter()
        .filter(|stage| stage.kind == StageKind::Polarity)
        .filter_map(|stage| stage.value.as_ref())
        .filter_map(|path| speaker.latest(path))
        .any(|value| *value == Value::Bool(true) || value.as_str() == Some(POLARITY_INVERTED))
}

pub fn muted(speaker: &SpeakerState, socket: Socket) -> Option<bool> {
    speaker.latest(&socket.mute_path())?.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SpeakerKey;
    use neumann_control_core::address::parse_address;
    use neumann_control_core::speaker::Event;
    use serde_json::json;

    fn speaker_with(values: &[(&str, Value)]) -> SpeakerState {
        let address = parse_address("fe80::1%7", neumann_control_core::address::SSC_PORT).unwrap();
        let mut speaker = SpeakerState::new(SpeakerKey::Address(address), address);
        for (text, value) in values {
            let event = Event::Value {
                path: path(text),
                value: value.clone(),
            };
            speaker.apply(event, 0.0);
        }
        speaker
    }

    /// The phase is inverted where the output's polarity stage says so: a monitor's own switch
    /// or the KH 750 woofer's rear switch; unknown and off are not inverted.
    #[test]
    fn the_phase_is_inverted_where_the_polarity_stage_says_so() {
        let catalog = Catalog::embedded();
        let monitor = stages(Socket::Own, catalog, "KH 120 II");
        let woofer = stages(Socket::Own, catalog, "KH 750 DSP");
        let on = speaker_with(&[(PHASE_INVERSION_PATH, json!(true))]);
        assert!(inverted(&on, &monitor));
        let off = speaker_with(&[(PHASE_INVERSION_PATH, json!(false))]);
        assert!(!inverted(&off, &monitor));
        assert!(!inverted(&speaker_with(&[]), &monitor));
        // The rear switch reports its position in degrees, as text.
        let rear = speaker_with(&[(POLARITY_SWITCH, json!("-180"))]);
        assert!(inverted(&rear, &woofer));
        assert!(!inverted(&rear, &monitor));
        let rear_off = speaker_with(&[(POLARITY_SWITCH, json!("0"))]);
        assert!(!inverted(&rear_off, &woofer));
    }

    const PHASE_INVERSION_PATH: &str = "audio/out/phaseinversion";

    /// The KH 750's factory mix, measured (A and B to their sockets, both to the woofer), with
    /// input B turned down to -6 dB on socket B.
    fn factory() -> SpeakerState {
        speaker_with(&[
            ("audio/out/mixer/levels", json!([0.0, 0.0])),
            ("audio/out1/mixer/levels", json!([0.0, -100.0])),
            ("audio/out2/mixer/levels", json!([-100.0, -6.0])),
        ])
    }

    #[test]
    fn the_factory_mix_opens_four_routes() {
        let routes = routes(&factory(), &Socket::ALL);
        let pairs: Vec<(usize, Socket)> = routes
            .iter()
            .map(|route| (route.input, route.socket))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (0, Socket::A),
                (1, Socket::B),
                (0, Socket::Own),
                (1, Socket::Own)
            ]
        );
        assert_eq!(routes[1].share_db, -6.0);
    }

    /// The catalog's floor and anything a speaker reports below it are off.
    #[test]
    fn a_share_at_or_below_the_floor_opens_no_route() {
        let speaker = speaker_with(&[
            ("audio/out/mixer/levels", json!([-100.0, -120.0])),
            ("audio/out1/mixer/levels", json!([-99.5, -100.0])),
        ]);
        let routes = routes(&speaker, &Socket::ALL);
        assert_eq!(routes.len(), 1);
        assert_eq!((routes[0].input, routes[0].socket), (0, Socket::A));
    }

    /// Switching one input on wrote the other as off when its entry was never read.
    #[test]
    fn an_unknown_mix_draws_no_route_and_is_never_written() {
        let speaker = speaker_with(&[("audio/out1/mixer/levels", json!([0.0]))]);
        assert!(routes(&speaker, &Socket::ALL).is_empty());
        assert_eq!(switched_mix(&speaker, Socket::A, 1, true), None);
        assert_eq!(switched_mix(&speaker, Socket::B, 0, true), None);
    }

    #[test]
    fn switching_an_input_keeps_the_other_entry() {
        let speaker = factory();
        assert_eq!(
            switched_mix(&speaker, Socket::B, 0, true),
            Some(json!([0.0, -6.0]))
        );
        assert_eq!(
            switched_mix(&speaker, Socket::Own, 1, false),
            Some(json!([0.0, -100.0]))
        );
    }

    #[test]
    fn the_stages_follow_the_block_diagram() {
        let kinds = |socket| {
            stages(socket, Catalog::embedded(), "KH 750")
                .into_iter()
                .map(|stage| stage.kind)
                .collect::<Vec<_>>()
        };
        use StageKind::*;
        assert_eq!(kinds(Socket::A), vec![Eq, Phase, Fir, Delay, Level]);
        assert_eq!(kinds(Socket::B), vec![Eq, Phase, Fir, Delay, Level]);
        assert_eq!(
            kinds(Socket::Own),
            vec![Eq, Phase, LowCut, Delay, Level, Polarity, Limiter]
        );
    }

    /// The block diagram has no level on the sockets; only there the place is a guess.
    #[test]
    fn only_the_level_of_the_sockets_is_undocumented() {
        let guesses: Vec<(Socket, StageKind)> = Socket::ALL
            .into_iter()
            .flat_map(|socket| {
                stages(socket, Catalog::embedded(), "KH 750")
                    .into_iter()
                    .map(move |stage| (socket, stage))
            })
            .filter(|(_, stage)| !stage.documented)
            .map(|(socket, stage)| (socket, stage.kind))
            .collect();
        assert_eq!(
            guesses,
            vec![(Socket::A, StageKind::Level), (Socket::B, StageKind::Level)]
        );
    }

    #[test]
    fn clicks_lead_to_the_eq_the_editor_or_the_device_tab() {
        let target = |socket, kind| {
            stages(socket, Catalog::embedded(), "KH 750")
                .into_iter()
                .find(|stage| stage.kind == kind)
                .and_then(|stage| stage.target)
        };
        assert_eq!(
            target(Socket::Own, StageKind::Eq),
            Some(Target::Eq(path("audio/out/eq2")))
        );
        assert_eq!(
            target(Socket::B, StageKind::Eq),
            Some(Target::Eq(path("audio/out2/eq2")))
        );
        assert_eq!(
            target(Socket::A, StageKind::Delay),
            Some(Target::Editor(Socket::A))
        );
        assert_eq!(
            target(Socket::Own, StageKind::Limiter),
            Some(Target::Tab(PanelTab::Device))
        );
        for kind in [
            StageKind::Phase,
            StageKind::LowCut,
            StageKind::Polarity,
            StageKind::Fir,
        ] {
            assert_eq!(target(Socket::Own, kind).or(target(Socket::A, kind)), None);
        }
    }

    #[test]
    fn a_route_s_crossover_is_its_input_s_in_that_output() {
        assert_eq!(Socket::Own.crossover_path(0), path("audio/out/eq1/in1"));
        assert_eq!(Socket::B.crossover_path(1), path("audio/out2/eq1/in2"));
    }

    #[test]
    fn the_sockets_are_where_the_catalog_has_them() {
        let catalog = Catalog::embedded();
        assert!(with_sockets(catalog, "KH 750"));
        assert!(with_sockets(catalog, "KH 750 DSP"));
        assert!(!with_sockets(catalog, "KH 120 II"));
        assert!(!with_sockets(catalog, ""));
    }

    /// The catalog's floor of a mix entry is the value the model treats as off.
    #[test]
    fn off_is_the_catalog_s_floor() {
        let catalog = Catalog::embedded();
        let entry = crate::paths::catalog_entry(catalog, &Socket::A.mix_path()).unwrap();
        assert_eq!(entry.min, Some(MIX_OFF_DB));
    }

    /// A monitor has one output, the speaker itself; the KH 750 its two sockets and its woofer.
    #[test]
    fn the_outputs_come_from_the_catalog() {
        let catalog = Catalog::embedded();
        assert_eq!(
            outputs(catalog, "KH 750"),
            vec![Socket::A, Socket::B, Socket::Own]
        );
        assert_eq!(outputs(catalog, "KH 120 II"), vec![Socket::Own]);
        assert_eq!(outputs(catalog, "KH 80"), vec![Socket::Own]);
    }

    /// Every model with a mix is offered, once its product is known.
    #[test]
    fn every_known_model_is_offered() {
        let catalog = Catalog::embedded();
        assert!(offered(catalog, "KH 120 II"));
        assert!(offered(catalog, "KH 80"));
        assert!(!offered(catalog, ""));
    }

    /// The polarity switch is the monitors'; looking it up without the product gave the KH 750
    /// one too.
    #[test]
    fn a_path_counts_only_for_the_models_that_have_it() {
        let catalog = Catalog::embedded();
        let polarity = Socket::Own.polarity_path();
        assert!(has(catalog, "KH 120 II", &polarity));
        assert!(!has(catalog, "KH 750", &polarity));
        assert!(has(catalog, "KH 750", &Socket::Own.crossover_path(0)));
        assert!(!has(catalog, "KH 120 II", &Socket::Own.crossover_path(0)));
    }

    /// Without a block diagram: what the catalog has, all marked as a guess, each with a click.
    #[test]
    fn a_monitor_s_stages_are_its_catalog_s_and_undocumented() {
        let catalog = Catalog::embedded();
        let monitor = stages(Socket::Own, catalog, "KH 120 II");
        let kinds: Vec<StageKind> = monitor.iter().map(|stage| stage.kind).collect();
        use StageKind::*;
        assert_eq!(kinds, vec![Eq, Delay, Level, Polarity]);
        assert!(monitor
            .iter()
            .all(|stage| !stage.documented && stage.target.is_some()));
        assert_eq!(monitor[3].value, Some(Socket::Own.polarity_path()));
    }

    /// A monitor has no crossover: a route leads to the output's settings.
    #[test]
    fn a_route_leads_to_the_crossover_or_the_editor() {
        let catalog = Catalog::embedded();
        let route = Route {
            input: 1,
            socket: Socket::Own,
            share_db: 0.0,
        };
        assert_eq!(
            route_target(&route, catalog, "KH 750"),
            Target::Eq(path("audio/out/eq1/in2"))
        );
        assert_eq!(
            route_target(&route, catalog, "KH 120 II"),
            Target::Editor(Socket::Own)
        );
    }
}
