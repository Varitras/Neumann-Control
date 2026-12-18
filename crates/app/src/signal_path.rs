//! What the picture of a KH 750's signal path shows: which input reaches which output socket at
//! what share, and the stages between the sum and the socket in the order of Neumann's technical
//! block diagram. Only what a speaker reported counts; a value not yet read stays unknown.

use neumann_control_core::catalog::{Catalog, Group};
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use crate::panel_tabs::PanelTab;
use crate::paths::{self, path};
use crate::state::SpeakerState;

/// The inputs in the order of a mix list: entry 0 is input A, entry 1 input B (measured).
pub const INPUTS: usize = 2;
/// The level a mix entry reads when that input is off; the catalog's lowest value.
pub const MIX_OFF_DB: f64 = -100.0;

/// The KH 750's three outputs, in the order the output meters report them (A, B, own woofer).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Socket {
    A,
    B,
    Subwoofer,
}

impl Socket {
    pub const ALL: [Socket; 3] = [Socket::A, Socket::B, Socket::Subwoofer];

    /// The SSC node of the output (measured: `out` is the woofer, `out1`/`out2` the sockets).
    pub fn node(self) -> &'static str {
        match self {
            Socket::A => "audio/out1",
            Socket::B => "audio/out2",
            Socket::Subwoofer => "audio/out",
        }
    }

    pub fn meter_index(self) -> usize {
        match self {
            Socket::A => 0,
            Socket::B => 1,
            Socket::Subwoofer => 2,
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
}

/// A switch on the back of the KH 750; the speaker refuses writes to it (measured).
pub const PHASE_SWITCH: &str = "ui/subwoofer_phase";
pub const LOW_CUT_SWITCH: &str = "ui/subwoofer_low_cut";
pub const POLARITY_SWITCH: &str = "ui/subwoofer_phase_inversion";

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

/// The stages after the sum, in the block diagram's order. The level of sockets A and B is not
/// in the diagram; it is put last and marked as a guess.
pub fn stages(socket: Socket) -> Vec<Stage> {
    let eq = stage(StageKind::Eq, None, Some(Target::Eq(socket.eq_path())));
    let phase = stage(StageKind::Phase, Some(path(PHASE_SWITCH)), None);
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
    match socket {
        Socket::Subwoofer => vec![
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

/// Whether the picture is offered: the speaker's catalog has the two output sockets.
pub fn offered(catalog: &Catalog, product: &str) -> bool {
    let entries = catalog.entries_for(product);
    let has = |group: Group| entries.iter().any(|entry| entry.group == group);
    has(Group::Output1) && has(Group::Output2)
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

/// Every route the speaker's mixes open; an output whose mix is unknown has none.
pub fn routes(speaker: &SpeakerState) -> Vec<Route> {
    Socket::ALL
        .into_iter()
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
pub fn muted(speaker: &SpeakerState, socket: Socket) -> Option<bool> {
    speaker.latest(&socket.mute_path())?.as_bool()
}

/// The text of `audio/in/current_input`, the source both inputs come from.
pub fn source_path() -> SscPath {
    path(paths::CURRENT_INPUT)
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
        let routes = routes(&factory());
        let pairs: Vec<(usize, Socket)> = routes
            .iter()
            .map(|route| (route.input, route.socket))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (0, Socket::A),
                (1, Socket::B),
                (0, Socket::Subwoofer),
                (1, Socket::Subwoofer)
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
        let routes = routes(&speaker);
        assert_eq!(routes.len(), 1);
        assert_eq!((routes[0].input, routes[0].socket), (0, Socket::A));
    }

    /// Switching one input on wrote the other as off when its entry was never read.
    #[test]
    fn an_unknown_mix_draws_no_route_and_is_never_written() {
        let speaker = speaker_with(&[("audio/out1/mixer/levels", json!([0.0]))]);
        assert!(routes(&speaker).is_empty());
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
            switched_mix(&speaker, Socket::Subwoofer, 1, false),
            Some(json!([0.0, -100.0]))
        );
    }

    #[test]
    fn the_stages_follow_the_block_diagram() {
        let kinds = |socket| {
            stages(socket)
                .into_iter()
                .map(|stage| stage.kind)
                .collect::<Vec<_>>()
        };
        use StageKind::*;
        assert_eq!(kinds(Socket::A), vec![Eq, Phase, Fir, Delay, Level]);
        assert_eq!(kinds(Socket::B), vec![Eq, Phase, Fir, Delay, Level]);
        assert_eq!(
            kinds(Socket::Subwoofer),
            vec![Eq, Phase, LowCut, Delay, Level, Polarity, Limiter]
        );
    }

    /// The block diagram has no level on the sockets; only there the place is a guess.
    #[test]
    fn only_the_level_of_the_sockets_is_undocumented() {
        let guesses: Vec<(Socket, StageKind)> = Socket::ALL
            .into_iter()
            .flat_map(|socket| stages(socket).into_iter().map(move |stage| (socket, stage)))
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
            stages(socket)
                .into_iter()
                .find(|stage| stage.kind == kind)
                .and_then(|stage| stage.target)
        };
        assert_eq!(
            target(Socket::Subwoofer, StageKind::Eq),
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
            target(Socket::Subwoofer, StageKind::Limiter),
            Some(Target::Tab(PanelTab::Device))
        );
        for kind in [
            StageKind::Phase,
            StageKind::LowCut,
            StageKind::Polarity,
            StageKind::Fir,
        ] {
            assert_eq!(
                target(Socket::Subwoofer, kind).or(target(Socket::A, kind)),
                None
            );
        }
    }

    #[test]
    fn a_route_s_crossover_is_its_input_s_in_that_output() {
        assert_eq!(
            Socket::Subwoofer.crossover_path(0),
            path("audio/out/eq1/in1")
        );
        assert_eq!(Socket::B.crossover_path(1), path("audio/out2/eq1/in2"));
    }

    #[test]
    fn the_picture_is_offered_where_the_catalog_has_the_sockets() {
        let catalog = Catalog::embedded();
        assert!(offered(catalog, "KH 750"));
        assert!(offered(catalog, "KH 750 DSP"));
        assert!(!offered(catalog, "KH 120 II"));
        assert!(!offered(catalog, ""));
    }

    /// The catalog's floor of a mix entry is the value the model treats as off.
    #[test]
    fn off_is_the_catalog_s_floor() {
        let catalog = Catalog::embedded();
        let entry = paths::catalog_entry(catalog, &Socket::A.mix_path()).unwrap();
        assert_eq!(entry.min, Some(MIX_OFF_DB));
    }
}
