//! The controller against a fake BlueZ and BlueALSA on a private bus (`bus::TEST_BUS`; one test
//! runs the scenarios side by side, each in its own process). Each scenario is a field failure the
//! old stack mishandled: a stuck page (F65, #92), headphones switched off, a remote end, the owner's own disconnect, a codec the headphones refuse, a stream that never came,
//! a codec change that ends the link (#94), a car that pairs from its own side (#116); and the
//! owner's name for the player (Y2Reborn #217).
use super::*;
use crate::arbiter::Event;
use dbus::{
    arg::{PropMap, RefArg, Variant},
    blocking::Connection,
    channel::{Channel, MatchingReceiver, Sender},
    message::MatchRule,
    Message, Path as DbusPath,
};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use y2p_contract::radiod::{Ended, Link, Radio, Request, Service};

const ADAPTER: &str = "/org/bluez/hci0";
const OTHER: &str = "/org/bluez/hci0/dev_11_22_33_44_55_66";
const DEVICE: &str = "/org/bluez/hci0/dev_12_34_56_78_90_AB";
const ADDRESS: &str = "12:34:56:78:90:AB";
const OTHER_ADDRESS: &str = "12:34:56:78:90:CD";
const TRANSPORT: &str = "/org/bluez/hci0/dev_12_34_56_78_90_AB/sep1/fd0";
const PCM: &str = "/org/bluealsa/hci0/dev_12_34_56_78_90_AB/a2dpsrc/sink";

/// How the fake behaves.
#[derive(Default, Clone)]
struct Fake {
    powered: bool,
    connected: bool,
    connects: u32,
    selects: Vec<String>,
    codec: String,
    /// The first ConnectProfile answers InProgress (a page racing the headset, F65).
    in_progress_first: bool,
    /// Every ConnectProfile answers "Host is down" (headphones switched off).
    host_down: bool,
    /// The headphones offer AAC too, and refuse it when selected.
    refuse_aac: bool,
    /// BlueALSA shows no PCM for the connected headset.
    no_pcm: bool,
    /// The headphones connected by themselves: BlueZ (5.87) looks up no services for a known
    /// headset that connects to us, so ServicesResolved stays false (wake, owner's player).
    arrived: bool,
    /// This many GetCodecs calls list no codec (BlueZ has not asked the headset yet).
    late_codecs: u32,
    /// The headphones offer AAC too (and accept it).
    offers_aac: bool,
    /// The codec every connect negotiates (BlueZ picks BlueALSA's first endpoint, AAC); empty keeps
    /// the last one.
    negotiates: String,
    /// A change within this long of a connect ends the link with EIO: BlueZ still opens the stream
    /// and the change cancels that (#94).
    fragile_for: Duration,
    /// This many changes end the link whenever they come.
    breaks: u32,
    /// When the last connect was answered, and how long after it each change came.
    connected_at: Option<Instant>,
    select_after: Vec<Duration>,
    /// A change takes BlueALSA's stream away for this long (it is set up again for the new codec).
    select_gap: Duration,
    gap_until: Option<Instant>,
    /// The device is not paired yet (a car, #116); `paired`/`trusted` once BlueZ bonded/trusted it.
    stranger: bool,
    paired: bool,
    trusted: bool,
    /// The adapter's Discoverable and Pairable as last written.
    discoverable: bool,
    pairable: bool,
    /// Who registered the pairing agent, and the agent's answer to AuthorizeService.
    agent: Option<String>,
    authorized: Option<bool>,
    /// What the agent answered to the last PIN or passkey request: the PIN, or none when refused.
    pin_answer: Option<Option<String>>,
    /// The owner's name for the adapter (BlueZ's stored Alias); none: main.conf's Name.
    alias: Option<String>,
    /// A connected headset shows a transport with a Volume (absolute volume)...
    transport_volume: bool,
    /// ...and refuses to have it set, as BlueZ answers for a JBL Vibe 200TWS (Y2Reborn #244).
    refuse_volume: bool,
    /// Volume writes the fake got.
    volume_sets: u32,
    /// RemoveDevice and Pair calls the fake got.
    removes: u32,
    pairs: u32,
    /// CancelPairing calls the fake got.
    cancels: u32,
    /// This many Pair calls fail (a car that stopped waiting).
    pair_fails: u32,
    /// After those, a Pair stays unanswered (BlueZ waits for the owner and the other side)...
    pair_held: bool,
    /// ...and while a pairing is under way (set from the start: one the car began) another Pair
    /// answers InProgress.
    pairing: bool,
    /// ConnectProfile stays unanswered until the adapter goes off (a held Pair does too).
    connect_held: bool,
    /// A car never searched for, by its class of device. BlueZ knows no audio service of it (its
    /// own lookup found the car not answering) until a connect over its link asks again; only the
    /// Hands-Free the car itself opened is listed. 0: an ordinary device.
    new_car: u32,
    looked_up: bool,
    /// The class of a device that is neither headphones nor `new_car` (a phone); 0: none.
    class: u32,
    /// The list of devices does not say the class yet; only asking the device does.
    class_unlisted: bool,
    /// A search heard the car list its audio sink: BlueZ shows it before any lookup.
    heard: bool,
    disconnects: u32,
    power_offs: u32,
    /// BlueZ also lists other headphones, saved and switched off.
    other_saved: bool,
    /// The saved audio device to reconnect is one BlueZ does not list.
    preferred_elsewhere: bool,
    /// Disconnect is answered and the link stays up (BlueZ takes a moment to end it).
    slow_disconnect: bool,
}

/// main.conf's `Name`.
const SYSTEM_NAME: &str = "Y2Linux";

impl Fake {
    fn alias(&self) -> String {
        self.alias.clone().unwrap_or_else(|| SYSTEM_NAME.into())
    }

    /// The device's class: headphones (Audio/Video) unless a scenario says otherwise.
    fn class_of_device(&self) -> u32 {
        let said = [self.new_car, self.class].into_iter().find(|c| *c != 0);
        said.unwrap_or(0x0024_0404)
    }
}

fn variant<T: RefArg + 'static>(value: T) -> Variant<Box<dyn RefArg>> {
    Variant(Box::new(value))
}

type Objects = HashMap<DbusPath<'static>, HashMap<String, PropMap>>;

fn bluez_objects(fake: &Fake) -> Objects {
    let mut adapter = PropMap::new();
    adapter.insert("Powered".into(), variant(fake.powered));
    adapter.insert("Discovering".into(), variant(false));
    adapter.insert("Alias".into(), variant(fake.alias()));
    let mut device = PropMap::new();
    device.insert("Address".into(), variant(ADDRESS.to_string()));
    device.insert("Alias".into(), variant("Buds".to_string()));
    let paired = !fake.stranger || fake.paired;
    device.insert("Paired".into(), variant(paired));
    device.insert("Bonded".into(), variant(paired));
    device.insert("Trusted".into(), variant(!fake.stranger || fake.trusted));
    device.insert("Blocked".into(), variant(false));
    device.insert("Connected".into(), variant(fake.connected));
    device.insert(
        "ServicesResolved".into(),
        variant(fake.connected && !fake.arrived),
    );
    let service = match fake.new_car != 0 && !fake.looked_up && !fake.heard {
        true => "0000111e-0000-1000-8000-00805f9b34fb",
        false => super::world::SINK,
    };
    device.insert("UUIDs".into(), variant(vec![service.to_string()]));
    if !fake.class_unlisted {
        device.insert("Class".into(), variant(fake.class_of_device()));
    }
    let mut objects = Objects::new();
    if fake.other_saved {
        let mut other = PropMap::new();
        other.insert("Address".into(), variant(OTHER_ADDRESS.to_string()));
        other.insert("Alias".into(), variant("Cans".to_string()));
        for flag in ["Paired", "Bonded", "Trusted"] {
            other.insert(flag.into(), variant(true));
        }
        for flag in ["Blocked", "Connected"] {
            other.insert(flag.into(), variant(false));
        }
        let uuids = vec![super::world::SINK.to_string()];
        other.insert("UUIDs".into(), variant(uuids));
        objects.insert(
            DbusPath::from(OTHER),
            HashMap::from([("org.bluez.Device1".to_string(), other)]),
        );
    }
    objects.insert(
        DbusPath::from(ADAPTER),
        HashMap::from([("org.bluez.Adapter1".to_string(), adapter)]),
    );
    objects.insert(
        DbusPath::from(DEVICE),
        HashMap::from([("org.bluez.Device1".to_string(), device)]),
    );
    if fake.connected && fake.transport_volume {
        let mut transport = PropMap::new();
        transport.insert("Device".into(), variant(DbusPath::from(DEVICE)));
        transport.insert("Volume".into(), variant(127u16));
        transport.insert("State".into(), variant("idle".to_string()));
        objects.insert(
            DbusPath::from(TRANSPORT),
            HashMap::from([("org.bluez.MediaTransport1".to_string(), transport)]),
        );
    }
    objects
}

fn bluealsa_objects(fake: &Fake) -> Objects {
    let mut objects = Objects::new();
    let gap = fake.gap_until.is_some_and(|at| Instant::now() < at);
    let unheard = fake.new_car != 0 && !fake.looked_up;
    if fake.connected && !fake.no_pcm && !gap && !unheard {
        let mut pcm = PropMap::new();
        pcm.insert("Device".into(), variant(DbusPath::from(DEVICE)));
        pcm.insert("Transport".into(), variant("A2DP-source".to_string()));
        pcm.insert("Mode".into(), variant("sink".to_string()));
        pcm.insert("Codec".into(), variant(fake.codec.clone()));
        pcm.insert("Format".into(), variant(0x8210u16));
        pcm.insert("Rate".into(), variant(44_100u32));
        pcm.insert("Channels".into(), variant(2u8));
        pcm.insert("Running".into(), variant(false));
        pcm.insert("Sequence".into(), variant(fake.connects));
        objects.insert(
            DbusPath::from(PCM),
            HashMap::from([("org.bluealsa.PCM1".to_string(), pcm)]),
        );
    }
    objects
}

/// BlueALSA adds or removes a PCM object (a codec change replaces the stream).
fn pcm_event(added: bool) -> Message {
    let member = if added {
        "InterfacesAdded"
    } else {
        "InterfacesRemoved"
    };
    Message::new_signal(
        "/org/bluealsa",
        "org.freedesktop.DBus.ObjectManager",
        member,
    )
    .expect("signal")
    .append1(DbusPath::from(PCM))
}

fn changed(path: &str, interface: &str) -> Message {
    Message::new_signal(path, "org.freedesktop.DBus.Properties", "PropertiesChanged")
        .expect("signal")
        .append3(
            interface,
            PropMap::new(),
            vec!["Powered".to_string(), "Connected".into()],
        )
}

fn codecs(fake: &Fake) -> HashMap<String, PropMap> {
    let stereo = || {
        let mut p = PropMap::new();
        p.insert("Channels".into(), variant(vec![1u8, 2u8]));
        p.insert("Rates".into(), variant(vec![44_100u32, 48_000u32]));
        p
    };
    let mut all = HashMap::from([("SBC".to_string(), stereo())]);
    if fake.refuse_aac || fake.offers_aac {
        all.insert("AAC".into(), stereo());
    }
    all
}

/// Answer one method call as BlueZ or BlueALSA would.
fn answer(fake: &Mutex<Fake>, message: &Message, connection: &Connection) -> Message {
    let member = message.member().map(|m| m.to_string()).unwrap_or_default();
    let path = message.path().map(|p| p.to_string()).unwrap_or_default();
    let mut fake = fake.lock().expect("fake");
    match member.as_str() {
        "GetManagedObjects" if path == "/" => message.return_with_args((bluez_objects(&fake),)),
        "GetManagedObjects" => message.return_with_args((bluealsa_objects(&fake),)),
        "Set" => {
            let (_, name, value): (String, String, Variant<Box<dyn RefArg>>) =
                message.read3().expect("Set arguments");
            let on = value.0.as_u64().unwrap_or(0) != 0;
            match name.as_str() {
                "Powered" => {
                    fake.powered = on;
                    if !on {
                        fake.power_offs += 1;
                        fake.connected = false;
                    }
                    let _ = connection.send(changed(ADAPTER, "org.bluez.Adapter1"));
                }
                "Discoverable" => fake.discoverable = on,
                "Pairable" => fake.pairable = on,
                "Trusted" => fake.trusted = on,
                "Volume" => {
                    fake.volume_sets += 1;
                    if fake.refuse_volume {
                        return message.error(
                            &"org.bluez.Error.Failed".into(),
                            &std::ffi::CString::new("Internal error Operation not supported (-95)")
                                .expect("message"),
                        );
                    }
                }
                "Alias" => {
                    // BlueZ: an empty Alias goes back to the system name.
                    let alias = value.0.as_str().unwrap_or_default().to_owned();
                    fake.alias = (!alias.is_empty()).then_some(alias);
                    let _ = connection.send(changed(ADAPTER, "org.bluez.Adapter1"));
                }
                _ => {}
            }
            message.method_return()
        }
        "Get" if path.starts_with("/org/bluez") => {
            let (_, name): (String, String) = message.read2().expect("Get arguments");
            match name.as_str() {
                "PairableTimeout" => message.return_with_args((variant(0u32),)),
                "Pairable" => message.return_with_args((variant(fake.pairable),)),
                "Alias" => message.return_with_args((variant(fake.alias()),)),
                "Class" => message.return_with_args((variant(fake.class_of_device()),)),
                _ => message.return_with_args((variant(!fake.stranger || fake.paired),)),
            }
        }
        "RegisterAgent" => {
            fake.agent = message.sender().map(|s| s.to_string());
            message.method_return()
        }
        "ConnectProfile" => {
            fake.connects += 1;
            if fake.in_progress_first && fake.connects == 1 {
                return message.error(&"org.bluez.Error.InProgress".into(), c"In Progress");
            }
            if fake.host_down {
                return message.error(&"org.bluez.Error.Failed".into(), c"Host is down");
            }
            fake.looked_up |= fake.connected;
            fake.connected = true;
            fake.arrived = false;
            fake.connected_at = Some(Instant::now());
            if !fake.negotiates.is_empty() {
                fake.codec = fake.negotiates.clone();
            }
            let _ = connection.send(changed(DEVICE, "org.bluez.Device1"));
            message.method_return()
        }
        "RemoveDevice" => {
            // The device shows up again unpaired (as when a scan finds it after the removal).
            fake.removes += 1;
            fake.stranger = true;
            fake.paired = false;
            fake.trusted = false;
            fake.connected = false;
            let _ = connection.send(changed(DEVICE, "org.bluez.Device1"));
            message.method_return()
        }
        "CancelPairing" => {
            fake.cancels += 1;
            fake.pairing = false;
            message.method_return()
        }
        "Pair" => {
            fake.pairs += 1;
            if fake.pair_fails > 0 {
                fake.pair_fails -= 1;
                message.error(
                    &"org.bluez.Error.AuthenticationFailed".into(),
                    c"Authentication Failed",
                )
            } else if fake.pairing {
                message.error(&"org.bluez.Error.InProgress".into(), c"In Progress")
            } else if fake.stranger {
                fake.paired = true;
                let _ = connection.send(changed(DEVICE, "org.bluez.Device1"));
                message.method_return()
            } else {
                message.error(&"org.bluez.Error.AlreadyExists".into(), c"Already Exists")
            }
        }
        "Disconnect" => {
            fake.disconnects += 1;
            fake.connected = fake.slow_disconnect;
            let _ = connection.send(changed(DEVICE, "org.bluez.Device1"));
            message.method_return()
        }
        "Get" => {
            let mut runtime = vec!["A2DP-source:SBC".to_string()];
            if fake.refuse_aac || fake.offers_aac {
                runtime.push("A2DP-source:AAC".into());
            }
            message.return_with_args((variant(runtime),))
        }
        "GetCodecs" if fake.late_codecs > 0 => {
            fake.late_codecs -= 1;
            message.return_with_args((HashMap::<String, PropMap>::new(),))
        }
        "GetCodecs" => message.return_with_args((codecs(&fake),)),
        "SelectCodec" => {
            let codec: String = message.read1().expect("codec");
            fake.selects.push(codec.clone());
            let after = fake.connected_at.map_or(Duration::MAX, |at| at.elapsed());
            fake.select_after.push(after);
            if fake.breaks > 0 || after < fake.fragile_for {
                fake.breaks = fake.breaks.saturating_sub(1);
                fake.connected = false;
                let _ = connection.send(
                    Message::new_signal(DEVICE, "org.bluez.Device1", "Disconnected")
                        .expect("signal")
                        .append2("org.bluez.Reason.Remote", "Connection terminated"),
                );
                let _ = connection.send(changed(DEVICE, "org.bluez.Device1"));
                return message.error(
                    &"org.freedesktop.DBus.Error.Failed".into(),
                    c"Input/output error",
                );
            }
            if codec == "AAC" && fake.refuse_aac {
                return message.error(
                    &"org.freedesktop.DBus.Error.NotSupported".into(),
                    c"Not supported",
                );
            }
            fake.codec = codec;
            if !fake.select_gap.is_zero() {
                fake.gap_until = Some(Instant::now() + fake.select_gap);
                let _ = connection.send(pcm_event(false));
            }
            message.method_return()
        }
        _ => message.method_return(),
    }
}

/// What a scenario can make the fake do on its own.
enum Control {
    /// The headphones end the link with this BlueZ reason.
    Drop(&'static str),
    /// The headphones connect by themselves.
    Arrive,
    /// A car pairs from its side: BlueZ asks the agent to confirm its number.
    Pair,
    /// BlueZ bonded the car.
    Bond,
    /// BlueALSA shows the audio stream of a device connected without one so far.
    Stream,
    /// The car opens its audio: BlueZ asks the agent (from another thread, as BlueZ waits).
    Authorize(String),
    /// An older car asks for a PIN (`RequestPinCode`) or the owner's typing of its digits
    /// (`RequestPasskey`): from another thread, as BlueZ waits.
    AskCode(String, &'static str),
    /// Another device pairs from its side while the car's pairing is under way.
    OtherPair,
    /// BlueZ answers the held `Pair`: true with success.
    Finish(bool),
}

fn act(fake: &Arc<Mutex<Fake>>, control: Control, connection: &Connection) {
    let agent = || {
        fake.lock()
            .expect("fake")
            .agent
            .clone()
            .expect("agent registered")
    };
    match control {
        Control::Pair => {
            let question = Message::new_method_call(
                agent(),
                super::agent::PATH,
                "org.bluez.Agent1",
                "RequestConfirmation",
            )
            .expect("call")
            .append2(DbusPath::from(DEVICE), 123_456u32);
            let _ = connection.send(question);
            return;
        }
        Control::Bond => fake.lock().expect("fake").paired = true,
        Control::Stream => {
            fake.lock().expect("fake").no_pcm = false;
            let _ = connection.send(pcm_event(true));
            return;
        }
        Control::Finish(_) => return,
        Control::OtherPair => {
            let question = Message::new_method_call(
                agent(),
                super::agent::PATH,
                "org.bluez.Agent1",
                "RequestConfirmation",
            )
            .expect("call")
            .append2(DbusPath::from(OTHER), 654_321u32);
            let _ = connection.send(question);
            return;
        }
        Control::Authorize(bus) => {
            let (fake, agent) = (fake.clone(), agent());
            std::thread::spawn(move || {
                let mut channel = Channel::open_private(&bus).expect("bus");
                channel.register().expect("register");
                let asking = Connection::from(channel);
                let answer: Result<(), dbus::Error> = asking
                    .with_proxy(agent, super::agent::PATH, Duration::from_secs(3))
                    .method_call(
                        "org.bluez.Agent1",
                        "AuthorizeService",
                        (DbusPath::from(DEVICE), super::world::SINK),
                    );
                fake.lock().expect("fake").authorized = Some(answer.is_ok());
            });
            return;
        }
        Control::AskCode(bus, member) => {
            let (fake, agent) = (fake.clone(), agent());
            std::thread::spawn(move || {
                let mut channel = Channel::open_private(&bus).expect("bus");
                channel.register().expect("register");
                let asking = Connection::from(channel);
                let proxy = asking.with_proxy(agent, super::agent::PATH, Duration::from_secs(3));
                let device = (DbusPath::from(DEVICE),);
                let answer: Result<(String,), dbus::Error> = if member == "RequestPinCode" {
                    proxy.method_call("org.bluez.Agent1", member, device)
                } else if member == "RequestConfirmation" {
                    let number = (DbusPath::from(DEVICE), 123_456u32);
                    proxy
                        .method_call::<(), _, _, _>("org.bluez.Agent1", member, number)
                        .map(|()| ("yes".to_string(),))
                } else {
                    proxy
                        .method_call::<(u32,), _, _, _>("org.bluez.Agent1", member, device)
                        .map(|(n,)| (n.to_string(),))
                };
                fake.lock().expect("fake").pin_answer = Some(answer.ok().map(|(pin,)| pin));
            });
            return;
        }
        Control::Drop(reason) => {
            fake.lock().expect("fake").connected = false;
            let signal = Message::new_signal(DEVICE, "org.bluez.Device1", "Disconnected")
                .expect("signal")
                .append2(reason, "Connection terminated");
            let _ = connection.send(signal);
        }
        Control::Arrive => {
            let mut fake = fake.lock().expect("fake");
            fake.connected = true;
            fake.arrived = true;
        }
    }
    let _ = connection.send(changed(DEVICE, "org.bluez.Device1"));
}

struct Bus {
    daemon: Child,
    address: String,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn private_bus() -> Option<Bus> {
    let mut daemon = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut address = String::new();
    BufReader::new(daemon.stdout.take()?)
        .read_line(&mut address)
        .ok()?;
    Some(Bus {
        daemon,
        address: address.trim().to_owned(),
    })
}

/// One scenario's world: a bus, the fake on it, the controller, its fixture root.
struct Harness {
    _bus: Bus,
    fake: Arc<Mutex<Fake>>,
    stop: Arc<AtomicBool>,
    control: mpsc::Sender<Control>,
    server: Option<std::thread::JoinHandle<()>>,
    events: mpsc::Receiver<Event>,
    handle: Handle,
    dir: std::path::PathBuf,
    started: Instant,
}

impl Harness {
    fn start(name: &str, fake: Fake) -> Option<Harness> {
        Harness::choosing(name, fake, "Auto")
    }

    /// The owner chose this codec before the player started.
    fn choosing(name: &str, fake: Fake, preference: &str) -> Option<Harness> {
        let bus = private_bus()?;
        if let Ok(mut test_bus) = super::bus::TEST_BUS.lock() {
            *test_bus = Some(bus.address.clone());
        }
        let fake = Arc::new(Mutex::new(Fake {
            codec: if fake.codec.is_empty() {
                "SBC".into()
            } else {
                fake.codec.clone()
            },
            ..fake
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (control, controls) = mpsc::channel();
        let (ready, served) = mpsc::channel();
        let server = {
            let (address, fake, stop) = (bus.address.clone(), fake.clone(), stop.clone());
            std::thread::spawn(move || serve(address, fake, stop, ready, controls))
        };
        served.recv_timeout(Duration::from_secs(5)).ok()?;
        let elsewhere = fake.lock().expect("fake").preferred_elsewhere;
        let preferred = match elsewhere {
            true => "00:00:00:00:00:01",
            false => ADDRESS,
        };
        let dir = std::env::temp_dir().join(format!("y2-radiod-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/bluetooth")).ok()?;
        std::fs::create_dir_all(dir.join("etc/y2linux")).ok()?;
        std::fs::write(dir.join("data/bluetooth/enabled"), "1\n").ok()?;
        std::fs::write(dir.join("data/bluetooth/preferred-audio"), preferred).ok()?;
        std::fs::write(
            dir.join("data/bluetooth/radiod.json"),
            format!(r#"{{"schema":1,"preference":"{preference}","manual":[]}}"#),
        )
        .ok()?;
        let approved =
            r#"{"compiled_locally":true,"distribution_approved":true,"platform_qualified":true}"#;
        std::fs::write(
            dir.join("etc/y2linux/bluetooth-codecs.json"),
            format!(r#"{{"schema":1,"codecs":{{"SBC":{approved},"AAC":{approved}}}}}"#),
        )
        .ok()?;
        let root = Root::new(&dir);
        let (sender, events) = mpsc::channel();
        let journal = crate::journal::Journal::new(&root);
        let handle = spawn(&root, journal, sender, Desired::load(&root)).ok()?;
        Some(Harness {
            _bus: bus,
            fake,
            stop,
            control,
            server: Some(server),
            events,
            handle,
            dir,
            started: Instant::now(),
        })
    }

    /// The first published state that satisfies `wanted`, within `within`.
    fn until(&self, within: Duration, wanted: impl Fn(&Bluetooth) -> bool) -> Option<Bluetooth> {
        let end = Instant::now() + within;
        while Instant::now() < end {
            match self
                .events
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Ok(Event::Bluetooth(state)) if wanted(&state) => return Some(*state),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }

    fn link(&self, within: Duration, link: Link) -> Option<Bluetooth> {
        self.until(within, |s| s.devices.iter().any(|d| d.link == link))
    }

    /// Ask the controller and read its answer.
    fn ask(&self, request: Request) -> String {
        let (client, peer) = std::os::unix::net::UnixStream::pair().expect("pair");
        self.handle
            .send(request, crate::server::Client::for_tests(client));
        let mut answer = String::new();
        peer.set_read_timeout(Some(Duration::from_secs(16)))
            .expect("timeout");
        let _ = BufReader::new(peer).read_line(&mut answer);
        answer
    }

    fn fake(&self) -> Fake {
        self.fake.lock().expect("fake").clone()
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The calls the fake leaves open, as BlueZ does while it works on them: true when `message` is
/// one (its failure is kept in `held`, sent when the adapter goes off).
fn keeps(
    fake: &Mutex<Fake>,
    message: &Message,
    held: &Mutex<Vec<Message>>,
    successes: &Mutex<Vec<Message>>,
) -> bool {
    let member = message.member().map(|m| m.to_string()).unwrap_or_default();
    let mut fake = fake.lock().expect("fake");
    match member.as_str() {
        "Pair" if fake.pair_held && fake.pair_fails == 0 && !fake.pairing => {
            fake.pairs += 1;
            fake.pairing = true;
            // Its failure, ready to send.
            let error = message.error(
                &"org.bluez.Error.AuthenticationFailed".into(),
                c"Authentication Failed",
            );
            held.lock().expect("held").push(error);
            successes
                .lock()
                .expect("held")
                .push(message.method_return());
            true
        }
        "ConnectProfile" if fake.connect_held => {
            fake.connects += 1;
            // Its failure, ready to send.
            let error = message.error(&"org.bluez.Error.Failed".into(), c"br-connection-unknown");
            held.lock().expect("held").push(error);
            true
        }
        _ => false,
    }
}

/// Serve BlueZ and BlueALSA on the bus until `stop`.
fn serve(
    address: String,
    fake: Arc<Mutex<Fake>>,
    stop: Arc<AtomicBool>,
    ready: mpsc::Sender<()>,
    controls: mpsc::Receiver<Control>,
) {
    let mut channel = Channel::open_private(&address).expect("bus");
    channel.register().expect("register");
    let connection = Connection::from(channel);
    for name in ["org.bluez", "org.bluealsa"] {
        connection
            .request_name(name, false, true, false)
            .expect("name");
    }
    let answering = fake.clone();
    let held = Arc::new(Mutex::new(Vec::new()));
    let holding = held.clone();
    let successes = Arc::new(Mutex::new(Vec::new()));
    let succeeding = successes.clone();
    connection.start_receive(
        MatchRule::new_method_call(),
        Box::new(move |message, connection| {
            if !keeps(&answering, &message, &holding, &succeeding) {
                let reply = answer(&answering, &message, connection);
                let _ = connection.send(reply);
            }
            true
        }),
    );
    let _ = ready.send(());
    while !stop.load(Ordering::Acquire) {
        let _ = connection.process(Duration::from_millis(50));
        while let Ok(control) = controls.try_recv() {
            if let Control::Finish(success) = control {
                let kept = if success { &successes } else { &held };
                for reply in kept.lock().expect("held").drain(..) {
                    let _ = connection.send(reply);
                }
            }
            act(&fake, control, &connection);
        }
        // The stream is back after a change: BlueALSA announces it.
        let mut state = fake.lock().expect("fake");
        // BlueZ fails what it still works on when the adapter goes off.
        if !state.powered {
            for error in held.lock().expect("held").drain(..) {
                let _ = connection.send(error);
            }
        }
        if state.gap_until.is_some_and(|at| Instant::now() >= at) {
            state.gap_until = None;
            let _ = connection.send(pcm_event(true));
        }
    }
}

/// This process's user + system CPU time in clock ticks (/proc/self/stat fields 14 and 15).
fn cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").expect("stat");
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .map(|(_, rest)| rest.split_whitespace().collect())
        .unwrap_or_default();
    let tick = |index: usize| {
        fields
            .get(index)
            .and_then(|f| f.parse::<u64>().ok())
            .unwrap_or(0)
    };
    tick(11) + tick(12)
}

const LONG: Duration = Duration::from_secs(40);

/// F65/#92: power on, the adoption window, a page meeting InProgress is cancelled and retried, the
/// stream becomes Ready, the controller then idles, and a sleep takes the adapter down.
fn power_on_adoption_in_progress_and_sleep() {
    let Some(h) = Harness::start(
        "inprogress",
        Fake {
            in_progress_first: true,
            ..Fake::default()
        },
    ) else {
        return;
    };
    let ready = h.link(LONG, Link::Ready).expect("headset ready");
    assert!(ready.powered && ready.bluealsa);
    assert!(
        h.started.elapsed() >= links::ADOPTION,
        "no page before adoption"
    );
    assert!(h.fake().connects >= 2, "InProgress was retried");
    assert!(ready.pcms[0].generation > 0);
    let before = cpu_ticks();
    std::thread::sleep(Duration::from_secs(2));
    let spent = cpu_ticks() - before;
    assert!(spent < 20, "{spent} ticks of CPU in 2 s while idle");
    let answer = h.ask(Request::Quiesce {
        radio: Radio::Bluetooth,
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    h.until(Duration::from_secs(5), |s| {
        s.service == Service::Quiesced && !s.powered
    })
    .expect("down");
}

/// Headphones switched off: three tries, then parked (no paging forever); when they come on and
/// connect by themselves they are Ready without a tap, and stay connected although BlueZ never
/// resolves their services (9.3.5 wake: cancelled as half connected after 8 s); their codecs, known
/// only after the stream, are waited for (9.3.6: nothing mutually usable).
fn switched_off_parks_then_returns_by_itself() {
    let Some(h) = Harness::start(
        "off",
        Fake {
            host_down: true,
            late_codecs: 2,
            ..Fake::default()
        },
    ) else {
        return;
    };
    h.link(LONG, Link::Parked).expect("parked");
    let tries = h.fake().connects;
    assert_eq!(tries, 3, "three tries for a power-on");
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(h.fake().connects, tries, "no paging while parked");
    let _ = h.control.send(Control::Arrive);
    let back = h
        .link(Duration::from_secs(10), Link::Ready)
        .expect("back by itself");
    let codec = back.codec.expect("codec decision");
    assert!(codec.eligibility["SBC"].mutually_usable, "{codec:?}");
    assert_eq!(codec.state, "Settled");
    std::thread::sleep(links::HALF_CONNECTED + Duration::from_secs(1));
    let after = h.fake();
    assert!(
        after.connected,
        "a stream without resolved services was cancelled"
    );
    assert_eq!(after.connects, tries, "no page for a headset that is back");
}

/// A remote end gets one look; the owner's own disconnect gets none and says so.
fn remote_end_one_look_and_owners_disconnect_none() {
    let Some(h) = Harness::start("remote", Fake::default()) else {
        return;
    };
    h.link(LONG, Link::Ready).expect("ready");
    let tries = h.fake().connects;
    let _ = h.control.send(Control::Drop("org.bluez.Reason.Remote"));
    let ended = h
        .until(Duration::from_secs(5), |s| {
            s.devices.iter().any(|d| d.ended == Some(Ended::Remote))
        })
        .expect("remote end seen");
    assert!(!ended.devices[0].connected);
    h.link(Duration::from_secs(10), Link::Ready)
        .expect("one look reconnected");
    assert_eq!(h.fake().connects, tries + 1);
    let answer = h.ask(Request::Disconnect {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    h.until(Duration::from_secs(5), |s| {
        s.devices.iter().any(|d| d.ended == Some(Ended::User))
    })
    .expect("owner's end");
    let tries = h.fake().connects;
    std::thread::sleep(Duration::from_secs(6));
    assert_eq!(
        h.fake().connects,
        tries,
        "no reconnect after the owner's disconnect"
    );
}

/// AAC chosen, the headphones refuse it: SBC stays, the stream is Ready, nothing blocks playback.
fn refused_codec_falls_back_and_stays_playable() {
    let Some(h) = Harness::choosing(
        "codec",
        Fake {
            refuse_aac: true,
            ..Fake::default()
        },
        "AAC",
    ) else {
        return;
    };
    let ready = h.link(LONG, Link::Ready).expect("ready");
    assert_eq!(h.fake().selects, ["AAC"], "AAC tried once");
    assert_eq!(ready.pcms[0].codec.as_deref(), Some("SBC"));
    let history =
        std::fs::read_to_string(h.dir.join("data/bluetooth/codec-history.json")).expect("history");
    assert!(history.contains("\"AAC\":1"), "{history}");
}

/// #94: SBC chosen, the headphones connect with AAC. The change waits until the link is set up
/// (sent at once it ends the link, and the reconnect met it again ≈40 times); Auto changes nothing.
fn codec_change_waits_for_the_link() {
    let aac = || Fake {
        offers_aac: true,
        negotiates: "AAC".into(),
        fragile_for: Duration::from_secs(2),
        ..Fake::default()
    };
    let Some(h) = Harness::choosing("switch", aac(), "SBC") else {
        return;
    };
    let ready = h.link(LONG, Link::Ready).expect("ready");
    let fake = h.fake();
    assert_eq!(fake.selects, ["SBC"], "one change");
    assert!(
        fake.select_after[0] >= settle::SWITCH_QUIET,
        "{:?}",
        fake.select_after
    );
    assert!(fake.connected && ready.devices[0].connected);
    drop(h);
    let Some(h) = Harness::start("auto", aac()) else {
        return;
    };
    let ready = h.link(LONG, Link::Ready).expect("ready");
    assert!(
        h.fake().selects.is_empty(),
        "Auto keeps the AAC it connected with"
    );
    assert_eq!(ready.pcms[0].codec.as_deref(), Some("AAC"));
}

/// A headset whose link every change ends: one change, then it keeps AAC through the reconnect
/// instead of dropping again and again (#94).
fn a_change_that_ends_the_link_is_not_repeated() {
    let Some(h) = Harness::choosing(
        "breaks",
        Fake {
            offers_aac: true,
            negotiates: "AAC".into(),
            breaks: u32::MAX,
            ..Fake::default()
        },
        "SBC",
    ) else {
        return;
    };
    h.until(LONG, |s| {
        s.devices.iter().any(|d| d.ended == Some(Ended::Remote))
    })
    .expect("the change ended the link");
    let back = h
        .until(Duration::from_secs(15), |s| {
            s.devices.iter().any(|d| d.link == Link::Ready) && !s.pcms.is_empty()
        })
        .expect("back and ready");
    assert_eq!(back.pcms[0].codec.as_deref(), Some("AAC"));
    std::thread::sleep(settle::SWITCH_QUIET + Duration::from_secs(2));
    let fake = h.fake();
    assert_eq!(fake.selects, ["SBC"], "not asked again");
    assert!(fake.connected, "the link stays");
}

/// AirPods that connected by themselves (services never resolved) get another codec from the owner:
/// the stream is briefly gone while it changes, and the link stays (it was cancelled at once as
/// half connected, owner's player 2026-11-04 10:49:30).
fn a_codec_change_keeps_a_headset_that_came_by_itself() {
    let Some(h) = Harness::start(
        "gap",
        Fake {
            host_down: true,
            offers_aac: true,
            select_gap: Duration::from_secs(2),
            ..Fake::default()
        },
    ) else {
        return;
    };
    h.link(LONG, Link::Parked).expect("parked");
    let _ = h.control.send(Control::Arrive);
    h.link(Duration::from_secs(10), Link::Ready)
        .expect("back by itself");
    std::thread::sleep(links::HALF_CONNECTED + Duration::from_secs(1));
    let answer = h.ask(Request::CodecPreference {
        preference: "AAC".into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let changed = h
        .until(Duration::from_secs(10), |s| {
            s.pcms.first().and_then(|p| p.codec.as_deref()) == Some("AAC")
        })
        .expect("changed to AAC");
    assert!(changed.devices[0].connected);
    std::thread::sleep(Duration::from_secs(3));
    let fake = h.fake();
    assert!(fake.connected, "the link was cancelled during the change");
    assert_eq!(fake.selects, ["AAC"]);
}

/// Connected and resolved, but BlueALSA shows no stream: A2DP is asked for, then BlueALSA restarts.
fn missing_stream_asks_a2dp_then_restarts_bluealsa() {
    let Some(h) = Harness::start(
        "nopcm",
        Fake {
            no_pcm: true,
            ..Fake::default()
        },
    ) else {
        return;
    };
    h.link(LONG, Link::Settling).expect("settling");
    let recovered = h
        .until(LONG, |s| s.recovery.as_deref() == Some("bluealsa_restart"))
        .expect("BlueALSA restarted");
    assert!(recovered.devices[0].connected);
    assert!(h.fake().connects >= 2, "A2DP asked for once more first");
}

/// A pairing waits for the owner and the car for longer than a connected headset gets to set up
/// (one car: its code box stayed open for 22 s): it is left alone.
fn a_slow_pairing_is_not_a_half_connected_headset() {
    let car = Fake {
        stranger: true,
        pair_held: true,
        no_pcm: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("slowpair", car) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let _ = h.control.send(Control::Arrive);
    let cut = fake_until(&h, links::HALF_CONNECTED + Duration::from_secs(3), |f| {
        f.disconnects > 0 || f.power_offs > 0
    });
    assert!(cut.is_none(), "the pairing link was cut");
}

/// The owner last tapped headphones that are off; a car they then pair is not disconnected to
/// make room for those.
fn a_new_pairing_is_not_disconnected_for_other_headphones() {
    let car = Fake {
        stranger: true,
        pair_held: true,
        host_down: true,
        other_saved: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("otherasked", car) else {
        return;
    };
    h.until(LONG, |s| s.powered && s.devices.len() == 2)
        .expect("powered");
    let answer = h.ask(Request::Connect {
        address: OTHER_ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let _ = h.control.send(Control::Arrive);
    let cut = fake_until(&h, Duration::from_secs(3), |f| f.disconnects > 0);
    assert!(cut.is_none(), "the pairing link was cut");
}

/// A car that forgot the player pairs again from its side while the player still holds the old
/// bond: its link waits for the car's own owner as long as a first pairing does.
fn a_car_that_pairs_again_is_left_alone() {
    let car = Fake {
        no_pcm: true,
        host_down: true,
        other_saved: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("again", car) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent");
    let _ = h.control.send(Control::Arrive);
    let _ = h.control.send(Control::AskCode(
        h._bus.address.clone(),
        "RequestConfirmation",
    ));
    h.until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("asked");
    let answer = h.ask(Request::Confirm { accept: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let cut = fake_until(&h, links::HALF_CONNECTED + Duration::from_secs(3), |f| {
        f.disconnects > 0 || f.power_offs > 0
    });
    assert!(cut.is_none(), "the pairing link was cut");
    // The owner's tap on other headphones is meant, whatever the car was doing.
    let answer = h.ask(Request::Connect {
        address: OTHER_ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    fake_until(&h, Duration::from_secs(3), |f| f.disconnects > 0).expect("makes room");
}

/// The old bond does not mean the new pairing is done: its code stays for the car's owner to
/// compare.
fn a_car_that_pairs_again_keeps_its_code_on_screen() {
    let car = Fake {
        no_pcm: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("againcode", car) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent");
    let answer = h.ask(Request::Scan { on: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let _ = h.control.send(Control::Arrive);
    let _ = h.control.send(Control::AskCode(
        h._bus.address.clone(),
        "RequestConfirmation",
    ));
    h.until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("shown");
    let gone = h.until(Duration::from_secs(2), |s| s.pairing.is_none());
    assert!(gone.is_none(), "the code left the screen");
    // Back on it ends the link and keeps the player's bond: that pairing may have finished.
    let paged = h.fake.lock().expect("fake").connects;
    let answer = h.ask(Request::Confirm { accept: false });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    fake_until(&h, Duration::from_secs(5), |f| f.disconnects > 0).expect("disconnected");
    let forgot = fake_until(&h, Duration::from_secs(2), |f| f.removes > 0);
    assert!(forgot.is_none(), "the car was forgotten");
    let again = fake_until(&h, Duration::from_secs(5), |f| f.connects > paged);
    assert!(
        again.is_none(),
        "the player paged the car it was told to leave"
    );
    // It pairs again, and this time audio comes up: the pairing is over, and so is its code.
    for on in [false, true] {
        let answer = h.ask(Request::Scan { on });
        assert!(answer.contains("\"ok\":true"), "{answer}");
    }
    let _ = h.control.send(Control::Arrive);
    let _ = h.control.send(Control::AskCode(
        h._bus.address.clone(),
        "RequestConfirmation",
    ));
    h.until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("shown again");
    let _ = h.control.send(Control::Stream);
    h.until(Duration::from_secs(5), |s| s.pairing.is_none())
        .expect("the code goes once audio is up");
}

/// A link without a bond counts as pairing only until a code would have come: a leftover one
/// does not stand in the way of the headphones the owner taps.
fn a_leftover_link_without_a_bond_makes_room() {
    let leftover = Fake {
        stranger: true,
        host_down: true,
        other_saved: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("leftover", leftover) else {
        return;
    };
    h.until(LONG, |s| s.powered && s.devices.len() == 2)
        .expect("powered");
    let _ = h.control.send(Control::Arrive);
    h.until(LONG, |s| s.devices.iter().any(|d| d.connected))
        .expect("connected");
    let answer = h.ask(Request::Connect {
        address: OTHER_ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let early = fake_until(&h, Duration::from_secs(3), |f| f.disconnects > 0);
    assert!(early.is_none(), "cut before a code could come");
    fake_until(&h, links::HALF_CONNECTED * 2, |f| f.disconnects > 0).expect("makes room");
}

/// A headset connected without its services is disconnected once, and the next step waits as long:
/// not a power cycle and a BlueZ restart in the next few milliseconds.
fn a_half_connected_headset_gets_one_step_at_a_time() {
    let headset = Fake {
        no_pcm: true,
        host_down: true,
        slow_disconnect: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("onestep", headset) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    let _ = h.control.send(Control::Arrive);
    fake_until(&h, LONG, |f| f.disconnects == 1).expect("disconnected");
    let next = fake_until(&h, Duration::from_secs(3), |f| {
        f.disconnects > 1 || f.power_offs > 0
    });
    assert!(next.is_none(), "a second step followed at once");
    fake_until(&h, LONG, |f| f.disconnects > 1 || f.power_offs > 0).expect("then the next step");
}

/// New codec settings with a headset connected: its link ends cleanly, BlueALSA starts again, the
/// headset is connected again at once (no half set-up link, 9.3.3 on the owner's player).
fn codec_reload_reconnects_cleanly() {
    let Some(h) = Harness::start("reload", Fake::default()) else {
        return;
    };
    h.link(LONG, Link::Ready).expect("ready");
    let tries = h.fake().connects;
    let answer = h.ask(Request::ReloadCodecs);
    assert!(answer.contains("\"ok\":true"), "{answer}");
    h.until(Duration::from_secs(5), |s| {
        s.devices.iter().any(|d| d.ended == Some(Ended::Local))
    })
    .expect("ended cleanly");
    let started = Instant::now();
    h.link(Duration::from_secs(10), Link::Ready).expect("back");
    assert!(
        started.elapsed() < Duration::from_secs(6),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(h.fake().connects, tries + 1);
}

/// A headset that drops every link within seconds (install 319dab53, 9.3.12: BlueZ `Permission
/// denied`, the headset had lost our key; 26 connects in 2 minutes): three quick drops park it with
/// a message to pair it again, and nothing pages it after that until the owner's tap.
fn quick_drops_park_the_headset() {
    let Some(h) = Harness::start("quick", Fake::default()) else {
        return;
    };
    for drop in 1..=links::QUICK_DROPS {
        h.until(LONG, |s| s.devices.iter().any(|d| d.connected))
            .expect("connected");
        let _ = h.control.send(Control::Drop("org.bluez.Reason.Local"));
        if drop < links::QUICK_DROPS {
            h.until(Duration::from_secs(5), |s| {
                s.devices.iter().all(|d| !d.connected)
            })
            .expect("dropped");
        }
    }
    let parked = h
        .link(Duration::from_secs(5), Link::Parked)
        .expect("parked after quick drops");
    let failure = parked.failure.expect("the owner is told");
    assert!(failure.message.contains("pair them again"), "{failure:?}");
    let tries = h.fake().connects;
    assert_eq!(tries, links::QUICK_DROPS);
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(h.fake().connects, tries, "no paging after giving up");
    let answer = h.ask(Request::Connect {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    h.link(LONG, Link::Ready)
        .expect("the owner's tap connects again");
}

/// Headphones that show a volume but refuse to have it set lose it: the player's own volume
/// drives them (Y2Reborn #244, JBL Vibe 200TWS).
fn a_refused_absolute_volume_falls_back_to_the_players() {
    let fake = Fake {
        transport_volume: true,
        refuse_volume: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("volume", fake) else {
        return;
    };
    h.until(LONG, |s| {
        s.devices.iter().any(|d| d.connected && d.volume.is_some())
    })
    .expect("connected with a volume");
    let volume = Request::Volume {
        address: ADDRESS.into(),
        volume: 64,
    };
    let answer = h.ask(volume.clone());
    assert!(answer.contains("\"ok\":true"), "{answer}");
    h.until(Duration::from_secs(5), |s| {
        s.devices.iter().any(|d| d.connected && d.volume.is_none())
    })
    .expect("the refused volume is no longer published");
    let answer = h.ask(volume);
    assert!(answer.contains("no_absolute_volume"), "{answer}");
    assert_eq!(
        h.fake().volume_sets,
        1,
        "no second write to refusing headphones"
    );
}

/// Pair on headphones that are still paired (they lost their half: every link fails its security
/// check) removes the old pairing first and pairs them fresh, then connects (Y2Reborn #292).
fn pair_on_paired_headphones_pairs_them_again() {
    let Some(h) = Harness::start("repair", Fake::default()) else {
        return;
    };
    h.until(LONG, |s| s.devices.iter().any(|d| d.connected))
        .expect("connected");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let fake = fake_until(&h, LONG, |f| f.removes == 1 && f.pairs == 1 && f.trusted)
        .expect("old pairing removed, paired and trusted again");
    assert!(fake.paired, "paired fresh");
    h.link(LONG, Link::Ready)
        .expect("connected after pairing again");
}

/// The fake's state once `wanted` holds, within `within`.
fn fake_until(h: &Harness, within: Duration, wanted: impl Fn(&Fake) -> bool) -> Option<Fake> {
    let end = Instant::now() + within;
    while Instant::now() < end {
        let fake = h.fake();
        if wanted(&fake) {
            return Some(fake);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// #116: a car pairs from its own side. A search makes the player visible and pairable; the
/// car's number is the owner's question; after the owner's yes the car's audio needs no second
/// question; once bonded the car is trusted, the player hidden again and the car used for audio.
fn a_car_pairs_from_its_side() {
    let Some(h) = Harness::start(
        "car",
        Fake {
            stranger: true,
            ..Fake::default()
        },
    ) else {
        return;
    };
    h.until(LONG, |s| s.powered).expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent registered");
    assert!(!h.fake().discoverable, "hidden until the owner searches");
    let answer = h.ask(Request::Scan { on: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    fake_until(&h, Duration::from_secs(5), |f| f.discoverable && f.pairable)
        .expect("visible and pairable while searching");
    let _ = h.control.send(Control::AskCode(
        h._bus.address.clone(),
        "RequestConfirmation",
    ));
    // The owner searched: the player says yes at once (a car gives up after about 11 s) and
    // shows the number.
    let shown = h
        .until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("the car's number is shown");
    let shown = shown.pairing.expect("notice");
    assert_eq!(
        (shown.display.as_str(), shown.answered),
        ("Confirm 123456", true)
    );
    let answered = fake_until(&h, Duration::from_secs(5), |f| f.pin_answer.is_some());
    assert_eq!(
        answered.and_then(|f| f.pin_answer),
        Some(Some("yes".into()))
    );
    let _ = h.control.send(Control::Authorize(h._bus.address.clone()));
    let authorized = fake_until(&h, Duration::from_secs(5), |f| f.authorized.is_some());
    assert_eq!(
        authorized.and_then(|f| f.authorized),
        Some(true),
        "the owner's yes covers the car's audio"
    );
    let _ = h.control.send(Control::Bond);
    let done = fake_until(&h, Duration::from_secs(5), |f| f.trusted && !f.discoverable)
        .expect("trusted and hidden again");
    assert!(!done.pairable, "Pairable put back");
    h.link(LONG, Link::Ready)
        .expect("the car is used for audio");
}

/// A car ends the link it paired over and connects by itself, unless the player is paging it. The
/// player knows no audio service of it, or only what a search heard, and BlueZ does not look. The
/// car opens its audio channel 1.5 s after it connects and BlueZ closes that again within a second
/// unless it knows the car plays audio: the player asks at once. A car that keeps the link is
/// asked over it; one that does not come back is connected to.
fn a_car_that_comes_back_is_asked_what_it_offers() {
    const CAR: u32 = 0x0034_0408;
    const NO_RENDERING_BIT: u32 = 0x0020_0408;
    const UNCATEGORIZED: u32 = 0x0020_1f00;
    #[derive(Clone, Copy, PartialEq)]
    enum Then {
        ComesBack,
        Stays,
        Waits,
    }
    for (name, class, heard, then) in [
        ("back", CAR, false, Then::ComesBack),
        ("heard", CAR, true, Then::ComesBack),
        ("kept", NO_RENDERING_BIT, false, Then::Stays),
        ("waits", CAR, false, Then::Waits),
        ("uncategorized", UNCATEGORIZED, false, Then::ComesBack),
    ] {
        let car = Fake {
            stranger: true,
            new_car: class,
            heard,
            ..Fake::default()
        };
        let Some(h) = paired_from_its_side(name, car) else {
            return;
        };
        if then == Then::Stays {
            let early = fake_until(&h, Duration::from_millis(500), |f| f.connects > 0);
            assert!(early.is_none(), "a car that ends the link does so first");
        } else {
            let _ = h.control.send(Control::Drop("org.bluez.Reason.Remote"));
            let paged = fake_until(&h, Duration::from_secs(2), |f| f.connects > 0);
            assert!(paged.is_none(), "{name}: the player paged the car");
        }
        if then == Then::ComesBack {
            let _ = h.control.send(Control::Arrive);
        }
        // A wait for something to happen is long: a loaded test machine delivers timers late.
        // For a car that came back it is shorter than what headphones get to set up by themselves.
        let within = match then {
            Then::ComesBack => links::ADOPTION - Duration::from_millis(500),
            Then::Stays | Then::Waits => LONG,
        };
        let asked = fake_until(&h, within, |f| f.connects > 0);
        assert!(asked.is_some(), "{name}: not asked");
        // Not `link`: a device with no audio service counts as ready too.
        h.until(LONG, |s| {
            s.devices.iter().any(|d| d.audio && d.link == Link::Ready)
        })
        .expect("the car is used for audio");
        preferred(&h, name);
        if then == Then::Stays {
            // Its stream came up: switching it off later is an ordinary end, not paged at once.
            let before = h.fake().connects;
            let _ = h.control.send(Control::Drop("org.bluez.Reason.Remote"));
            let paged = fake_until(&h, Duration::from_secs(2), |f| f.connects > before);
            assert!(paged.is_none(), "{name}: paged as soon as it went");
        }
    }
}

/// The owner searches and a car pairs from its side; the player has trusted it.
fn paired_from_its_side(name: &str, car: Fake) -> Option<Harness> {
    let h = Harness::start(name, car)?;
    h.until(LONG, |s| s.powered).expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent");
    let answer = h.ask(Request::Scan { on: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let _ = h.control.send(Control::Arrive);
    let _ = h.control.send(Control::AskCode(
        h._bus.address.clone(),
        "RequestConfirmation",
    ));
    let shown = h
        .until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("shown");
    // One that does not call itself Audio/Video is a question, which the owner accepts.
    if !shown.pairing.is_some_and(|p| p.answered) {
        let answer = h.ask(Request::Confirm { accept: true });
        assert!(answer.contains("\"ok\":true"), "{answer}");
    }
    let _ = h.control.send(Control::Bond);
    fake_until(&h, Duration::from_secs(5), |f| f.trusted).expect("trusted");
    Some(h)
}

/// A car heard in a search keeps the link it paired over and the lookup fails: the player did not
/// page it, so it is not cut off as half connected either.
fn a_car_that_keeps_its_link_is_left_to_set_up() {
    let car = Fake {
        stranger: true,
        new_car: 0x0034_0408,
        heard: true,
        host_down: true,
        ..Fake::default()
    };
    let Some(h) = paired_from_its_side("leftalone", car) else {
        return;
    };
    fake_until(&h, LONG, |f| f.connects > 0).expect("asked");
    let cut = fake_until(&h, links::HALF_CONNECTED + Duration::from_secs(4), |f| {
        f.disconnects > 0
    });
    assert!(cut.is_none(), "the car was disconnected");
}

/// The car becomes the one to reconnect.
fn preferred(h: &Harness, name: &str) {
    let file = h.dir.join("data/bluetooth/preferred-audio");
    let end = Instant::now() + Duration::from_secs(5);
    while std::fs::read_to_string(&file).unwrap_or_default().trim() != ADDRESS {
        assert!(Instant::now() < end, "{name}: not the one to reconnect");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A saved car connects with no audio service known, long after it was paired. BlueZ is busy with
/// it at first: the player asks again, and the car is the one to reconnect from then on.
fn a_saved_car_with_unknown_services_is_asked_again() {
    let car = Fake {
        new_car: 0x0034_0408,
        in_progress_first: true,
        preferred_elsewhere: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("savedcar", car) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    let _ = h.control.send(Control::Arrive);
    fake_until(&h, LONG, |f| f.connects == 2).expect("asked again");
    h.until(LONG, |s| {
        s.devices.iter().any(|d| d.audio && d.link == Link::Ready)
    })
    .expect("the car is used for audio");
    preferred(&h, "saved");
}

/// A pairing the owner started on the player is answered at once too; Cancel on the number
/// still ends it, and so does Cancel for a car that paired from its side.
fn an_answered_pairing_can_still_be_cancelled() {
    for own in [true, false] {
        let fake = Fake {
            stranger: true,
            pair_held: true,
            ..Fake::default()
        };
        let name = if own { "ownyes" } else { "theiryes" };
        let Some(h) = Harness::start(name, fake) else {
            return;
        };
        h.until(LONG, |s| s.powered && !s.devices.is_empty())
            .expect("powered");
        fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent");
        let request = if own {
            Request::Pair {
                address: ADDRESS.into(),
            }
        } else {
            Request::Scan { on: true }
        };
        let answer = h.ask(request);
        assert!(answer.contains("\"ok\":true"), "{answer}");
        let _ = h.control.send(Control::AskCode(
            h._bus.address.clone(),
            "RequestConfirmation",
        ));
        h.until(Duration::from_secs(5), |s| {
            s.pairing.as_ref().is_some_and(|p| p.answered)
        })
        .expect("answered and shown");
        let answer = h.ask(Request::Confirm { accept: false });
        assert!(answer.contains("\"ok\":true"), "{answer}");
        h.until(Duration::from_secs(5), |s| s.pairing.is_none())
            .expect("gone");
        fake_until(&h, Duration::from_secs(5), |f| {
            if own {
                f.cancels == 1
            } else {
                f.removes == 1
            }
        })
        .expect("the pairing is ended");
    }
    // The other side gives up (the link drops): its number is nothing to compare any more.
    let fake = Fake {
        stranger: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("gaveup", fake) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent");
    let answer = h.ask(Request::Scan { on: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let _ = h.control.send(Control::AskCode(
        h._bus.address.clone(),
        "RequestConfirmation",
    ));
    h.until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("shown");
    let _ = h.control.send(Control::Drop("org.bluez.Reason.Remote"));
    h.until(Duration::from_secs(5), |s| s.pairing.is_none())
        .expect("gone with the link");
    let _ = h.control.send(Control::Arrive);
    h.until(Duration::from_secs(5), |s| {
        s.devices.iter().any(|d| d.connected)
    })
    .expect("the car is back");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    fake_until(&h, Duration::from_secs(5), |f| f.pairs == 1).expect("paired from here");
}

/// What the player says yes to by itself is only what the owner asked for, and their Cancel
/// holds even when BlueZ had already bonded.
fn an_answer_stays_within_what_the_owner_asked_for() {
    let start = |name: &str, fake: Fake| {
        let h = Harness::start(name, fake)?;
        h.until(LONG, |s| s.powered && !s.devices.is_empty())
            .expect("powered");
        fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent");
        Some(h)
    };
    let ask_code = |h: &Harness| {
        let _ = h.control.send(Control::AskCode(
            h._bus.address.clone(),
            "RequestConfirmation",
        ));
    };
    let shown = |h: &Harness, answered: bool| {
        h.until(Duration::from_secs(5), |s| {
            s.pairing.as_ref().is_some_and(|p| p.answered == answered)
        })
    };
    let pair = Request::Pair {
        address: ADDRESS.into(),
    };
    let held = Fake {
        stranger: true,
        pair_held: true,
        ..Fake::default()
    };
    // Cancel after BlueZ bonded: the pairing is removed, and no failure is told.
    for success in [true, false] {
        let name = if success { "latecancel" } else { "nofail" };
        let Some(h) = start(name, held.clone()) else {
            return;
        };
        assert!(h.ask(pair.clone()).contains("\"ok\":true"));
        ask_code(&h);
        shown(&h, true).expect("answered");
        // The car's audio during our own pairing is covered by the pick.
        let _ = h.control.send(Control::Authorize(h._bus.address.clone()));
        let fake = fake_until(&h, Duration::from_secs(5), |f| f.authorized.is_some());
        assert_eq!(fake.and_then(|f| f.authorized), Some(true));
        assert!(h
            .ask(Request::Confirm { accept: false })
            .contains("\"ok\":true"));
        fake_until(&h, Duration::from_secs(5), |f| f.cancels == 1).expect("cancelled");
        if success {
            let _ = h.control.send(Control::Bond);
        }
        let _ = h.control.send(Control::Finish(success));
        if success {
            fake_until(&h, Duration::from_secs(5), |f| f.removes == 1).expect("removed");
        }
        let told = h.until(Duration::from_secs(2), |s| s.failure.is_some());
        assert!(told.is_none(), "the owner's own cancel is no failure");
        assert!(!h.fake().trusted);
    }
    // Pressing Pair on saved headphones searches for them: no search of the owner's, so a
    // device that asks in that time is a question.
    let repair = Fake {
        pair_fails: 1,
        ..Fake::default()
    };
    let Some(h) = start("repairasks", repair) else {
        return;
    };
    assert!(h.ask(pair.clone()).contains("\"ok\":true"));
    h.until(LONG, |s| s.failure.is_some())
        .expect("the repair pairing failed");
    ask_code(&h);
    assert!(shown(&h, false).is_some(), "asked, not answered");
    // While one device is welcome, another one is a question.
    let Some(h) = start(
        "otherasks",
        Fake {
            stranger: true,
            ..Fake::default()
        },
    ) else {
        return;
    };
    assert!(h.ask(Request::Scan { on: true }).contains("\"ok\":true"));
    let _ = h.control.send(Control::Pair);
    shown(&h, true).expect("the car is answered");
    assert!(h
        .ask(Request::Confirm { accept: true })
        .contains("\"ok\":true"));
    let _ = h.control.send(Control::OtherPair);
    assert!(shown(&h, false).is_some(), "asked, not answered");
}

/// Y2Reborn #239: an older car head unit asks for a PIN. The player answers with a fresh 4-digit
/// one that the screen shows (the owner types it on the car) once the owner says yes; no, or
/// asking for the owner's typing of digits (not offered), is refused.
fn a_car_asks_for_a_pin() {
    let Some(h) = Harness::start(
        "pin",
        Fake {
            stranger: true,
            ..Fake::default()
        },
    ) else {
        return;
    };
    h.until(LONG, |s| s.powered).expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent registered");
    let bus = h._bus.address.clone();
    let ask = |member| {
        h.fake.lock().expect("fake").pin_answer = None;
        let _ = h.control.send(Control::AskCode(bus.clone(), member));
    };
    let shown_pin = |state: Bluetooth| {
        let pairing = state.pairing.expect("shown");
        let pin = pairing.display.strip_prefix("Type PIN ").expect("PIN text");
        assert!(
            pin.len() == 4 && pin.bytes().all(|b| b.is_ascii_digit()),
            "{}",
            pairing.display
        );
        (pin.to_owned(), pairing.answered)
    };
    let answered = || {
        fake_until(&h, Duration::from_secs(5), |f| f.pin_answer.is_some())
            .expect("the car's request is answered")
            .pin_answer
    };
    // Not searching: the owner is asked.
    ask("RequestPinCode");
    let asked = h
        .until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("the PIN is shown");
    let (pin, was_answered) = shown_pin(asked);
    assert!(!was_answered);
    let answer = h.ask(Request::Confirm { accept: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    assert_eq!(answered(), Some(Some(pin)), "the shown PIN");
    ask("RequestPinCode");
    h.until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("asked again");
    let answer = h.ask(Request::Confirm { accept: false });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    assert_eq!(answered(), Some(None), "no: refused");
    // Searching: the PIN goes to BlueZ at once and stays on the screen to be typed.
    let answer = h.ask(Request::Scan { on: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    fake_until(&h, Duration::from_secs(5), |f| f.discoverable).expect("visible");
    ask("RequestPinCode");
    let shown = h
        .until(Duration::from_secs(5), |s| {
            s.pairing.as_ref().is_some_and(|p| p.answered)
        })
        .expect("the PIN is shown");
    let (pin, _) = shown_pin(shown);
    assert_eq!(answered(), Some(Some(pin)), "the shown PIN");
    ask("RequestPasskey");
    let done =
        fake_until(&h, Duration::from_secs(5), |f| f.pin_answer.is_some()).expect("answered");
    assert_eq!(done.pin_answer, Some(None), "typing digits here: refused");
}

/// A device the player does not know yet, and the owner searching.
fn searching(name: &str, fake: Fake) -> Option<Harness> {
    let h = Harness::start(name, fake)?;
    h.until(LONG, |s| s.powered).expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent");
    let answer = h.ask(Request::Scan { on: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    fake_until(&h, Duration::from_secs(5), |f| f.discoverable).expect("visible");
    Some(h)
}

/// While the owner only searches, the player says yes by itself to Audio/Video devices alone: a
/// phone that asks in that time is a question, for its number and for a PIN.
fn a_phone_that_asks_during_a_search_is_a_question() {
    let phone = Fake {
        stranger: true,
        class: 0x005a_020c,
        ..Fake::default()
    };
    let Some(h) = searching("phone", phone) else {
        return;
    };
    for member in ["RequestConfirmation", "RequestPinCode"] {
        h.fake.lock().expect("fake").pin_answer = None;
        let _ = h
            .control
            .send(Control::AskCode(h._bus.address.clone(), member));
        let shown = h
            .until(Duration::from_secs(5), |s| s.pairing.is_some())
            .expect("shown");
        assert!(!shown.pairing.is_some_and(|p| p.answered), "{member}");
        let early = fake_until(&h, Duration::from_millis(500), |f| f.pin_answer.is_some());
        assert!(early.is_none(), "{member}: answered without the owner");
        let answer = h.ask(Request::Confirm { accept: false });
        assert!(answer.contains("\"ok\":true"), "{answer}");
        fake_until(&h, Duration::from_secs(5), |f| f.pin_answer == Some(None)).expect("refused");
        h.until(Duration::from_secs(5), |s| s.pairing.is_none())
            .expect("gone");
    }
}

/// A car never seen can ask before the list of devices says its class: the device is asked.
fn a_car_not_listed_yet_is_answered_by_its_class() {
    let car = Fake {
        stranger: true,
        class_unlisted: true,
        ..Fake::default()
    };
    let Some(h) = searching("unlisted", car) else {
        return;
    };
    let _ = h.control.send(Control::AskCode(
        h._bus.address.clone(),
        "RequestConfirmation",
    ));
    let answered = fake_until(&h, Duration::from_secs(5), |f| f.pin_answer.is_some());
    assert_eq!(
        answered.and_then(|f| f.pin_answer),
        Some(Some("yes".into()))
    );
}

/// A search for devices and a Pair of the unpaired car, as the owner does it.
fn pair_the_car(h: &Harness) {
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    let answer = h.ask(Request::Scan { on: true });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    fake_until(h, Duration::from_secs(5), |f| f.discoverable).expect("visible");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
}

/// Field log (a car, 2026-12): the failure of one pairing stayed published into the next, so the
/// player showed it as the new one's and offered "Try Again" while that one ran.
fn a_new_pairing_starts_without_the_last_failure() {
    let fake = Fake {
        stranger: true,
        pair_fails: 1,
        pair_held: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("stale", fake) else {
        return;
    };
    pair_the_car(&h);
    h.until(Duration::from_secs(5), |s| s.failure.is_some())
        .expect("the first pairing failed");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    let pairing = h
        .link(Duration::from_secs(5), Link::Pairing)
        .expect("pairing again");
    assert_eq!(pairing.failure, None, "the old failure is gone");
}

/// Field log: a second Pair while one ran was answered InProgress, and the player then cancelled
/// its own pairing.
fn a_second_pair_leaves_the_first_alone() {
    let fake = Fake {
        stranger: true,
        pair_held: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("twice", fake) else {
        return;
    };
    pair_the_car(&h);
    h.link(Duration::from_secs(5), Link::Pairing)
        .expect("pairing");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    assert!(h
        .until(Duration::from_secs(1), |s| s.failure.is_some())
        .is_none());
    let fake = h.fake();
    assert_eq!((fake.pairs, fake.cancels), (1, 0));
}

/// A Pair of a car that is pairing from its own side leaves that pairing alone: while the owner's
/// question is shown no call is made, and BlueZ's InProgress is no failure.
fn a_pair_during_the_cars_own_pairing_leaves_it_alone() {
    let fake = Fake {
        stranger: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("asked", fake) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent registered");
    let _ = h.control.send(Control::Pair);
    h.until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("asked");
    let answer = h.ask(Request::Pair {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    assert!(h
        .until(Duration::from_secs(1), |s| s.failure.is_some())
        .is_none());
    assert_eq!(
        h.fake().pairs,
        0,
        "the owner's question is still the pairing"
    );
    drop(h);

    // Nor between the owner's yes and the bond, while the car's link is up.
    let fake = Fake {
        stranger: true,
        connected: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("welcomed", fake) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    fake_until(&h, Duration::from_secs(5), |f| f.agent.is_some()).expect("agent registered");
    let _ = h.control.send(Control::Pair);
    h.until(Duration::from_secs(5), |s| s.pairing.is_some())
        .expect("asked");
    for request in [
        Request::Confirm { accept: true },
        Request::Pair {
            address: ADDRESS.into(),
        },
    ] {
        let answer = h.ask(request);
        assert!(answer.contains("\"ok\":true"), "{answer}");
    }
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(h.fake().pairs, 0, "the car is bonding");
    drop(h);

    let fake = Fake {
        stranger: true,
        pairing: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("theirs", fake) else {
        return;
    };
    pair_the_car(&h);
    fake_until(&h, Duration::from_secs(5), |f| f.pairs == 1).expect("asked BlueZ");
    assert!(h
        .until(Duration::from_secs(1), |s| s.failure.is_some())
        .is_none());
    assert_eq!(h.fake().cancels, 0);
}

/// A failed pairing of our own does not end the search's visibility: the car can still pair from
/// its side.
fn a_failed_pairing_leaves_the_search_visible() {
    let fake = Fake {
        stranger: true,
        pair_fails: 1,
        ..Fake::default()
    };
    let Some(h) = Harness::start("visible", fake) else {
        return;
    };
    pair_the_car(&h);
    h.until(Duration::from_secs(5), |s| s.failure.is_some())
        .expect("failed");
    fake_until(&h, Duration::from_secs(5), |f| f.cancels == 1).expect("cancelled");
    let fake = h.fake();
    assert!(fake.discoverable && fake.pairable, "still visible");
}

/// Field log: a sleep that cut a connect short told the owner "Couldn't connect".
fn a_sleep_is_no_failed_connect() {
    let fake = Fake {
        connect_held: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("cut", fake) else {
        return;
    };
    h.until(LONG, |s| s.powered && !s.devices.is_empty())
        .expect("powered");
    let answer = h.ask(Request::Connect {
        address: ADDRESS.into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    // Every try of the episode is cut by a sleep, the last one too.
    for tried in 1..=3 {
        fake_until(&h, LONG, |f| f.connects == tried).expect("paging");
        for request in [
            Request::Quiesce {
                radio: Radio::Bluetooth,
            },
            Request::Restore {
                radio: Radio::Bluetooth,
            },
        ] {
            let answer = h.ask(request);
            assert!(answer.contains("\"ok\":true"), "{answer}");
        }
    }
    assert!(h
        .until(Duration::from_secs(1), |s| s.failure.is_some())
        .is_none());
}

/// A sleep that ends a pairing is no failure to tell either.
fn a_sleep_is_no_failed_pairing() {
    let fake = Fake {
        stranger: true,
        pair_held: true,
        ..Fake::default()
    };
    let Some(h) = Harness::start("asleep", fake) else {
        return;
    };
    pair_the_car(&h);
    h.link(Duration::from_secs(5), Link::Pairing)
        .expect("pairing");
    let answer = h.ask(Request::Quiesce {
        radio: Radio::Bluetooth,
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    assert!(h
        .until(Duration::from_secs(1), |s| s.failure.is_some())
        .is_none());
}

/// Y2Reborn #217: the owner names the player. BlueZ gets the name as the adapter's Alias and the
/// published state shows it; a name too long is refused and changes nothing; an empty one puts
/// main.conf's back.
fn the_owner_renames_the_player() {
    let Some(h) = Harness::start("rename", Fake::default()) else {
        return;
    };
    h.until(LONG, |s| s.name.as_deref() == Some(SYSTEM_NAME))
        .expect("the standard name is shown");
    let answer = h.ask(Request::DeviceName {
        name: "  Kitchen Y2 ".into(),
    });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    assert_eq!(h.fake().alias.as_deref(), Some("Kitchen Y2"), "trimmed");
    h.until(Duration::from_secs(5), |s| {
        s.name.as_deref() == Some("Kitchen Y2")
    })
    .expect("the new name is published");
    let answer = h.ask(Request::DeviceName {
        name: "x".repeat(33),
    });
    assert!(answer.contains("device_name_too_long"), "{answer}");
    let answer = h.ask(Request::DeviceName {
        name: "Kitchen\nY2".into(),
    });
    assert!(answer.contains("device_name_invalid"), "{answer}");
    assert_eq!(h.fake().alias.as_deref(), Some("Kitchen Y2"), "kept");
    let answer = h.ask(Request::DeviceName { name: "".into() });
    assert!(answer.contains("\"ok\":true"), "{answer}");
    assert_eq!(h.fake().alias, None, "main.conf's name again");
    h.until(Duration::from_secs(5), |s| {
        s.name.as_deref() == Some(SYSTEM_NAME)
    })
    .expect("the standard name is published again");
}

/// Every scenario waits for real deadlines (seconds each) and none needs another's outcome.
const SCENARIOS: &[(&str, fn())] = &[
    (
        "power_on_adoption_in_progress_and_sleep",
        power_on_adoption_in_progress_and_sleep,
    ),
    (
        "switched_off_parks_then_returns_by_itself",
        switched_off_parks_then_returns_by_itself,
    ),
    (
        "remote_end_one_look_and_owners_disconnect_none",
        remote_end_one_look_and_owners_disconnect_none,
    ),
    (
        "refused_codec_falls_back_and_stays_playable",
        refused_codec_falls_back_and_stays_playable,
    ),
    (
        "codec_change_waits_for_the_link",
        codec_change_waits_for_the_link,
    ),
    (
        "a_change_that_ends_the_link_is_not_repeated",
        a_change_that_ends_the_link_is_not_repeated,
    ),
    (
        "a_codec_change_keeps_a_headset_that_came_by_itself",
        a_codec_change_keeps_a_headset_that_came_by_itself,
    ),
    (
        "missing_stream_asks_a2dp_then_restarts_bluealsa",
        missing_stream_asks_a2dp_then_restarts_bluealsa,
    ),
    (
        "codec_reload_reconnects_cleanly",
        codec_reload_reconnects_cleanly,
    ),
    ("quick_drops_park_the_headset", quick_drops_park_the_headset),
    (
        "a_refused_absolute_volume_falls_back_to_the_players",
        a_refused_absolute_volume_falls_back_to_the_players,
    ),
    (
        "pair_on_paired_headphones_pairs_them_again",
        pair_on_paired_headphones_pairs_them_again,
    ),
    ("a_car_pairs_from_its_side", a_car_pairs_from_its_side),
    ("a_car_asks_for_a_pin", a_car_asks_for_a_pin),
    ("the_owner_renames_the_player", the_owner_renames_the_player),
    (
        "a_new_pairing_starts_without_the_last_failure",
        a_new_pairing_starts_without_the_last_failure,
    ),
    (
        "a_second_pair_leaves_the_first_alone",
        a_second_pair_leaves_the_first_alone,
    ),
    (
        "a_pair_during_the_cars_own_pairing_leaves_it_alone",
        a_pair_during_the_cars_own_pairing_leaves_it_alone,
    ),
    (
        "a_failed_pairing_leaves_the_search_visible",
        a_failed_pairing_leaves_the_search_visible,
    ),
    ("a_sleep_is_no_failed_connect", a_sleep_is_no_failed_connect),
    ("a_sleep_is_no_failed_pairing", a_sleep_is_no_failed_pairing),
    (
        "an_answered_pairing_can_still_be_cancelled",
        an_answered_pairing_can_still_be_cancelled,
    ),
    (
        "an_answer_stays_within_what_the_owner_asked_for",
        an_answer_stays_within_what_the_owner_asked_for,
    ),
    (
        "a_slow_pairing_is_not_a_half_connected_headset",
        a_slow_pairing_is_not_a_half_connected_headset,
    ),
    (
        "a_half_connected_headset_gets_one_step_at_a_time",
        a_half_connected_headset_gets_one_step_at_a_time,
    ),
    (
        "a_new_pairing_is_not_disconnected_for_other_headphones",
        a_new_pairing_is_not_disconnected_for_other_headphones,
    ),
    (
        "a_car_that_pairs_again_is_left_alone",
        a_car_that_pairs_again_is_left_alone,
    ),
    (
        "a_car_that_pairs_again_keeps_its_code_on_screen",
        a_car_that_pairs_again_keeps_its_code_on_screen,
    ),
    (
        "a_leftover_link_without_a_bond_makes_room",
        a_leftover_link_without_a_bond_makes_room,
    ),
    (
        "a_car_that_comes_back_is_asked_what_it_offers",
        a_car_that_comes_back_is_asked_what_it_offers,
    ),
    (
        "a_car_that_keeps_its_link_is_left_to_set_up",
        a_car_that_keeps_its_link_is_left_to_set_up,
    ),
    (
        "a_saved_car_with_unknown_services_is_asked_again",
        a_saved_car_with_unknown_services_is_asked_again,
    ),
    (
        "a_phone_that_asks_during_a_search_is_a_question",
        a_phone_that_asks_during_a_search_is_a_question,
    ),
    (
        "a_car_not_listed_yet_is_answered_by_its_class",
        a_car_not_listed_yet_is_answered_by_its_class,
    ),
];

/// Names the scenario a child process runs; without it the test starts one child for each.
const SCENARIO: &str = "Y2_RADIOD_SCENARIO";

/// The scenarios side by side, each in a process of its own: the bus address (`TEST_BUS`) and the CPU
/// time one of them measures belong to a process. One after another they took three minutes.
#[test]
fn field_failures_against_a_fake_bluez() {
    if let Ok(name) = std::env::var(SCENARIO) {
        let (_, run) = SCENARIOS
            .iter()
            .find(|(scenario, _)| *scenario == name)
            .expect("a scenario of this list");
        return run();
    }
    if private_bus().is_none() {
        eprintln!("no dbus-daemon on this host: skipped");
        return;
    }
    let program = std::env::current_exe().expect("this test program");
    let children: Vec<_> = SCENARIOS
        .iter()
        .map(|(name, _)| {
            let child = Command::new(&program)
                .args([
                    "--exact",
                    "bt::fake_tests::field_failures_against_a_fake_bluez",
                ])
                .arg("--nocapture")
                .env(SCENARIO, name)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("a child for the scenario");
            (*name, child)
        })
        .collect();
    let mut failed = Vec::new();
    for (name, child) in children {
        let output = child.wait_with_output().expect("the scenario's result");
        // A filter that matches nothing also succeeds: the child must have run its one test.
        let ran = String::from_utf8_lossy(&output.stdout).contains("1 passed");
        if !output.status.success() || !ran {
            eprintln!("--- {name}\n{}", String::from_utf8_lossy(&output.stderr));
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "scenarios failed: {failed:?}");
}
