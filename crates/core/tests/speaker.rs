use std::net::{Ipv6Addr, SocketAddrV6, TcpListener};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use neumann_control_core::address::link_local_addresses;
use neumann_control_core::catalog::Catalog;
use neumann_control_core::schema_walk::{read_all, WalkError, MAX_SCHEMA_DEPTH, MAX_SCHEMA_NODES};
use neumann_control_core::simulator::{Fault, SimulatedModel, Simulator};
use neumann_control_core::speaker::{
    spawn, Command, Event, Events, Identity, SpeakerHandle, Target, Timing,
};
use neumann_control_core::ssc::client::Client;
use neumann_control_core::ssc::wire::{DeviceError, SscPath};
use serde_json::{json, Value};

const EVENT_DEADLINE: Duration = Duration::from_secs(5);
// A refused loopback connect takes about 2 s on Windows, so a restart needs a few of them.
const RECOVERY_DEADLINE: Duration = Duration::from_secs(15);
const REQUEST_POLL_INTERVAL: Duration = Duration::from_millis(10);
const QUIET_PERIOD: Duration = Duration::from_millis(300);
const STOP_DEADLINE: Duration = Duration::from_secs(1);
// Slow enough that a walk or connect-time read takes many seconds.
const SLOW_REPLY: Duration = Duration::from_millis(200);
const LONG_INTERVAL: Duration = Duration::from_secs(60);
const KH_120_II_LEAVES: usize = 50;
const KH_120_II_PRODUCT: &str = "KH 120 II";
const KH_750_PRODUCT: &str = "KH 750";
const KH_120_II_SERIAL: &str = "SIM0001234";
/// An index no interface of a computer has.
const GONE_INTERFACE: u32 = 4_000_000;
// Each other interface of the computer can take a whole connect timeout first.
const REACH_DEADLINE: Duration = Duration::from_secs(40);

fn path(text: &str) -> SscPath {
    SscPath::parse(text).expect("a valid path")
}

fn short_timing() -> Timing {
    Timing {
        meter: Duration::from_millis(20),
        fast: Duration::from_millis(50),
        slow: Duration::from_millis(200),
        reconnect: Duration::from_millis(100),
        ..Timing::default()
    }
}

fn quiet_timing() -> Timing {
    Timing {
        meter: LONG_INTERVAL,
        fast: LONG_INTERVAL,
        slow: LONG_INTERVAL,
        reconnect: Duration::from_millis(100),
        ..Timing::default()
    }
}

fn no_wake() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {})
}

fn start_worker(
    address: SocketAddrV6,
    expected_serial: Option<&str>,
    timing: Timing,
) -> (SpeakerHandle, Events) {
    let target = Target {
        address,
        expected_serial: expected_serial.map(str::to_owned),
    };
    spawn(target, timing, no_wake())
}

/// Every event up to and including the first that matches; panics when none comes in time.
fn collect_until(
    events: &Events,
    deadline: Duration,
    matches: impl Fn(&Event) -> bool,
) -> Vec<Event> {
    let end = Instant::now() + deadline;
    let mut seen = Vec::new();
    loop {
        let remaining = end.saturating_duration_since(Instant::now());
        match events.recv_timeout(remaining) {
            Ok(event) => {
                let found = matches(&event);
                seen.push(event);
                if found {
                    return seen;
                }
            }
            Err(error) => panic!("no matching event ({error:?}); seen: {seen:?}"),
        }
    }
}

fn is_connected(event: &Event) -> bool {
    matches!(event, Event::Connected(_))
}

fn is_unreachable(event: &Event) -> bool {
    matches!(event, Event::Unreachable(_))
}

fn is_value_of(event: &Event, wanted: &SscPath) -> bool {
    matches!(event, Event::Value { path, .. } if path == wanted)
}

/// Whether a parsed request names `wanted`, read or write.
fn request_names(request: &Value, wanted: &SscPath) -> bool {
    wanted
        .segments()
        .iter()
        .try_fold(request, |node, segment| node.get(segment))
        .is_some()
}

fn count_requests(simulator: &Simulator, wanted: &SscPath) -> usize {
    simulator
        .requests()
        .iter()
        .filter(|request| request_names(request, wanted))
        .count()
}

fn wait_for_requests(simulator: &Simulator, wanted: &SscPath, count: usize, deadline: Duration) {
    let end = Instant::now() + deadline;
    while count_requests(simulator, wanted) < count {
        assert!(
            Instant::now() < end,
            "fewer than {count} requests for {wanted}"
        );
        thread::sleep(REQUEST_POLL_INTERVAL);
    }
}

/// The last path the worker reads when connecting: once its value arrives, polling has begun.
fn last_initial_path(product: &str) -> SscPath {
    Catalog::embedded()
        .entries_for(product)
        .last()
        .expect("the catalog lists entries")
        .path
        .clone()
}

/// Accepts connections and closes them at once: a peer that is there but never answers a
/// request, so every attempt fails fast.
struct ClosingListener {
    address: SocketAddrV6,
    accepted: Arc<AtomicUsize>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ClosingListener {
    fn start() -> ClosingListener {
        let listener = TcpListener::bind(SocketAddrV6::new(Ipv6Addr::LOCALHOST, 0, 0, 0))
            .expect("IPv6 loopback is available");
        let std::net::SocketAddr::V6(address) = listener.local_addr().expect("a bound address")
        else {
            panic!("listener is not IPv6");
        };
        let accepted = Arc::new(AtomicUsize::new(0));
        let stopping = Arc::new(AtomicBool::new(false));
        let thread = thread::spawn({
            let accepted = Arc::clone(&accepted);
            let stopping = Arc::clone(&stopping);
            move || {
                for incoming in listener.incoming() {
                    if stopping.load(Ordering::SeqCst) {
                        break;
                    }
                    drop(incoming);
                    accepted.fetch_add(1, Ordering::SeqCst);
                }
            }
        });
        ClosingListener {
            address,
            accepted,
            stopping,
            thread: Some(thread),
        }
    }

    fn wait_for_accepts(&self, count: usize) {
        let end = Instant::now() + EVENT_DEADLINE;
        while self.accepted.load(Ordering::SeqCst) < count {
            assert!(
                Instant::now() < end,
                "fewer than {count} connection attempts"
            );
            thread::sleep(REQUEST_POLL_INTERVAL);
        }
    }
}

impl Drop for ClosingListener {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        let _ = std::net::TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Name, firmware, model or serial missing (404) or `null`: the speaker answers, so it is
/// connected with that field empty. Each made it unreachable, and the app kept reconnecting.
#[test]
fn a_missing_or_null_identity_field_leaves_it_empty() {
    const FIELDS: [&str; 4] = [
        "device/name",
        "device/identity/version",
        "device/identity/product",
        "device/identity/serial",
    ];
    for field in FIELDS {
        for missing in [true, false] {
            let simulator = Simulator::start(SimulatedModel::Kh120Ii);
            match missing {
                true => simulator.remove_value(field),
                false => simulator.set_value(field, Value::Null),
            }
            let (_handle, events) = start_worker(simulator.address(), None, quiet_timing());
            let seen = collect_until(&events, EVENT_DEADLINE, |event| {
                is_connected(event) || is_unreachable(event)
            });
            let Some(Event::Connected(identity)) = seen.last() else {
                panic!("{field}, missing {missing}: {seen:?}");
            };
            let read = match field {
                "device/name" => &identity.name,
                "device/identity/version" => &identity.version,
                "device/identity/product" => &identity.product,
                _ => &identity.serial,
            };
            assert_eq!(read, "", "{field}, missing {missing}");
        }
    }
}

/// A speaker added from a scan expects the serial as the scan cleaned it (no control
/// characters, at most 64 characters); the serial read over SSC is cleaned the same way before
/// it is compared, or that speaker was locked out with a serial mismatch.
#[test]
fn a_serial_is_compared_as_the_scan_cleaned_it() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_value(
        "device/identity/serial",
        json!(format!("{KH_120_II_SERIAL}\u{7}")),
    );
    let (_handle, events) =
        start_worker(simulator.address(), Some(KH_120_II_SERIAL), quiet_timing());
    let seen = collect_until(&events, EVENT_DEADLINE, |event| {
        is_connected(event) || matches!(event, Event::SerialMismatch { .. })
    });
    let Some(Event::Connected(identity)) = seen.last() else {
        panic!("{seen:?}");
    };
    assert_eq!(identity.serial, KH_120_II_SERIAL);
}

/// A serial that is no text (measured: it always is) is no serial: a speaker added by address
/// is not pinned to it, so its real serial is taken at the next connection.
#[test]
fn a_serial_of_the_wrong_type_is_not_taken() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_value("device/identity/serial", json!(7));
    let (_handle, events) = start_worker(simulator.address(), None, quiet_timing());
    let seen = collect_until(&events, EVENT_DEADLINE, is_connected);
    let Some(Event::Connected(identity)) = seen.last() else {
        panic!("no identity: {seen:?}");
    };
    assert_eq!(identity.serial, "");

    simulator.set_value("device/identity/serial", json!(KH_120_II_SERIAL));
    simulator.inject(Fault::CloseConnection);
    let seen = collect_until(&events, RECOVERY_DEADLINE, is_connected);
    assert!(
        !seen
            .iter()
            .any(|event| matches!(event, Event::SerialMismatch { .. })),
        "{seen:?}"
    );
    let Some(Event::Connected(identity)) = seen.last() else {
        panic!("no identity: {seen:?}");
    };
    assert_eq!(identity.serial, KH_120_II_SERIAL);
}

#[test]
fn worker_reports_identity_then_values() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let woken = Arc::new(AtomicUsize::new(0));
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new({
        let woken = Arc::clone(&woken);
        move || {
            woken.fetch_add(1, Ordering::SeqCst);
        }
    });
    let target = Target {
        address: simulator.address(),
        expected_serial: Some(KH_120_II_SERIAL.to_owned()),
    };
    let (_handle, events) = spawn(target, short_timing(), wake);

    let first = events.recv_timeout(EVENT_DEADLINE).expect("an event");
    assert_eq!(
        first,
        Event::Connected(Identity {
            product: KH_120_II_PRODUCT.to_owned(),
            version: "1_7_3".to_owned(),
            serial: KH_120_II_SERIAL.to_owned(),
            name: "Simulated KH 120 II".to_owned(),
        })
    );
    let level = path("audio/out/level");
    let seen = collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &level));
    let expected = Event::Value {
        path: level,
        value: simulator
            .value("audio/out/level")
            .expect("the sim has a level"),
    };
    assert_eq!(seen.last(), Some(&expected));
    // wake runs after the event is sent, so it may trail the receiver by a moment.
    let end = Instant::now() + EVENT_DEADLINE;
    while woken.load(Ordering::SeqCst) < seen.len() + 1 {
        assert!(Instant::now() < end, "wake was not called for every event");
        thread::sleep(REQUEST_POLL_INTERVAL);
    }
}

#[test]
fn set_command_emits_confirmed_value() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), None, short_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    let mute = path("audio/out/mute");
    handle.send(Command::Set {
        path: mute.clone(),
        value: json!(true),
    });
    // The write's own answer, not a later poll of the path.
    collect_until(&events, EVENT_DEADLINE, |event| {
        *event
            == Event::Written {
                path: mute.clone(),
                value: json!(true),
            }
    });
    assert_eq!(simulator.value("audio/out/mute"), Some(json!(true)));
}

/// A read asked for between polls reports the value the speaker holds now.
#[test]
fn a_read_command_reports_the_value_as_it_is_now() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    let mute = path("audio/out/mute");
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &mute));
    simulator.set_value("audio/out/mute", json!(true));
    handle.send(Command::Read(mute.clone()));
    collect_until(&events, EVENT_DEADLINE, |event| {
        *event
            == Event::Value {
                path: mute.clone(),
                value: json!(true),
            }
    });
}

/// A simulator on this computer's own link-local address, and that address through an interface
/// index that does not exist; `None` on a computer without one.
fn simulator_behind_a_gone_interface() -> Option<(Simulator, SocketAddrV6)> {
    let local = link_local_addresses().pop()?;
    let simulator = Simulator::start_on(SimulatedModel::Kh120Ii, local).unwrap();
    let reached = simulator.address();
    let gone = SocketAddrV6::new(*reached.ip(), reached.port(), 0, GONE_INTERFACE);
    Some((simulator, gone))
}

/// Windows numbers its interfaces anew: the worker finds the speaker through the interface that
/// has the address now and says so before `Connected`.
#[test]
fn a_link_local_speaker_is_reached_through_its_new_interface() {
    let Some((simulator, gone)) = simulator_behind_a_gone_interface() else {
        eprintln!("no link-local IPv6 address on this computer: nothing to reach through");
        return;
    };
    let (_handle, events) = start_worker(gone, None, short_timing());
    let seen = collect_until(&events, REACH_DEADLINE, is_connected);
    let reached = Event::Reached(simulator.address());
    assert_eq!(seen[seen.len() - 2], reached, "{seen:?}");
}

/// Another speaker answers at the address through another interface: it is not taken for the
/// expected one, and the app is not told of a new address.
#[test]
fn another_serial_through_another_interface_is_no_new_address() {
    let Some((_simulator, gone)) = simulator_behind_a_gone_interface() else {
        eprintln!("no link-local IPv6 address on this computer: nothing to reach through");
        return;
    };
    let (_handle, events) = start_worker(gone, Some("ANOTHER"), short_timing());
    let seen = collect_until(&events, REACH_DEADLINE, |event| {
        matches!(event, Event::SerialMismatch { .. })
    });
    let told = seen.iter().any(|event| matches!(event, Event::Reached(_)));
    assert!(!told, "{seen:?}");
}

#[test]
fn read_only_set_emits_rejection_and_reread() {
    let simulator = Simulator::start(SimulatedModel::Kh750);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    let standby = path("device/standby/enabled");
    let current = simulator
        .value("device/standby/enabled")
        .expect("the sim has the path");
    let refused = Value::Bool(!current.as_bool().expect("a switch"));
    handle.send(Command::Set {
        path: standby.clone(),
        value: refused,
    });
    let seen = collect_until(&events, EVENT_DEADLINE, |event| {
        matches!(event, Event::WriteRejected { .. })
    });
    let Some(Event::WriteRejected { path, error }) = seen.last() else {
        unreachable!("collect_until returns the match last");
    };
    assert_eq!(path, &standby);
    assert_eq!(error.code, DeviceError::READ_ONLY);

    let reread = events.recv_timeout(EVENT_DEADLINE).expect("the re-read");
    assert_eq!(
        reread,
        Event::Value {
            path: standby,
            value: current,
        }
    );
}

#[test]
fn absent_path_is_reported_once_and_not_polled_again() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.remove_value("audio/out/mute");
    let (_handle, events) = start_worker(simulator.address(), None, short_timing());

    let mute = path("audio/out/mute");
    let mut seen = collect_until(&events, EVENT_DEADLINE, |event| {
        *event == Event::Absent(mute.clone())
    });
    // Another fast path read three more times proves several fast rounds went by.
    let level = path("audio/out/level");
    for _ in 0..3 {
        seen.extend(collect_until(&events, EVENT_DEADLINE, |event| {
            is_value_of(event, &level)
        }));
    }

    let absent_reports = seen
        .iter()
        .filter(|event| **event == Event::Absent(mute.clone()))
        .count();
    assert_eq!(absent_reports, 1);
    assert_eq!(count_requests(&simulator, &mute), 1);
}

#[test]
fn null_value_from_the_device_keeps_the_connection() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_value("audio/out/mute", Value::Null);
    // Only fast paths repeat, so the product is read only when a connection starts.
    let timing = Timing {
        meter: LONG_INTERVAL,
        slow: LONG_INTERVAL,
        ..short_timing()
    };
    let (_handle, events) = start_worker(simulator.address(), None, timing);

    let mute = path("audio/out/mute");
    let level = path("audio/out/level");
    let mut seen = collect_until(&events, EVENT_DEADLINE, is_connected);
    wait_for_requests(&simulator, &mute, 3, EVENT_DEADLINE);
    seen.extend(collect_until(&events, EVENT_DEADLINE, |event| {
        is_value_of(event, &level)
    }));

    assert!(!seen.iter().any(is_unreachable), "seen: {seen:?}");
    assert!(!seen.iter().any(|event| is_value_of(event, &mute)));
    // A connection reads the product twice (identity check, then the catalog's first round);
    // a reconnect would add two more.
    assert_eq!(
        count_requests(&simulator, &path("device/identity/product")),
        2
    );
}

/// A `Set` to a path the speaker lacks is answered as a write, apart from the read that found
/// the path missing, so the app can tell which of its writes the answer is for.
#[test]
fn set_on_absent_path_is_answered_as_a_write() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.remove_value("audio/out/mute");
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    let mute = path("audio/out/mute");
    collect_until(&events, EVENT_DEADLINE, |event| {
        *event == Event::Absent(mute.clone())
    });

    handle.send(Command::Set {
        path: mute.clone(),
        value: json!(true),
    });
    collect_until(&events, EVENT_DEADLINE, |event| {
        *event == Event::WriteAbsent(mute.clone())
    });
}

#[test]
fn commands_run_before_polling() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let busy = Timing {
        meter: LONG_INTERVAL,
        fast: Duration::from_millis(1),
        slow: Duration::from_millis(1),
        reconnect: Duration::from_millis(100),
        ..Timing::default()
    };
    let (handle, events) = start_worker(simulator.address(), None, busy);
    // A fast path read twice means the connect-time read is over and polling runs nonstop.
    let level = path("audio/out/level");
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &level));
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &level));

    handle.send(Command::Set {
        path: level.clone(),
        value: json!(90.0),
    });
    let after_send = simulator.requests().len();
    collect_until(&events, EVENT_DEADLINE, |event| {
        *event
            == Event::Written {
                path: level.clone(),
                value: json!(90.0),
            }
    });

    let requests = simulator.requests();
    let set_index = requests
        .iter()
        .position(|request| request["audio"]["out"]["level"] == json!(90.0))
        .expect("the set reached the simulator");
    // At most the one poll that was already under way may come first.
    assert!(
        set_index <= after_send + 1,
        "set was request {set_index}, {after_send} requests when it was sent"
    );
}

#[test]
fn meters_are_polled_between_slow_paths() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let busy = Timing {
        meter: Duration::from_millis(50),
        fast: Duration::from_millis(1),
        slow: Duration::from_millis(1),
        reconnect: Duration::from_millis(100),
        ..Timing::default()
    };
    let (_handle, events) = start_worker(simulator.address(), None, busy);
    let last = last_initial_path(KH_120_II_PRODUCT);
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &last));

    let meter = path("m/in/level");
    let slow = path("device/name");
    let meters_before = count_requests(&simulator, &meter);
    let slow_before = count_requests(&simulator, &slow);
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end && count_requests(&simulator, &meter) < meters_before + 10 {
        // Read like the app does; unread events would pause polling.
        events.try_iter().for_each(drop);
        thread::sleep(REQUEST_POLL_INTERVAL);
    }

    assert!(count_requests(&simulator, &meter) >= meters_before + 10);
    assert!(count_requests(&simulator, &slow) > slow_before);
}

#[test]
fn worker_recovers_after_simulator_restart() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let address = simulator.address();
    let (_handle, events) = start_worker(address, None, short_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    simulator.stop();
    let seen = collect_until(&events, EVENT_DEADLINE, is_unreachable);
    let Some(Event::Unreachable(reason)) = seen.last() else {
        unreachable!("collect_until returns the match last");
    };
    assert!(!reason.contains(&address.ip().to_string()));

    let _restarted =
        Simulator::start_on(SimulatedModel::Kh120Ii, address).expect("the port is free");
    let seen = collect_until(&events, RECOVERY_DEADLINE, is_connected);
    assert!(!seen.iter().any(is_unreachable), "outage reported twice");
}

#[test]
fn unreachable_is_reported_once_per_outage() {
    let listener = ClosingListener::start();
    let (_handle, events) = start_worker(listener.address, None, short_timing());

    collect_until(&events, EVENT_DEADLINE, is_unreachable);
    listener.wait_for_accepts(3);

    let further: Vec<Event> = events.try_iter().collect();
    assert_eq!(further, Vec::new());
}

#[test]
fn commands_while_unreachable_fail_at_once() {
    let listener = ClosingListener::start();
    let timing = Timing {
        reconnect: LONG_INTERVAL,
        ..short_timing()
    };
    let (handle, events) = start_worker(listener.address, None, timing);
    collect_until(&events, EVENT_DEADLINE, is_unreachable);

    let level = path("audio/out/level");
    handle.send(Command::Set {
        path: level.clone(),
        value: json!(90.0),
    });
    handle.send(Command::ReadAll);
    let failed = events
        .recv_timeout(EVENT_DEADLINE)
        .expect("a write failure");
    assert!(matches!(failed, Event::WriteFailed { path, .. } if path == level));
    let failed = events
        .recv_timeout(EVENT_DEADLINE)
        .expect("a read-all failure");
    assert!(matches!(failed, Event::AllValuesFailed(_)));
}

/// An answer to a write that tells nothing: whether the speaker took the value is unknown, so
/// the write failed and the value is read again.
#[test]
fn an_empty_answer_to_a_write_fails_it_and_reads_the_value_again() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    let last = last_initial_path(KH_120_II_PRODUCT);
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &last));

    simulator.inject(Fault::EmptyReply);
    let mute = path("audio/out/mute");
    handle.send(Command::Set {
        path: mute.clone(),
        value: json!(true),
    });
    let failed = events
        .recv_timeout(EVENT_DEADLINE)
        .expect("a write failure");
    assert!(matches!(failed, Event::WriteFailed { path, .. } if path == mute));
    let reread = events
        .recv_timeout(EVENT_DEADLINE)
        .expect("the value read again");
    assert_eq!(
        reread,
        Event::Value {
            path: mute,
            value: json!(true),
        }
    );
}

/// A change made just before the app closes or the speaker is removed: the worker is busy
/// reading when the write and the stop come, and still writes before it ends.
#[test]
fn a_write_just_before_the_stop_reaches_the_speaker() {
    // The KH 750 reads four meters in a row; a stop seen between two of them must not
    // swallow the write that came first.
    let simulator = Simulator::start(SimulatedModel::Kh750);
    let (handle, events) = start_worker(simulator.address(), None, short_timing());
    let last = last_initial_path(KH_750_PRODUCT);
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &last));
    // Each reply takes a while; once a meter round has begun, the worker is inside its first
    // read when both commands arrive.
    simulator.set_reply_delay(Duration::from_millis(100));
    let meter = path("m/in/level");
    let started = count_requests(&simulator, &meter);
    wait_for_requests(&simulator, &meter, started + 2, EVENT_DEADLINE);
    handle.send(Command::Set {
        path: path("audio/out/mute"),
        value: json!(true),
    });
    drop(handle);
    assert_eq!(simulator.value("audio/out/mute"), Some(json!(true)));
}

/// Unlike a stop, abandoning a worker (its speaker moved) drops the write still waiting.
#[test]
fn an_abandoned_worker_sends_no_waiting_write() {
    let simulator = Simulator::start(SimulatedModel::Kh750);
    let (handle, events) = start_worker(simulator.address(), None, short_timing());
    let last = last_initial_path(KH_750_PRODUCT);
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &last));
    simulator.set_reply_delay(Duration::from_millis(100));
    let meter = path("m/in/level");
    let started = count_requests(&simulator, &meter);
    wait_for_requests(&simulator, &meter, started + 2, EVENT_DEADLINE);
    handle.send(Command::Set {
        path: path("audio/out/mute"),
        value: json!(true),
    });
    handle.abandon();
    assert_eq!(simulator.value("audio/out/mute"), Some(json!(false)));
}

#[test]
fn connection_loss_during_set_reports_write_failed() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    let last = last_initial_path(KH_120_II_PRODUCT);
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &last));

    simulator.inject(Fault::CloseConnection);
    let mute = path("audio/out/mute");
    handle.send(Command::Set {
        path: mute.clone(),
        value: json!(true),
    });
    let failed = events
        .recv_timeout(EVENT_DEADLINE)
        .expect("a write failure");
    assert!(matches!(failed, Event::WriteFailed { path, .. } if path == mute));
    let lost = events.recv_timeout(EVENT_DEADLINE).expect("the outage");
    assert!(is_unreachable(&lost));
}

#[test]
fn serial_mismatch_is_reported() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (_handle, events) = start_worker(simulator.address(), Some("OTHER"), short_timing());

    let first = events.recv_timeout(EVENT_DEADLINE).expect("an event");
    assert_eq!(
        first,
        Event::SerialMismatch {
            expected: "OTHER".to_owned(),
            found: KH_120_II_SERIAL.to_owned(),
        }
    );
    let serial = path("device/identity/serial");
    wait_for_requests(&simulator, &serial, 2, EVENT_DEADLINE);
    match events.recv_timeout(QUIET_PERIOD) {
        Err(RecvTimeoutError::Timeout) => {}
        other => panic!("a mismatched speaker must stay silent, got {other:?}"),
    }
}

/// Another unit at the address: a write meant for the expected speaker must not reach it.
#[test]
fn a_write_never_reaches_a_speaker_of_another_serial() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), Some("OTHER"), short_timing());
    collect_until(&events, EVENT_DEADLINE, |event| {
        matches!(event, Event::SerialMismatch { .. })
    });
    let mute = path("audio/out/mute");
    handle.send(Command::Set {
        path: mute.clone(),
        value: json!(true),
    });
    // Two more identity reads: the worker kept trying and never wrote in between.
    let serial = path("device/identity/serial");
    let reads = count_requests(&simulator, &serial);
    wait_for_requests(&simulator, &serial, reads + 2, EVENT_DEADLINE);
    let written = simulator.requests().iter().any(|request| {
        request
            .pointer("/audio/out/mute")
            .is_some_and(|value| !value.is_null())
    });
    assert!(!written, "a write reached the other speaker");
    assert_eq!(simulator.value("audio/out/mute"), Some(json!(false)));
}

/// A speaker added by address alone: the serial it reported first is the one it must keep, so
/// another unit answering at that address later is not taken for it.
#[test]
fn another_serial_after_a_reconnect_is_a_mismatch() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (_handle, events) = start_worker(simulator.address(), None, short_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);
    simulator.set_value("device/identity/serial", json!("OTHER"));
    simulator.inject(Fault::CloseConnection);
    let seen = collect_until(&events, EVENT_DEADLINE, |event| {
        matches!(event, Event::SerialMismatch { .. } | Event::Connected(_))
    });
    assert_eq!(
        seen.last(),
        Some(&Event::SerialMismatch {
            expected: KH_120_II_SERIAL.to_owned(),
            found: "OTHER".to_owned(),
        })
    );
}

/// A container whose schema the speaker refuses is one refused line among the rest, as a
/// refused leaf is; the walk does not end on it.
#[test]
fn a_refused_container_schema_stays_in_its_own_report() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.refuse_schema("device/network");
    let mut client = Client::connect(simulator.address()).expect("simulator accepts");

    let reports = read_all(&mut client, &|| false).expect("the walk goes on");

    let refused = reports
        .iter()
        .find(|leaf| leaf.path == path("device/network"))
        .expect("the container reported");
    assert!(refused.value.is_err(), "{refused:?}");
    assert!(reports
        .iter()
        .any(|leaf| leaf.path == path("audio/out/level")));
}

/// A leaf whose limits the speaker refuses keeps its value in the report, without limits.
#[test]
fn a_refused_limits_query_leaves_the_value() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.refuse_limits("audio/out/level");
    let mut client = Client::connect(simulator.address()).expect("simulator accepts");
    let reports = read_all(&mut client, &|| false).expect("the walk goes on");
    let level = reports
        .iter()
        .find(|leaf| leaf.path == path("audio/out/level"))
        .expect("the level reported");
    assert_eq!((level.value.is_ok(), &level.limits), (true, &None));
}

#[test]
fn read_all_lists_every_leaf() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let mut client = Client::connect(simulator.address()).expect("simulator accepts");

    let reports = read_all(&mut client, &|| false).expect("the walk succeeds");

    assert_eq!(reports.len(), KH_120_II_LEAVES);
    let mut paths: Vec<String> = reports.iter().map(|leaf| leaf.path.to_string()).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), KH_120_II_LEAVES);
    assert!(paths.iter().all(|text| !text.starts_with("osc/")));
    let level = reports
        .iter()
        .find(|leaf| leaf.path == path("audio/out/level"))
        .expect("the level is a leaf");
    assert_eq!(
        level.value,
        Ok(simulator
            .value("audio/out/level")
            .expect("the sim has a level"))
    );
    assert_eq!(level.limits, Some(json!({"type": "Number"})));
}

#[test]
fn read_all_command_reports_all_values() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), None, short_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    handle.send(Command::ReadAll);
    let seen = collect_until(&events, EVENT_DEADLINE, |event| {
        matches!(event, Event::AllValues(_) | Event::AllValuesFailed(_))
    });
    let Some(Event::AllValues(reports)) = seen.last() else {
        panic!("expected all values, got {:?}", seen.last());
    };
    assert_eq!(reports.len(), KH_120_II_LEAVES);
}

/// Long enough per request that the KH 750 walk (about 260 requests) takes over a second.
const WALK_REPLY_DELAY: Duration = Duration::from_millis(5);

#[test]
fn set_during_read_all_is_written_before_the_walk_ends() {
    let simulator = Simulator::start(SimulatedModel::Kh750);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);
    simulator.set_reply_delay(WALK_REPLY_DELAY);

    handle.send(Command::ReadAll);
    wait_for_requests(&simulator, &path("audio/out/level"), 2, EVENT_DEADLINE);
    let level = path("audio/out/level");
    handle.send(Command::Set {
        path: level.clone(),
        value: json!(90.0),
    });
    let seen = collect_until(&events, RECOVERY_DEADLINE, |event| {
        matches!(event, Event::AllValues(_) | Event::AllValuesFailed(_))
    });
    let written = seen.iter().position(|event| {
        *event
            == Event::Written {
                path: level.clone(),
                value: json!(90.0),
            }
    });
    assert!(written.is_some(), "the set waited for the walk");
    assert!(matches!(seen.last(), Some(Event::AllValues(_))));
}

#[test]
fn meters_keep_running_during_read_all() {
    let simulator = Simulator::start(SimulatedModel::Kh750);
    let timing = Timing {
        meter: Duration::from_millis(20),
        ..quiet_timing()
    };
    let (handle, events) = start_worker(simulator.address(), None, timing);
    collect_until(&events, EVENT_DEADLINE, is_connected);
    simulator.set_reply_delay(WALK_REPLY_DELAY);

    handle.send(Command::ReadAll);
    let meter = path("m/in/level");
    let seen = collect_until(&events, RECOVERY_DEADLINE, |event| {
        matches!(event, Event::AllValues(_) | Event::AllValuesFailed(_))
    });
    let meter_values = seen
        .iter()
        .filter(|event| is_value_of(event, &meter))
        .count();
    assert!(
        meter_values >= 5,
        "only {meter_values} meter values during the walk"
    );
}

#[test]
fn connection_loss_during_read_all_is_answered() {
    let simulator = Simulator::start(SimulatedModel::Kh750);
    let timing = Timing {
        meter: Duration::from_millis(20),
        ..quiet_timing()
    };
    let (handle, events) = start_worker(simulator.address(), None, timing);
    collect_until(&events, EVENT_DEADLINE, is_connected);
    simulator.set_reply_delay(WALK_REPLY_DELAY);

    handle.send(Command::ReadAll);
    wait_for_requests(&simulator, &path("audio/out/level"), 2, EVENT_DEADLINE);
    simulator.inject(Fault::CloseConnection);
    let seen = collect_until(&events, EVENT_DEADLINE, |event| {
        matches!(event, Event::AllValues(_) | Event::AllValuesFailed(_))
    });
    assert!(matches!(seen.last(), Some(Event::AllValuesFailed(_))));
}

#[test]
fn polling_pauses_while_nobody_reads_the_events() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let timing = Timing {
        unread_events_limit: 30,
        ..short_timing()
    };
    let (_handle, events) = start_worker(simulator.address(), None, timing);
    let meter = path("m/in/level");
    wait_for_requests(&simulator, &meter, 1, EVENT_DEADLINE);

    thread::sleep(QUIET_PERIOD);
    let paused_at = count_requests(&simulator, &meter);
    thread::sleep(QUIET_PERIOD);
    assert_eq!(
        count_requests(&simulator, &meter),
        paused_at,
        "polling went on"
    );

    // Read on like the app does every frame: one drain only buys `unread_events_limit` more
    // events, and the paths that fell due during the pause take most of them.
    let end = Instant::now() + EVENT_DEADLINE;
    while count_requests(&simulator, &meter) < paused_at + 3 {
        assert!(Instant::now() < end, "polling did not resume");
        while events.try_recv().is_ok() {}
        thread::sleep(REQUEST_POLL_INTERVAL);
    }
}

/// A slow path that fell due while polling paused is read as soon as the events are read again,
/// not one slow interval later: the pause must not use up its turn.
#[test]
fn a_path_due_during_the_pause_is_read_when_it_ends() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let slow = Duration::from_secs(2);
    let timing = Timing {
        meter: Duration::from_millis(20),
        fast: LONG_INTERVAL,
        slow,
        unread_events_limit: 30,
        ..short_timing()
    };
    let (_handle, events) = start_worker(simulator.address(), None, timing);
    let name = path("device/name");
    wait_for_requests(&simulator, &name, 1, EVENT_DEADLINE);

    // Paused by the connect-time read's events, until well past the slow path's turn.
    thread::sleep(slow + Duration::from_secs(1));
    let read_at_connect = count_requests(&simulator, &name);
    let resumed = Instant::now();
    while count_requests(&simulator, &name) == read_at_connect {
        assert!(
            resumed.elapsed() < slow / 4,
            "the overdue name was not read after the pause"
        );
        while events.try_recv().is_ok() {}
        thread::sleep(REQUEST_POLL_INTERVAL);
    }
}

#[test]
fn response_time_is_reported_about_once_a_second() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_reply_delay(Duration::from_millis(30));
    let (_handle, events) = start_worker(simulator.address(), None, short_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    // Counted from the first report: the read at connect takes a varying while before it.
    let first = collect_until(&events, EVENT_DEADLINE, |event| {
        matches!(event, Event::ResponseTime(_))
    });
    let Some(Event::ResponseTime(first)) = first.last().cloned() else {
        panic!("no response time: {first:?}");
    };
    let end = Instant::now() + Duration::from_millis(2500);
    let mut times = vec![first];
    while let Some(remaining) = end.checked_duration_since(Instant::now()) {
        if let Ok(Event::ResponseTime(time)) = events.recv_timeout(remaining) {
            times.push(time);
        }
    }
    assert!((3..=4).contains(&times.len()), "{times:?}");
    assert!(
        times.iter().all(|time| *time >= Duration::from_millis(25)),
        "{times:?}"
    );
}

#[test]
fn drop_stops_the_thread() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), None, short_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    let started = Instant::now();
    drop(handle);
    assert!(started.elapsed() < STOP_DEADLINE);
    // The worker owned the only sender; a finished thread leaves the channel closed.
    let _: Vec<Event> = events.try_iter().collect();
    assert_eq!(
        events.recv_timeout(Duration::ZERO),
        Err(RecvTimeoutError::Disconnected)
    );
}

#[test]
fn drop_stops_the_thread_while_waiting_to_reconnect() {
    let listener = ClosingListener::start();
    let timing = Timing {
        reconnect: LONG_INTERVAL,
        ..short_timing()
    };
    let (handle, events) = start_worker(listener.address, None, timing);
    collect_until(&events, EVENT_DEADLINE, is_unreachable);

    let started = Instant::now();
    drop(handle);
    assert!(started.elapsed() < STOP_DEADLINE);
}

#[test]
fn drop_during_read_all_returns_promptly() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    let last = last_initial_path(KH_120_II_PRODUCT);
    collect_until(&events, EVENT_DEADLINE, |event| is_value_of(event, &last));

    simulator.set_reply_delay(SLOW_REPLY);
    handle.send(Command::ReadAll);
    wait_for_requests(&simulator, &path("osc/schema"), 1, EVENT_DEADLINE);

    let started = Instant::now();
    drop(handle);
    assert!(started.elapsed() < STOP_DEADLINE);
}

#[test]
fn drop_during_connect_read_returns_promptly() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_reply_delay(SLOW_REPLY);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    let started = Instant::now();
    drop(handle);
    assert!(started.elapsed() < STOP_DEADLINE);
}

/// Exactly at the depth limit the walk still reads the leaf; one level deeper ends it.
#[test]
fn a_schema_at_the_depth_limit_is_read() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let deepest = (1..=MAX_SCHEMA_DEPTH)
        .map(|level| format!("level{level}"))
        .collect::<Vec<_>>()
        .join("/");
    simulator.set_value(&deepest, json!(1));
    let mut client = Client::connect(simulator.address()).expect("simulator accepts");
    let reports = read_all(&mut client, &|| false).expect("the walk reaches the limit");
    assert!(reports.iter().any(|leaf| leaf.path == path(&deepest)));
}

#[test]
fn oversized_schema_fails_read_all_but_keeps_connection() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let deep = (0..=MAX_SCHEMA_DEPTH)
        .map(|level| format!("level{level}"))
        .collect::<Vec<_>>()
        .join("/");
    simulator.set_value(&deep, json!(1));
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    handle.send(Command::ReadAll);
    let seen = collect_until(&events, EVENT_DEADLINE, |event| {
        matches!(event, Event::AllValues(_) | Event::AllValuesFailed(_))
    });
    assert!(matches!(seen.last(), Some(Event::AllValuesFailed(_))));

    let mute = path("audio/out/mute");
    handle.send(Command::Set {
        path: mute.clone(),
        value: json!(true),
    });
    let seen = collect_until(&events, EVENT_DEADLINE, |event| {
        *event
            == Event::Written {
                path: mute.clone(),
                value: json!(true),
            }
    });
    assert!(!seen.iter().any(is_unreachable));
}

#[test]
fn too_many_schema_nodes_are_refused() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    for index in 0..=MAX_SCHEMA_NODES {
        simulator.set_value(&format!("wide/node{index}"), json!(index));
    }
    let mut client = Client::connect(simulator.address()).expect("simulator accepts");

    let outcome = read_all(&mut client, &|| false);

    assert!(matches!(outcome, Err(WalkError::Refused(_))));
    assert!(!client.is_closed());
}

#[test]
fn read_all_stops_when_asked() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    let mut client = Client::connect(simulator.address()).expect("simulator accepts");

    let outcome = read_all(&mut client, &|| true);

    assert_eq!(outcome, Err(WalkError::Stopped));
    assert!(simulator.requests().is_empty());
}

/// A click right after the strip shows its first values goes out between two of the
/// connect-time reads, not after all of them (about two seconds on a KH 750).
#[test]
fn a_command_during_the_connect_time_read_goes_out_before_its_end() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_reply_delay(SLOW_REPLY);
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    let mute = path("audio/out/mute");
    handle.send(Command::Set {
        path: mute.clone(),
        value: json!(true),
    });
    let written = Event::Written {
        path: mute,
        value: json!(true),
    };
    let seen = collect_until(&events, RECOVERY_DEADLINE, |event| *event == written);
    let read_before = seen
        .iter()
        .filter(|event| matches!(event, Event::Value { .. }))
        .count();
    assert!(
        read_before < KH_120_II_LEAVES / 2,
        "the write waited for {read_before} connect-time reads"
    );
}

#[test]
fn commands_queued_during_long_work_keep_their_order() {
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    simulator.set_reply_delay(Duration::from_millis(20));
    let (handle, events) = start_worker(simulator.address(), None, quiet_timing());
    collect_until(&events, EVENT_DEADLINE, is_connected);

    // Sent while the connect-time read is still running; they go out between its reads.
    let level = path("audio/out/level");
    for value in [80.0, 90.0] {
        handle.send(Command::Set {
            path: level.clone(),
            value: json!(value),
        });
    }
    let last_set = Event::Written {
        path: level.clone(),
        value: json!(90.0),
    };
    let seen = collect_until(&events, RECOVERY_DEADLINE, |event| *event == last_set);
    let first_set = Event::Written {
        path: level,
        value: json!(80.0),
    };
    assert!(seen.contains(&first_set), "the first set did not run first");
    assert_eq!(simulator.value("audio/out/level"), Some(json!(90.0)));
}

/// Long enough to inject a fault between seeing a request and the walk's next one.
const SLOW_WALK_REPLY: Duration = Duration::from_millis(50);

fn is_leaf_read(request: &Value) -> bool {
    request.pointer("/osc/schema").is_none() && request.pointer("/osc/limits").is_none()
}

fn is_limits_read(request: &Value) -> bool {
    request.pointer("/osc/limits").is_some()
}

/// The connection drops right after the walk asked for a leaf's value (its limits come next)
/// and right after it asked for a leaf's limits (the next value comes next): either way the
/// walk fails as lost instead of listing every later leaf as refused.
#[test]
fn a_connection_lost_while_reading_leaves_fails_the_walk() {
    for seen in [is_leaf_read as fn(&Value) -> bool, is_limits_read] {
        let simulator = Simulator::start(SimulatedModel::Kh120Ii);
        simulator.set_reply_delay(SLOW_WALK_REPLY);
        let mut client = Client::connect(simulator.address()).expect("simulator accepts");
        let walk = thread::spawn(move || read_all(&mut client, &|| false));
        let end = Instant::now() + EVENT_DEADLINE;
        while !simulator.requests().last().is_some_and(seen) {
            assert!(Instant::now() < end, "the walk never read a leaf");
            thread::sleep(Duration::from_millis(1));
        }
        simulator.inject(Fault::CloseConnection);
        let outcome = walk.join().unwrap();
        assert!(
            matches!(outcome, Err(WalkError::Connection(_))),
            "{outcome:?}"
        );
    }
}

/// Every node the walk visits below the root: the leaves and the containers above them.
fn visited_nodes(reports: &[neumann_control_core::schema_walk::LeafReport]) -> usize {
    let mut containers = std::collections::BTreeSet::new();
    for report in reports {
        let segments = report.path.segments();
        for depth in 1..segments.len() {
            containers.insert(segments[..depth].to_vec());
        }
    }
    reports.len() + containers.len()
}

#[test]
fn exactly_the_node_limit_is_still_read() {
    let plain = Simulator::start(SimulatedModel::Kh120Ii);
    let mut client = Client::connect(plain.address()).expect("simulator accepts");
    let base = visited_nodes(&read_all(&mut client, &|| false).unwrap());
    // One container `wide` plus its leaves fill the budget exactly.
    let leaves = MAX_SCHEMA_NODES - base - 1;
    let simulator = Simulator::start(SimulatedModel::Kh120Ii);
    for index in 0..leaves {
        simulator.set_value(&format!("wide/node{index}"), json!(index));
    }
    let mut client = Client::connect(simulator.address()).expect("simulator accepts");
    let reports = read_all(&mut client, &|| false).expect("the limit itself is allowed");
    assert_eq!(visited_nodes(&reports), MAX_SCHEMA_NODES);
}
