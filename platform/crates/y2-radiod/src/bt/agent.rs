//! The pairing agent (`DisplayYesNo`): BlueZ's questions become the owner's yes/no on the screen;
//! an unanswered one is refused after 60 s. A number to compare or a PIN to type is answered
//! with yes at once when the owner asked for the pairing (picked the device, or is searching and
//! its class is Audio/Video): a car gives up after about 11 s without an answer. The code stays
//! on the screen, with Cancel. A device that asks for a PIN (older car head units,
//! Y2Reborn #239) gets a fresh random one that the screen shows and the owner types there; a
//! passkey or PIN the other device shows is displayed too. Typing a code on the player
//! (`RequestPasskey`) is not offered: those requests are refused and journaled.
//! Pairing also needs the adapter Pairable for a bounded window (Linux strips bonding otherwise).
//! A search for devices also makes the player visible for a while, so that a device which pairs
//! from its own side (a car, Y2Linux #116) finds it; the owner compares its number there.
// SPDX-License-Identifier: GPL-2.0-only
use super::{bus::Kind, links, Controller, Sleep};
use dbus::{blocking::Proxy, Message};
use std::time::{Duration, Instant};
use y2p_contract::radiod::Pairing;

pub const PATH: &str = "/org/y2/agent";
const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// How long a search for devices leaves the player visible and pairable: time to open a car's
/// "add device" list, pick the player and confirm the number on both screens.
pub const VISIBLE_FOR: Duration = Duration::from_secs(120);
/// How long BlueZ may take to bond a device the owner let pair from its side, and to learn
/// whether it plays audio.
const WELCOME_WITHIN: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Agent {
    /// What the screen shows; without the message it is answered already, and only shown.
    question: Option<(Option<Message>, Pairing, Instant)>,
    /// The adapter's Pairable and PairableTimeout before a pairing opened the window.
    window: Option<(String, bool, u32)>,
    /// Until when the player is visible to other devices (`Controller::show_to_others`).
    visible_until: Option<Instant>,
    /// A device that paired from its own side with a yes, not trusted yet: its path and when the
    /// yes was said (`Controller::adopt_welcomed`).
    welcomed: Option<(String, Instant)>,
    /// The welcomed device's link dropped since: a later one is not its pairing.
    welcome_lost: bool,
    /// A car that ended the link it paired over, and when to connect to it unless it is back.
    pub(super) awaited: Option<(String, Instant)>,
    /// A code asked over this link for a device the player already holds a bond for (a car that
    /// forgot the player): nothing else tells when that pairing ends.
    pub(super) repairing: Option<(String, Instant)>,
    /// The owner asked for the search behind `visible_until` (the repair of saved headphones
    /// searches too, and is no invitation to others).
    pub(super) searched: bool,
    /// The address whose pairing of our own the owner cancelled: whatever `Pair` answers.
    pub(super) cancelled: Option<String>,
    /// The PIN the owner is asked to type on the other device, while its question is shown.
    pin: Option<String>,
}

impl Agent {
    pub fn deadline(&self) -> Option<Instant> {
        let question = self.question.as_ref().map(|(_, _, at)| *at + ANSWER_WITHIN);
        let welcome = self.welcomed.as_ref().map(|(_, at)| *at + WELCOME_WITHIN);
        let awaited = self.awaited.as_ref().map(|(_, at)| *at);
        [question, self.visible_until, welcome, awaited]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn shown(&self) -> Option<Pairing> {
        self.question
            .as_ref()
            .map(|(_, pairing, _)| pairing.clone())
    }

    /// Take an answered code off the screen: the one for `path`, or whichever is shown.
    pub fn drop_answered(&mut self, path: Option<&str>) {
        let done = self
            .question
            .as_ref()
            .is_some_and(|(m, q, _)| m.is_none() && path.is_none_or(|p| q.device == p));
        if done {
            self.question = None;
        }
    }

    /// Whether a bonded device's new pairing may still be under way (`WELCOME_WITHIN` at most).
    pub fn again(&self, path: &str, now: Instant) -> bool {
        self.repairing
            .as_ref()
            .is_some_and(|(p, at)| p == path && *at + WELCOME_WITHIN > now)
    }

    /// The link to `path` ended: its code is nothing to compare any more.
    pub fn link_lost(&mut self, path: &str) {
        self.drop_answered(Some(path));
        if self.repairing.as_ref().is_some_and(|(p, _)| p == path) {
            self.repairing = None;
        }
        if self.welcomed.as_ref().is_some_and(|(p, _)| p == path) {
            self.welcome_lost = true;
        }
    }

    /// Whether the device's own pairing is under way with the owner: its question is shown, or
    /// the yes is given and its link is still up (BlueZ bonds it then).
    pub fn theirs(&self, path: &str, connected: bool) -> bool {
        let welcomed = !self.welcome_lost && self.welcomed.as_ref().is_some_and(|(p, _)| p == path);
        self.shown().is_some_and(|q| q.device == path) || (connected && welcomed)
    }
}

/// A fresh 4-digit PIN from the kernel's random pool; `None` when it cannot be read (the request
/// is refused rather than answered with a guessable code).
fn random_pin() -> Option<String> {
    let mut bytes = [0u8; 4];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes))
        .ok()?;
    Some(format!("{:04}", u32::from_le_bytes(bytes) % 10_000))
}

fn rejected(message: &Message) -> Message {
    message.error(
        &"org.bluez.Error.Rejected".into(),
        c"Pairing requires explicit user confirmation",
    )
}

impl Controller {
    /// Register the agent with the BlueZ that runs now (again after BlueZ restarted).
    pub(super) fn register_agent(&mut self) {
        let Some(owner) = self.world.bluez.clone() else {
            return;
        };
        let Some(bus) = self.bus.as_mut() else {
            return;
        };
        if bus.agent_owner.as_deref() == Some(owner.as_str()) {
            return;
        }
        let Ok(path) = dbus::Path::new(PATH) else {
            return;
        };
        let registered: Result<(), dbus::Error> = Proxy::new(
            owner.as_str(),
            "/org/bluez",
            Duration::from_secs(3),
            &bus.channel,
        )
        .method_call(
            "org.bluez.AgentManager1",
            "RegisterAgent",
            (path, "DisplayYesNo"),
        );
        bus.agent_owner = Some(owner);
        if let Err(error) = registered {
            let name = error.name().unwrap_or("no answer").to_owned();
            self.journal
                .event("agent_unavailable", serde_json::json!({"error": name}));
        }
    }

    /// A question from BlueZ to the agent.
    pub(super) fn agent_call(&mut self, message: Message) {
        let Some(bus) = &self.bus else {
            return;
        };
        if message.path().is_none_or(|p| &*p != PATH) {
            bus.send(message.error(
                &"org.freedesktop.DBus.Error.UnknownObject".into(),
                c"No such object",
            ));
            return;
        }
        let member = message.member().map(|m| m.to_string()).unwrap_or_default();
        match member.as_str() {
            "Release" | "Cancel" => {
                self.pairing.pin = None;
                if let Some((old, _, _)) = self.pairing.question.take() {
                    if let Some(old) = old {
                        bus.send(rejected(&old));
                    }
                    self.journal
                        .event("agent_cancelled", serde_json::json!({"member": member}));
                }
                bus.send(message.method_return());
            }
            "RequestConfirmation"
            | "RequestAuthorization"
            | "AuthorizeService"
            | "RequestPinCode"
            | "DisplayPinCode"
            | "DisplayPasskey" => {
                let device = message
                    .read1::<dbus::Path>()
                    .map(|p| p.to_string())
                    .unwrap_or_default();
                let address = self.world.devices.values().find(|d| d.path == device);
                if matches!(member.as_str(), "RequestConfirmation" | "RequestPinCode")
                    && address.is_some_and(|d| d.paired && d.bonded)
                    && (self.pairing.question.as_ref()).is_none_or(|(_, q, _)| q.device == device)
                {
                    self.pairing.repairing = Some((device.clone(), Instant::now()));
                }
                let picked = address.is_some_and(|d| {
                    self.in_flight(|k| matches!(k, Kind::Pair(a) if *a == d.address))
                });
                // The device the owner just let pair (a car) opens its audio right after: the
                // owner's yes, or pick, covers that, a second question would only be in the way.
                let welcomed = self
                    .pairing
                    .welcomed
                    .as_ref()
                    .is_some_and(|(path, _)| *path == device);
                if member == "AuthorizeService" && (welcomed || picked) {
                    bus.send(message.method_return());
                    return;
                }
                // A device that shows its code again (DisplayPasskey with the digits typed so
                // far) replaces the one shown; the answer to BlueZ is of no use to it.
                let showing = |m: &Message| m.member().as_deref() == Some("DisplayPasskey");
                let again = member == "DisplayPasskey"
                    && self
                        .pairing
                        .question
                        .as_ref()
                        .is_some_and(|(m, _, _)| m.as_ref().is_some_and(showing));
                if again {
                    if let Some((Some(old), _, _)) = self.pairing.question.take() {
                        bus.send(old.method_return());
                    }
                }
                // One at a time; a code already answered gives way to its own device.
                let busy = self
                    .pairing
                    .question
                    .as_ref()
                    .is_some_and(|(m, q, _)| m.is_some() || q.device != device);
                if busy {
                    bus.send(rejected(&message));
                    return;
                }
                // Our own pairing with a PIN device (headphones) keeps being refused: a random
                // PIN would not match its fixed one.
                let pin = if member == "RequestPinCode" {
                    let own = self.in_flight(|k| matches!(k, Kind::Pair(_)));
                    match random_pin().filter(|_| !own) {
                        Some(pin) => Some(pin),
                        None => {
                            self.journal
                                .event("agent_refused", serde_json::json!({"member": member}));
                            bus.send(rejected(&message));
                            return;
                        }
                    }
                } else {
                    None
                };
                let display = match member.as_str() {
                    "RequestConfirmation" => message
                        .read2::<dbus::Path, u32>()
                        .map(|(_, n)| format!("Confirm {n:06}"))
                        .unwrap_or_else(|_| "Confirm pairing".into()),
                    "RequestPinCode" => format!("Type PIN {}", pin.as_deref().unwrap_or_default()),
                    "DisplayPinCode" => message
                        .read2::<dbus::Path, String>()
                        .map(|(_, code)| format!("Type PIN {code}"))
                        .unwrap_or_else(|_| "Type the PIN shown".into()),
                    "DisplayPasskey" => message
                        .read3::<dbus::Path, u32, u16>()
                        .map(|(_, n, _)| format!("Type {n:06}"))
                        .unwrap_or_else(|_| "Type the number shown".into()),
                    _ => "Allow audio device?".into(),
                };
                let own = self.in_flight(|k| matches!(k, Kind::Pair(_)));
                let answered = self.answers_itself(&member, &device, picked);
                if !again {
                    self.journal.event(
                        "agent_asked",
                        serde_json::json!({"member": member, "own": own, "answered": answered}),
                    );
                }
                let message = if answered {
                    self.say_yes(&message, &device, pin, picked);
                    self.pairing.pin = None;
                    None
                } else {
                    self.pairing.pin = pin;
                    Some(message)
                };
                let pairing = Pairing {
                    device,
                    display,
                    answered,
                };
                self.pairing
                    .question
                    .replace((message, pairing, Instant::now()));
            }
            _ => {
                // RequestPasskey (the owner would type the other device's digits here) and
                // anything else: refused, and journaled so an error report shows what was asked.
                self.journal
                    .event("agent_refused", serde_json::json!({"member": member}));
                bus.send(rejected(&message));
            }
        }
    }

    /// Whether the player says yes by itself: the owner asked for this pairing, by picking the
    /// device or by searching (then for an Audio/Video device only), and a number or a PIN is
    /// compared or typed on the other side.
    fn answers_itself(&self, member: &str, device: &str, picked: bool) -> bool {
        // One welcome at a time: the next device is a question.
        let free = self.pairing.welcomed.as_ref();
        let free = free.filter(|_| !self.pairing.welcome_lost);
        let invited = || {
            !self.in_flight(|k| matches!(k, Kind::Pair(_)))
                && free.is_none_or(|(path, _)| path == device)
                && self.pairing.searched
                && self
                    .pairing
                    .visible_until
                    .is_some_and(|at| at > Instant::now())
                && self.audio_video(device)
        };
        match member {
            "RequestConfirmation" => picked || invited(),
            "RequestPinCode" => invited(),
            _ => false,
        }
    }

    /// Whether `device` calls itself Audio/Video. A car never seen can ask before the next look
    /// at the world lists it, and does not wait long: BlueZ is asked then.
    fn audio_video(&self, device: &str) -> bool {
        let listed = |d: &super::world::Dev| d.path == device && d.audio_video;
        if self.world.devices.values().any(listed) {
            return true;
        }
        let (Some(owner), Some(bus)) = (self.world.bluez.as_deref(), self.bus.as_ref()) else {
            return false;
        };
        super::world::get(&bus.channel, owner, device, "org.bluez.Device1", "Class")
            .is_ok_and(|class: u32| super::world::audio_video_class(class.into()))
    }

    /// Say yes to `message` at once; a device that pairs from its side is welcomed.
    fn say_yes(&mut self, message: &Message, device: &str, pin: Option<String>, picked: bool) {
        if let Some(bus) = &self.bus {
            bus.send(match pin {
                Some(pin) => message.method_return().append1(pin),
                None => message.method_return(),
            });
        }
        if !picked {
            self.pairing.welcomed = Some((device.to_owned(), Instant::now()));
            self.pairing.welcome_lost = false;
        }
    }

    /// The owner's answer to the question shown.
    pub(super) fn confirm(&mut self, accept: bool) -> bool {
        let Some((message, pairing, _)) = self.pairing.question.take() else {
            return false;
        };
        let pin = self.pairing.pin.take();
        let Some(message) = message else {
            return true;
        };
        // A pairing this player did not start: the other device pairs from its side.
        let pairing_question = matches!(
            message.member().as_deref(),
            Some("RequestConfirmation" | "RequestAuthorization" | "RequestPinCode")
        );
        if accept && pairing_question && !self.in_flight(|k| matches!(k, Kind::Pair(_))) {
            self.pairing.welcomed = Some((pairing.device, Instant::now()));
            self.pairing.welcome_lost = false;
        }
        if let Some(bus) = &self.bus {
            bus.send(if accept {
                // A PIN request is answered with the PIN; everything else with a plain yes.
                match pin {
                    Some(pin) => message.method_return().append1(pin),
                    None => message.method_return(),
                }
            } else {
                rejected(&message)
            });
        }
        true
    }

    /// The owner's no to a code already answered: end that pairing, whoever started it.
    pub(super) fn abandon_pairing(&mut self, path: &str) {
        let dev = self.world.devices.values().find(|d| d.path == path);
        let Some(address) = dev.map(|d| d.address.clone()) else {
            return;
        };
        if self.in_flight(|k| matches!(k, Kind::Pair(a) if *a == address)) {
            self.cancel_pairing(&address);
            self.pairing.cancelled = Some(address);
        } else if self.pairing.again(path, Instant::now()) {
            // A car that forgot the player, its old bond still here: end the link and keep the
            // bond, since that pairing may have finished already.
            self.pairing.welcomed = None;
            let _ = self.user_disconnect(&address);
        } else {
            self.pairing.welcomed = None;
            let _ = self.forget(&address);
        }
    }

    /// Refuse a question nobody answered in time; end a visibility or a welcome that ran out.
    pub(super) fn expire_question(&mut self, now: Instant) {
        let asked = self.pairing.question.as_ref();
        if asked.is_some_and(|(_, _, at)| *at + ANSWER_WITHIN <= now) {
            let waiting = asked.is_some_and(|(m, _, _)| m.is_some());
            self.confirm(false);
            if waiting {
                self.journal
                    .event("pairing_unanswered", serde_json::json!({}));
            }
        }
        if self.pairing.visible_until.is_some_and(|at| at <= now) {
            self.hide();
            // A pairing of our own closes its window when it is answered.
            if !self.in_flight(|k| matches!(k, Kind::Pair(_))) {
                self.close_pairing_window();
            }
        }
        if self
            .pairing
            .awaited
            .as_ref()
            .is_some_and(|(_, at)| *at <= now)
        {
            self.connect_awaited();
        }
        let welcome = self.pairing.welcomed.as_ref();
        if welcome.is_some_and(|(_, at)| *at + WELCOME_WITHIN <= now) {
            self.pairing.welcomed = None;
            self.journal
                .event("welcome_unfinished", serde_json::json!({}));
        }
    }

    /// A device that paired from its own side with the owner's yes (a car, Y2Linux #116): trusted
    /// once BlueZ bonded it (it reconnects without a question). BlueZ does not look up its
    /// services (main.conf), and what a search heard of it is no proof: the player asks, and uses
    /// it for audio like headphones paired here once its stream is there.
    pub(super) fn adopt_welcomed(&mut self) {
        let Some((path, _)) = self.pairing.welcomed.clone() else {
            return;
        };
        let Some(dev) = self.world.devices.values().find(|d| d.path == path) else {
            return;
        };
        if !(dev.paired && dev.bonded) {
            return;
        }
        let (address, connected) = (dev.address.clone(), dev.connected);
        // A car no search heard of still says by its class that it plays audio.
        let plays = dev.audio || dev.audio_video;
        // A car that forgot the player shows as bonded by the old key at once: its code
        // stays for its owner to compare.
        if !self.pairing.again(&path, Instant::now()) {
            self.pairing.drop_answered(Some(&path));
        }
        self.close_pairing_window();
        self.pairing.welcomed = None;
        if let Err(message) = self.trust(&address) {
            self.fail("pair_failed", &message, Some(&address));
            return;
        }
        self.journal
            .event("paired_from_device", serde_json::json!({}));
        let now = Instant::now();
        let record = self.record(&address);
        record.unlooked = true;
        if connected {
            record.look_up = Some(now + links::PAIRED_LINK);
            record.page_once = plays;
        } else if plays {
            self.pairing.awaited = Some((address, now + links::RETURN_WITHIN));
        }
    }

    /// The car did not come back: page it, unless other headphones are in use by now.
    fn connect_awaited(&mut self) {
        let Some((address, _)) = self.pairing.awaited.take() else {
            return;
        };
        let free = self.world.connected_audio().next().is_none();
        let here = self.world.devices.get(&address);
        let on = self.desired.bluetooth && matches!(self.sleep, Sleep::Awake);
        if on && free && here.is_some_and(|d| !d.connected) {
            self.use_paired(&address);
        }
    }

    /// Visible and pairable to other devices for `VISIBLE_FOR` (BlueZ's own timers end both even if
    /// this daemon ends): a car's search lists the player and pairs from its side.
    pub(super) fn show_to_others(&mut self) {
        let shown = self.open_pairing_window(VISIBLE_FOR).and_then(|()| {
            let owner = self.world.bluez.clone().ok_or("Bluetooth is not ready")?;
            let adapter = self.pairing.window.as_ref().map(|w| w.0.clone());
            let adapter = adapter.ok_or("Bluetooth is not ready")?;
            let bus = self.bus.as_ref().ok_or("Bluetooth is not ready")?;
            let target = |name| (owner.as_str(), adapter.as_str(), "org.bluez.Adapter1", name);
            bus.set_now(target("DiscoverableTimeout"), VISIBLE_FOR.as_secs() as u32)?;
            bus.set_now(target("Discoverable"), true)
        });
        match shown {
            Ok(()) => self.pairing.visible_until = Some(Instant::now() + VISIBLE_FOR),
            Err(error) => self
                .journal
                .event("visible_failed", serde_json::json!({"error": error})),
        }
    }

    /// A pairing of our own failed: a search's visibility runs on, so the other device can
    /// still pair from its side; else the window closes.
    pub(super) fn end_own_pairing_window(&mut self) {
        let left = self
            .pairing
            .visible_until
            .and_then(|at| at.checked_duration_since(Instant::now()));
        match left.filter(|left| left.as_secs() > 0) {
            // As long as the visibility: BlueZ's own timer closes it.
            Some(left) => {
                let _ = self.open_pairing_window(left);
            }
            None => self.close_pairing_window(),
        }
    }

    /// No longer visible to other devices.
    fn hide(&mut self) {
        self.pairing.searched = false;
        if self.pairing.visible_until.take().is_none() {
            return;
        }
        let (Some(owner), Some(adapter), Some(bus)) = (
            self.world.bluez.clone(),
            self.world.adapter.as_ref().map(|a| a.path.clone()),
            self.bus.as_ref(),
        ) else {
            return;
        };
        let _ = bus.set_now(
            (&owner, &adapter, "org.bluez.Adapter1", "Discoverable"),
            false,
        );
    }

    /// Make the adapter Pairable for `open` (BlueZ's own timer closes it even if this daemon ends).
    pub(super) fn open_pairing_window(&mut self, open: Duration) -> Result<(), String> {
        let (Some(owner), Some(adapter)) = (
            self.world.bluez.clone(),
            self.world.adapter.as_ref().map(|a| a.path.clone()),
        ) else {
            return Err("Bluetooth is not ready".into());
        };
        let bus = self.bus.as_ref().ok_or("Bluetooth is not ready")?;
        if self.pairing.window.is_none() {
            let pairable: bool = super::world::get(
                &bus.channel,
                &owner,
                &adapter,
                "org.bluez.Adapter1",
                "Pairable",
            )?;
            let timeout: u32 = super::world::get(
                &bus.channel,
                &owner,
                &adapter,
                "org.bluez.Adapter1",
                "PairableTimeout",
            )?;
            self.pairing.window = Some((adapter.clone(), pairable, timeout));
        }
        let target = |name| (owner.as_str(), adapter.as_str(), "org.bluez.Adapter1", name);
        bus.set_now(target("PairableTimeout"), open.as_secs() as u32)?;
        bus.set_now(target("Pairable"), true)
    }

    /// Put Pairable back as it was, and no longer visible.
    pub(super) fn close_pairing_window(&mut self) {
        self.hide();
        let Some((adapter, pairable, timeout)) = self.pairing.window.take() else {
            return;
        };
        let (Some(owner), Some(bus)) = (self.world.bluez.clone(), self.bus.as_ref()) else {
            return;
        };
        let target = |name| (owner.as_str(), adapter.as_str(), "org.bluez.Adapter1", name);
        let _ = bus.set_now(target("Pairable"), pairable);
        let _ = bus.set_now(target("PairableTimeout"), timeout);
    }
}
