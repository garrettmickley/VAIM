mod about;
mod auth;
mod away;
mod buddy_icons;
mod groups;
#[cfg(test)]
mod invite_retry_tests;
mod links;
mod updates;
use crate::model::Style;
use crate::vault::Vault;
use crate::{
    classic::*,
    icon_transfer::{self, IconTransfers},
    model::*,
    network::{Event, Link, PRESENCE_INTERVAL},
};
use auth::{Form, Page};
use away::AwayDraft;
use buddy_icons::{IconTextures, ProfileDraft};
use eframe::egui::*;
use groups::GroupForm;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    time::{Duration, Instant},
};

const INVITE_RETRY_INTERVAL: Duration = Duration::from_secs(60);
const PRESENCE_TIMEOUT: Duration = Duration::from_secs(65);
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(30);
const RESEND_AFTER: Duration = Duration::from_secs(12);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

// Transcript lines stay in place until this buddy's session is cleared.
// Keep only a reference to the original attempt, never a second transcript.
struct ReceiptCheck {
    started: Instant,
    buddy: String,
    line: usize,
}

struct Live {
    seen: Instant,
    away: Option<AwayMessage>,
    profile: String,
    style: Style,
    icon: usize,
    show_icon: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Delivery {
    Sending(Instant),
    Delivered,
    Unconfirmed,
}
impl Delivery {
    fn current(self, now: Instant) -> Self {
        match self {
            Self::Sending(start) if now.duration_since(start) >= DELIVERY_TIMEOUT => {
                Self::Unconfirmed
            }
            other => other,
        }
    }
}
struct Line {
    note: Note,
    links: Vec<links::WebLink>,
    mine: bool,
    delivery: Delivery,
}
#[derive(Default)]
struct Chat {
    open: bool,
    unread: bool,
    draft: String,
    lines: Vec<Line>,
}
fn im_viewport_id(peer: &str) -> ViewportId {
    ViewportId::from_hash_of(("im", peer))
}
#[derive(Clone, Copy, PartialEq)]
enum BuddyAction {
    Remove,
    Block,
}
impl BuddyAction {
    fn title(self) -> &'static str {
        match self {
            Self::Remove => "Remove Buddy",
            Self::Block => "Block Buddy",
        }
    }
}
#[derive(Clone, PartialEq)]
enum Dialog {
    Away,
    Profile,
    Info,
    Groups(GroupForm),
    ConfirmBuddy(BuddyAction, String),
    Blocked,
    About,
}
pub struct App {
    updates: updates::Updates,
    path: PathBuf,
    prefs: Settings,
    profile_draft: Option<ProfileDraft>,
    icon_transfers: IconTransfers,
    icon_textures: IconTextures,
    vault: Option<Vault>,
    auth: Form,
    locked: bool,
    legacy: bool,
    setup_list: bool,
    demo: bool,
    signed: bool,
    link: Option<Link>,
    me: Option<Card>,
    status: String,
    peer_count: Option<u64>,
    live: BTreeMap<String, Live>,
    chats: BTreeMap<String, Chat>,
    away: Option<AwayMessage>,
    away_saved_name: Option<String>,
    away_draft: Option<AwayDraft>,
    replied: BTreeSet<String>,
    selected: String,
    dialog: Option<Dialog>,
    invite: String,
    issue: String,
    next_ping: Instant,
    invite_retries: VecDeque<(Instant, String)>,
    receipt_checks: VecDeque<ReceiptCheck>,
    announced: BTreeSet<String>,
    closing: Option<Instant>,
    window_title: String,
    quiet_until: Instant,
    #[cfg(test)]
    tones: std::cell::Cell<usize>,
}
impl App {
    pub fn new(path: PathBuf, prefs: Settings) -> Self {
        Self {
            updates: Default::default(),
            path,
            prefs,
            profile_draft: None,
            icon_transfers: IconTransfers::default(),
            icon_textures: IconTextures::default(),
            vault: None,
            auth: Form::default(),
            locked: false,
            legacy: false,
            setup_list: false,
            demo: false,
            signed: false,
            link: None,
            me: None,
            status: String::new(),
            peer_count: None,
            live: Default::default(),
            chats: Default::default(),
            away: None,
            away_saved_name: None,
            away_draft: None,
            replied: Default::default(),
            selected: String::new(),
            dialog: None,
            invite: String::new(),
            issue: String::new(),
            next_ping: Instant::now() + PRESENCE_INTERVAL,
            invite_retries: VecDeque::new(),
            receipt_checks: VecDeque::new(),
            announced: Default::default(),
            closing: None,
            window_title: String::new(),
            quiet_until: Instant::now(),
            #[cfg(test)]
            tones: Default::default(),
        }
    }
    pub fn preview(&mut self) {
        self.demo = true;
        self.auth.page = Page::Unlock;
        self.prefs.name = "nightowl".into();
        self.prefs.muted = true;
        for (name, group) in [
            ("cassetteKid", "Buddies"),
            ("paperSatellite", "Buddies"),
            ("pixelPilot", "School"),
        ] {
            let card = Identity::default().card(
                format!("VLD0:{}", encode(&rand::random::<[u8; 32]>())),
                name.into(),
            );
            self.prefs.add(card, group, true).unwrap();
        }
        self.start(None);
    }
    fn start_preview(&mut self) {
        self.status = "Local demo".into();
        self.me = Some(
            self.prefs
                .identity
                .card(String::new(), self.prefs.name.clone()),
        );
        for (id, b) in &self.prefs.buddies {
            if b.card.name == "pixelPilot" {
                continue;
            }
            self.live.insert(
                id.clone(),
                Live {
                    seen: Instant::now(),
                    away: (b.card.name == "paperSatellite").then(|| AwayMessage {
                        text: "Making a mixtape. Back after side B.".into(),
                        style: Style {
                            italic: true,
                            color: 2,
                            ..Default::default()
                        },
                    }),
                    profile: "Usually here after school.".into(),
                    style: Default::default(),
                    icon: 0,
                    show_icon: false,
                },
            );
        }
    }
    fn save_profile(&self) -> anyhow::Result<()> {
        if self.demo {
            return Ok(());
        }
        self.vault
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Unlock your profile first"))?
            .save(&self.path, &self.prefs)
    }
    fn persist(&mut self) {
        if let Err(e) = self.save_profile() {
            self.issue = format!("Could not save your settings: {e}");
        }
    }
    fn start(&mut self, ctx: Option<&Context>) {
        self.prefs.name = self.prefs.name.trim().into();
        if self.prefs.name.is_empty() || self.prefs.name.len() > 64 {
            self.issue = "Choose a screen name of 1–64 bytes.".into();
            return;
        }
        if let Err(e) = self.save_profile() {
            self.issue = e.to_string();
            return;
        }
        self.issue.clear();
        self.signed = true;
        if self.demo {
            self.start_preview();
            return;
        }
        self.status = "Connecting to Veilid…".into();
        self.link = Some(Link::start(
            self.path.parent().unwrap().into(),
            self.prefs.identity.clone(),
            self.prefs.name.clone(),
            self.prefs.address_owner.clone(),
            ctx.cloned(),
        ));
    }
    fn stop(&mut self) {
        self.broadcast(Body::Bye);
        if let Some(l) = &mut self.link {
            l.stop();
        }
        self.me = None;
        self.peer_count = None;
        self.invite_retries.clear();
        self.receipt_checks.clear();
        self.live.clear();
        self.icon_transfers.clear();
        self.icon_textures.clear();
        self.profile_draft = None;
        self.chats.clear();
        self.announced.clear();
        self.replied.clear();
        self.away = None;
        self.away_saved_name = None;
        self.away_draft = None;
        self.signed = false;
        self.selected.clear();
        self.dialog = None;
        self.issue.clear();
        self.invite.clear();
        self.vault = None;
        self.auth = Form::default();
        self.locked = false;
        if !self.demo {
            self.prefs = Settings::default();
        }
    }
    fn send(&self, id: &str, body: Body) -> bool {
        self.me.is_some()
            && self
                .link
                .as_ref()
                .zip(self.prefs.buddies.get(id))
                .is_some_and(|(link, peer)| link.send(&peer.card, body))
    }
    fn resend(&self, id: &str, body: Body) -> bool {
        self.me.is_some()
            && self
                .link
                .as_ref()
                .zip(self.prefs.buddies.get(id))
                .is_some_and(|(link, buddy)| buddy.accepted && link.resend(&buddy.card, body))
    }
    fn send_note(&self, id: &str, note: &Note, retry: bool) -> Delivery {
        let start = Instant::now();
        if self.demo {
            Delivery::Delivered
        } else {
            let body = Body::Chat(note.clone());
            let sent = if retry {
                self.resend(id, body)
            } else {
                self.send(id, body)
            };
            if sent {
                Delivery::Sending(start)
            } else {
                Delivery::Unconfirmed
            }
        }
    }
    fn retry(&mut self, id: &str, note: Note) {
        if let Some(index) = self.chats.get(id).and_then(|chat| {
            chat.lines
                .iter()
                .position(|l| l.mine && l.note.id == note.id && l.delivery != Delivery::Delivered)
        }) {
            let delivery = self.send_note(id, &note, true);
            self.chats.get_mut(id).unwrap().lines[index].delivery = delivery;
        }
    }
    fn check_receipts(&mut self, now: Instant) {
        while self
            .receipt_checks
            .front()
            .is_some_and(|check| now >= check.started + RESEND_AFTER)
        {
            let check = self.receipt_checks.pop_front().unwrap();
            if now >= check.started + DELIVERY_TIMEOUT || !self.live.contains_key(&check.buddy) {
                continue;
            }
            if let Some(line) = self
                .chats
                .get(&check.buddy)
                .and_then(|chat| chat.lines.get(check.line))
            {
                if line.delivery == Delivery::Sending(check.started) {
                    // One retry only. Keep the original deadline for manual Retry.
                    self.resend(&check.buddy, Body::Chat(line.note.clone()));
                }
            }
        }
    }
    fn presence(&self) -> Body {
        Body::Presence {
            away: self.away.as_ref().map(|message| message.text.clone()),
            away_style: self.away.as_ref().map(|message| message.style.clone()),
            profile: self.prefs.profile.clone(),
            style: self.prefs.profile_style.clone(),
            icon: self.prefs.icon,
            show_icon: self.prefs.show_icon,
            icon_hash: icon_transfer::stored_hash(self.prefs.published_custom_icon()),
        }
    }
    fn peer_icon_bytes(&self, id: &str) -> Option<&[u8]> {
        let live = self.live.get(id)?;
        if !live.show_icon {
            return None;
        }
        if self.icon_transfers.has_custom(id) {
            self.icon_transfers.icon(id)
        } else {
            Some(crate::buddy_icons::bundled(live.icon).bytes)
        }
    }
    fn broadcast(&self, b: Body) {
        for (id, p) in &self.prefs.buddies {
            if p.accepted {
                self.send(id, b.clone());
            }
        }
    }
    fn tone(&self, f: f32) {
        #[cfg(test)]
        self.tones.set(self.tones.get() + 1);
        if !self.prefs.muted {
            sound(f);
        }
    }
    fn poll(&mut self) {
        if self.demo {
            return;
        }
        while let Some(e) = self.link.as_ref().and_then(|l| l.events.try_recv().ok()) {
            match e {
                Event::Stopped(s) => {
                    self.link = None;
                    if self.signed {
                        self.stop();
                        self.issue = format!("Connection closed. {s}");
                    }
                    break;
                }
                _ if !self.signed => (),
                Event::Online(c, address) => {
                    if self.prefs.address_owner.as_ref() != Some(&address) {
                        self.prefs.address_owner = Some(address);
                        self.persist();
                    }
                    self.me = Some(c);
                    self.status = "Online".into();
                    self.quiet_until = Instant::now() + Duration::from_secs(30);
                    self.reset_buddy_timers(Instant::now());
                }
                Event::PeerCount(count) => self.peer_count = Some(count),
                Event::Offline(s) => {
                    self.me = None;
                    self.receipt_checks.clear();
                    self.live.clear();
                    self.icon_transfers.clear();
                    self.icon_textures.clear();
                    self.status = s;
                }
                Event::SendFailed(peer, id, when) => {
                    if let Some(line) = self
                        .chats
                        .get_mut(&peer)
                        .and_then(|chat| chat.lines.iter_mut().find(|l| l.mine && l.note.id == id))
                    {
                        if matches!(line.delivery, Delivery::Sending(start) if start <= when) {
                            line.delivery = Delivery::Unconfirmed;
                        }
                    }
                }
                Event::Incoming(p) => self.receive(p),
            }
        }
        let now = Instant::now();
        self.update_buddy_timers(now);
        let previous_live_count = self.live.len();
        self.live
            .retain(|_, l| now.duration_since(l.seen) < PRESENCE_TIMEOUT);
        if self.live.len() != previous_live_count {
            self.icon_transfers.retain(|id| self.live.contains_key(id));
        }
        self.check_receipts(now);
    }
    fn next_buddy_deadline(&self) -> Option<Instant> {
        if self.demo || self.me.is_none() {
            return None;
        }
        let ping = self
            .prefs
            .buddies
            .values()
            .any(|buddy| buddy.accepted)
            .then_some(self.next_ping);
        ping.into_iter()
            .chain(self.invite_retries.front().map(|(due, _)| *due))
            .chain(
                self.receipt_checks
                    .front()
                    .map(|check| check.started + RESEND_AFTER),
            )
            .chain(
                self.live
                    .values()
                    .map(|buddy| buddy.seen + PRESENCE_TIMEOUT),
            )
            .min()
    }
    fn reset_buddy_timers(&mut self, now: Instant) {
        self.next_ping = now;
        self.invite_retries.clear();
        for (id, buddy) in &self.prefs.buddies {
            if !buddy.accepted {
                self.invite_retries.push_back((now, id.clone()));
            }
        }
    }
    fn send_buddy_request(&mut self, id: String, now: Instant) {
        self.send(&id, Body::Request);
        self.invite_retries
            .push_back((now + INVITE_RETRY_INTERVAL, id));
    }
    fn update_buddy_timers(&mut self, now: Instant) {
        if self.me.is_none() {
            return;
        }
        if now >= self.next_ping {
            self.broadcast(Body::Ping);
            self.next_ping = now + PRESENCE_INTERVAL;
        }
        // Every retry uses the same interval, so new deadlines belong at the back.
        while let Some((due, _)) = self.invite_retries.front() {
            if *due > now {
                break;
            }
            let (_, id) = self.invite_retries.pop_front().unwrap();
            if self
                .prefs
                .buddies
                .get(&id)
                .is_some_and(|buddy| !buddy.accepted)
            {
                self.send_buddy_request(id, now);
            }
        }
    }
    fn receive(&mut self, p: Packet) {
        let id = p.from.id.clone();
        if self.prefs.blocked.contains(&id) || self.me.as_ref().is_none_or(|c| c.id == id) {
            return;
        }
        let peer = self.prefs.buddies.get(&id);
        if let Some(b) = peer {
            if b.card.encryption != p.from.encryption || b.card.record != p.from.record {
                return;
            }
        }
        match p.body {
            Body::Request => {
                if peer.is_some() {
                    if !peer.unwrap().accepted {
                        self.prefs.buddies.get_mut(&id).unwrap().accepted = true;
                        self.persist();
                    }
                    self.send(&id, Body::Accept);
                    self.send(&id, self.presence());
                } else if !self.prefs.requests.contains_key(&id) && self.prefs.requests.len() < 100
                {
                    self.prefs.requests.insert(id, p.from);
                    self.persist();
                }
            }
            Body::Accept if peer.is_some() => {
                if !peer.unwrap().accepted {
                    self.prefs.buddies.get_mut(&id).unwrap().accepted = true;
                    self.persist();
                }
                self.send(&id, self.presence());
            }
            _ if peer.is_none_or(|b| !b.accepted) => (),
            Body::Ping => {
                self.send(&id, self.presence());
            }
            Body::Presence {
                away,
                away_style,
                profile,
                style,
                icon,
                show_icon,
                icon_hash,
            } => {
                if self.prefs.buddies[&id].card.name != p.from.name {
                    self.prefs.buddies.get_mut(&id).unwrap().card.name = p.from.name;
                    self.persist();
                }
                self.live.insert(
                    id.clone(),
                    Live {
                        away: away.map(|text| AwayMessage {
                            text,
                            style: away_style.unwrap_or_default(),
                        }),
                        profile,
                        style,
                        icon,
                        show_icon,
                        seen: Instant::now(),
                    },
                );
                if let Some(request) = self.icon_transfers.advertise(
                    &id,
                    icon_hash.as_deref().filter(|_| show_icon),
                    Instant::now(),
                ) {
                    self.send(&id, request);
                }
                if self.announced.insert(id) && Instant::now() > self.quiet_until {
                    self.tone(440.);
                }
            }
            Body::IconRequest(hash) => {
                if let Some(reply) = icon_transfer::reply(&hash, self.prefs.published_custom_icon())
                {
                    self.send(&id, reply);
                }
            }
            Body::IconData { hash, data } => {
                self.icon_transfers.receive(&id, &hash, &data);
            }
            Body::Chat(n) => {
                let chat = self.chats.entry(id.clone()).or_default();
                let new = !chat.lines.iter().any(|l| !l.mine && l.note.id == n.id);
                if new {
                    chat.open = true;
                    chat.unread = true;
                    chat.lines.push(Line {
                        links: links::find(&n.text),
                        note: n.clone(),
                        mine: false,
                        delivery: Delivery::Delivered,
                    });
                    self.tone(670.);
                }
                if new {
                    self.send(&id, Body::Ack(n.id));
                } else {
                    self.resend(&id, Body::Ack(n.id));
                }
                if new && !n.auto {
                    if let Some(message) = &self.away {
                        if self.replied.insert(id.clone()) {
                            self.post_note(&id, message.clone().into_auto_reply());
                        }
                    }
                }
            }
            Body::Ack(ack) => {
                if let Some(l) = self
                    .chats
                    .get_mut(&id)
                    .and_then(|c| c.lines.iter_mut().find(|l| l.mine && l.note.id == ack))
                {
                    l.delivery = Delivery::Delivered;
                }
            }
            Body::Bye => {
                self.receipt_checks.retain(|check| check.buddy != id);
                self.icon_transfers.forget(&id);
                self.announced.remove(&id);
                if self.live.remove(&id).is_some() {
                    self.tone(290.);
                }
            }
            _ => (),
        }
    }
    fn post_note(&mut self, id: &str, note: Note) {
        let delivery = self.send_note(id, &note, false);
        let chat = self.chats.entry(id.into()).or_default();
        if let Delivery::Sending(started) = delivery {
            self.receipt_checks.push_back(ReceiptCheck {
                started,
                buddy: id.into(),
                line: chat.lines.len(),
            });
        }
        chat.lines.push(Line {
            links: links::find(&note.text),
            note,
            mine: true,
            delivery,
        });
    }
    fn post(&mut self, id: &str, text: String) {
        self.post_note(
            id,
            Note {
                id: token(),
                text,
                style: self.prefs.style.clone(),
                auto: false,
            },
        );
        if self.demo {
            let reply = match self.live.get(id).and_then(|buddy| buddy.away.as_ref()) {
                Some(away) => {
                    // The demo buddy stays away for this entire session.
                    if self.chats[id]
                        .lines
                        .iter()
                        .any(|line| !line.mine && line.note.auto)
                    {
                        return;
                    }
                    away.clone()
                }
                None => AwayMessage {
                    text: "hey! this is the local VAIM demo.".into(),
                    ..Default::default()
                },
            };
            self.receive(Packet {
                from: self.prefs.buddies[id].card.clone(),
                body: Body::Chat(reply.into_auto_reply()),
            });
        }
    }
    fn open_chat(&mut self, ctx: &Context) {
        if self
            .prefs
            .buddies
            .get(&self.selected)
            .is_some_and(|b| b.accepted)
        {
            let chat = self.chats.entry(self.selected.clone()).or_default();
            if chat.open {
                // A minimized IM is still open. macOS doesn't reliably report the
                // minimized flag, so always restore before asking for focus.
                let id = im_viewport_id(&self.selected);
                ctx.send_viewport_cmd_to(id, ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
                // On Wayland winit routes activation through the attention request.
                #[cfg(target_os = "linux")]
                if std::env::var_os("WAYLAND_DISPLAY").is_some()
                    || std::env::var_os("WAYLAND_SOCKET").is_some()
                {
                    ctx.send_viewport_cmd_to(
                        id,
                        ViewportCommand::RequestUserAttention(UserAttentionType::Informational),
                    );
                }
            }
            chat.open = true;
        }
    }
    fn confirm_buddy_action(&mut self, action: BuddyAction, id: String) {
        self.issue.clear();
        self.dialog = Some(Dialog::ConfirmBuddy(action, id));
    }
    fn apply_buddy_action(
        &mut self,
        action: BuddyAction,
        id: &str,
        ctx: &Context,
    ) -> anyhow::Result<()> {
        let buddy = self.prefs.buddies.remove(id);
        if action == BuddyAction::Remove && buddy.is_none() {
            return Ok(());
        }
        let request = self.prefs.requests.remove(id);
        if action == BuddyAction::Block {
            let Some(card) = buddy.as_ref().map(|b| &b.card).or(request.as_ref()) else {
                return Ok(());
            };
            self.prefs.blocked.insert(id.into());
            self.prefs
                .blocked_names
                .insert(id.into(), card.name.clone());
        }
        if let Err(error) = self.save_profile() {
            if action == BuddyAction::Block {
                self.prefs.blocked.remove(id);
                self.prefs.blocked_names.remove(id);
            }
            if let Some(buddy) = buddy {
                self.prefs.buddies.insert(id.into(), buddy);
            }
            if let Some(request) = request {
                self.prefs.requests.insert(id.into(), request);
            }
            return Err(error);
        }
        if let (Some(link), Some(buddy)) = (&self.link, buddy) {
            if self.me.is_some() && (buddy.accepted || action == BuddyAction::Block) {
                link.send(&buddy.card, Body::Bye);
            }
        }
        self.clear_buddy_session(id);
        ctx.data_mut(|data| data.remove::<text_edit::TextEditState>(buddy_icons::editor_id(id)));
        Ok(())
    }
    fn unblock(&mut self, id: &str) -> anyhow::Result<()> {
        if self.prefs.blocked.remove(id) {
            let name = self.prefs.blocked_names.remove(id);
            if let Err(error) = self.save_profile() {
                self.prefs.blocked.insert(id.into());
                if let Some(name) = name {
                    self.prefs.blocked_names.insert(id.into(), name);
                }
                return Err(error);
            }
        }
        Ok(())
    }
    fn clear_buddy_session(&mut self, id: &str) {
        self.invite_retries.retain(|(_, peer)| peer != id);
        self.receipt_checks.retain(|check| check.buddy != id);
        self.live.remove(id);
        self.icon_transfers.forget(id);
        self.chats.remove(id);
        self.announced.remove(id);
        self.replied.remove(id);
        if self.selected == id {
            self.selected.clear();
        }
    }
    fn list(&mut self, ui: &mut Ui) {
        MenuBar::new().ui(ui, |ui| {
            ui.menu_button("My VAIM", |ui| {
                for (title, d) in [
                    ("Edit Profile…", Dialog::Profile),
                    ("Away Message…", Dialog::Away),
                    ("Blocked Buddies…", Dialog::Blocked),
                ] {
                    if ui.button(title).clicked() {
                        if self.dialog.as_ref() != Some(&d) {
                            match d {
                                Dialog::Profile => self.begin_profile_edit(),
                                Dialog::Away => self.begin_away_edit(),
                                _ => (),
                            }
                        }
                        self.dialog = Some(d);
                        ui.close();
                    }
                }
                if !self.demo {
                    if ui.button("Back Up Profile…").clicked() {
                        ui.close();
                        if self.prefs.address_owner.is_none() {
                            self.issue = "Wait for VAIM to come online once before making your first backup.".into();
                        } else if let Some(path) = rfd::FileDialog::new()
                            .add_filter("VAIM backup", &["vaimbackup"])
                            .set_file_name("VAIM Profile.vaimbackup")
                            .save_file()
                        {
                            if let Some(vault) = &self.vault {
                                self.issue = match vault.export_backup(&path, &self.prefs) {
                                    Ok(()) => format!("Encrypted backup saved to {}.", path.display()),
                                    Err(e) => e.to_string(),
                                };
                            }
                        }
                    }
                    if ui.button("Lock VAIM").clicked() {
                        self.lock_session();
                        ui.close();
                    }
                    if ui.button("Change Password…").clicked() {
                        self.auth.page = Page::Change;
                        ui.close();
                    }
                }
                if ui.checkbox(&mut self.prefs.muted, "Mute sounds").changed() {
                    self.persist();
                }
                if !self.demo && ui.button("Check for updates…").clicked() {
                    self.updates.check_now();
                    ui.ctx().request_repaint_of(ViewportId::ROOT);
                    ui.close();
                }
                if ui.button("About VAIM…").clicked() {
                    self.dialog = Some(Dialog::About);
                    ui.close();
                }
                if ui.button("Sign Off").clicked() {
                    self.stop();
                    ui.close();
                }
            });
            ui.menu_button("People", |ui| {
                if ui.button("Add Buddy…").clicked() {
                    self.open_group_form(GroupForm::add());
                    ui.close();
                }
                ui.add_enabled_ui(self.prefs.buddies.contains_key(&self.selected), |ui| {
                    if ui.button("Get Info").clicked() {
                        self.dialog = Some(Dialog::Info);
                        ui.close();
                    }
                    if ui.button("Move to Group…").clicked() {
                        self.begin_move_buddy();
                        ui.close();
                    }
                    if ui.button("Remove Buddy…").clicked() {
                        self.confirm_buddy_action(BuddyAction::Remove, self.selected.clone());
                        ui.close();
                    }
                });
            });
        });
        banner(ui, false);
        ui.horizontal_wrapped(|ui| {
            ui.strong(&self.prefs.name);
            ui.label(if self.away.is_some() {
                "• Away"
            } else {
                "•"
            });
            ui.label(&self.status);
            if let Some(count) = self.peer_count {
                let noun = if count == 1 { "peer" } else { "peers" };
                ui.label(format!("· {count} {noun}"))
                    .on_hover_text("Veilid network peers your app can currently see.");
            }
        });
        if let Some((id, card)) = self
            .prefs
            .requests
            .first_key_value()
            .map(|(i, c)| (i.clone(), c.clone()))
        {
            ui.label(format!("{} wants to add you.", card.name));
            ui.horizontal(|ui| {
                if ui.button("Accept").clicked() {
                    let _ = self.prefs.add(card, DEFAULT_GROUP, true);
                    self.prefs.requests.remove(&id);
                    self.persist();
                    self.send(&id, Body::Accept);
                    self.send(&id, self.presence());
                }
                if ui.button("Block").clicked() {
                    self.confirm_buddy_action(BuddyAction::Block, id.clone());
                }
            });
        }
        let mut groups: BTreeMap<String, Vec<(String, String, bool)>> = BTreeMap::new();
        groups.entry(DEFAULT_GROUP.into()).or_default();
        for name in &self.prefs.groups {
            groups.entry(name.clone()).or_default();
        }
        for (id, b) in &self.prefs.buddies {
            groups.entry(b.group.clone()).or_default().push((
                id.clone(),
                b.card.name.clone(),
                b.accepted,
            ));
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.setup_list, false, "Online");
            ui.selectable_value(&mut self.setup_list, true, "List Setup");
        });
        let mut list_frame = paper();
        list_frame.inner_margin.right = 0;
        list_frame.show(ui, |ui| {
            // Keep the expanded scrollbar clear of long buddy names.
            let scroll = &mut ui.spacing_mut().scroll;
            scroll.floating_allocated_width = scroll.bar_width;
            let controls_height = if self.setup_list { 110. } else { 77. };
            let height = (ui.available_height() - controls_height).max(80.);
            let list = ScrollArea::vertical().auto_shrink([false, false]);
            list.max_height(height).show(ui, |ui| {
                if !self.setup_list && !self.demo && self.prefs.requests.is_empty() {
                    self.first_buddy_help(ui);
                }
                for (g, mut rows) in groups {
                    rows.sort_by_cached_key(|r| r.1.to_lowercase());
                    let online = rows.iter().filter(|r| self.live.contains_key(&r.0)).count();
                    CollapsingHeader::new(
                        RichText::new(format!("{g} ({online}/{})", rows.len()))
                            .family(bold_family(false)),
                    )
                    .id_salt(("group", g))
                    .default_open(true)
                    .show(ui, |ui| {
                        for (id, name, accepted) in rows {
                            let live = self.live.get(&id);
                            let status = match live {
                                Some(l) if l.away.is_some() => "Away",
                                Some(_) => "Online",
                                None if !accepted => "Pending",
                                None => "Offline",
                            };
                            let r = ui
                                .horizontal(|ui| {
                                    buddy_mark(ui, status);
                                    let label = if accepted {
                                        name
                                    } else {
                                        format!("Waiting for {name} to accept")
                                    };
                                    let mut label = RichText::new(label).color(if live.is_some() {
                                        INK
                                    } else {
                                        Color32::DARK_GRAY
                                    });
                                    if self.chats.get(&id).is_some_and(|chat| chat.unread) {
                                        unread_envelope(ui);
                                        label = label.family(bold_family(false));
                                    }
                                    ui.add(Button::selectable(self.selected == id, label).wrap())
                                        .on_hover_text(status)
                                })
                                .inner;
                            if r.clicked() || r.gained_focus() {
                                self.selected = id.clone();
                            }
                            if r.double_clicked()
                                || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                            {
                                self.selected = id.clone();
                                if self.setup_list {
                                    self.begin_move_buddy();
                                } else {
                                    self.open_chat(ui.ctx());
                                }
                            }
                            r.context_menu(|ui| {
                                self.selected = id.clone();
                                if ui.button("Send IM").clicked() {
                                    self.open_chat(ui.ctx());
                                    ui.close();
                                }
                                if ui.button("Get Info").clicked() {
                                    self.dialog = Some(Dialog::Info);
                                    ui.close();
                                }
                                if ui.button("Move to Group…").clicked() {
                                    self.begin_move_buddy();
                                    ui.close();
                                }
                                if ui.button("Remove Buddy…").clicked() {
                                    self.confirm_buddy_action(BuddyAction::Remove, id.clone());
                                    ui.close();
                                }
                                if ui.button("Block Buddy…").clicked() {
                                    self.confirm_buddy_action(BuddyAction::Block, id.clone());
                                    ui.close();
                                }
                            });
                        }
                    });
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let selected = self.prefs.buddies.get(&self.selected).map(|b| b.accepted);
            if self.setup_list {
                if ui.button("Add Buddy…").clicked() {
                    self.open_group_form(GroupForm::add());
                }
                if ui
                    .add_enabled(selected.is_some(), Button::new("Move to Group…"))
                    .clicked()
                {
                    self.begin_move_buddy();
                }
                if ui
                    .add_enabled(selected.is_some(), Button::new("Remove Buddy…"))
                    .clicked()
                {
                    self.confirm_buddy_action(BuddyAction::Remove, self.selected.clone());
                }
                if ui.button("Create Group…").clicked() {
                    self.open_group_form(GroupForm::Create(String::new()));
                }
                if ui
                    .add_enabled(!self.prefs.groups.is_empty(), Button::new("Delete Group…"))
                    .clicked()
                {
                    if let Some(first) = self.prefs.groups.first() {
                        self.open_group_form(GroupForm::Delete(first.clone()));
                    }
                }
            } else {
                let accepted = selected == Some(true);
                if tool_button(ui, "IM", accepted).clicked() {
                    self.open_chat(ui.ctx());
                }
                if tool_button(ui, "Get Info", accepted).clicked() {
                    self.dialog = Some(Dialog::Info);
                }
                if tool_button(ui, "Add Buddy", true).clicked() {
                    self.open_group_form(GroupForm::add());
                }
            }
        });
        if self.away.is_some() {
            if ui.button("I’m Back").clicked() {
                self.return_from_away();
            }
        } else if ui.button("Away…").clicked() && self.dialog != Some(Dialog::Away) {
            self.begin_away_edit();
        }
    }
    fn dialog(&mut self, ctx: &Context) {
        if self.dialog != Some(Dialog::Away) {
            self.away_draft = None;
        }
        let Some(mut dialog) = self.dialog.clone() else {
            return;
        };
        let title = match dialog {
            Dialog::Groups(ref form) => form.title(),
            Dialog::Away => "Away Message",
            Dialog::Profile => "Edit Profile",
            Dialog::Info => "Buddy Info",
            Dialog::ConfirmBuddy(action, _) => action.title(),
            Dialog::Blocked => "Blocked Buddies",
            Dialog::About => "About VAIM",
        };
        let mut viewport = crate::vaim_viewport().with_title(format!("VAIM — {title}"));
        viewport = if dialog == Dialog::Profile {
            viewport
                .with_inner_size([355., 315.])
                .with_min_inner_size([320., 240.])
        } else if dialog == Dialog::Away {
            viewport
                .with_inner_size([385., 350.])
                .with_min_inner_size([320., 240.])
        } else {
            viewport.with_inner_size([355., 315.])
        };
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of(("dialog", title)),
            viewport,
            |ctx, _| {
                if ctx.input(|i| i.viewport().close_requested()) {
                    if dialog == Dialog::Profile {
                        self.cancel_profile_edit();
                    } else {
                        self.dialog = None;
                        self.away_draft = None;
                    }
                    return;
                }
                CentralPanel::default().show(ctx, |ui| {
                    ui.heading(title);
                    ui.separator();
                    match &mut dialog {
                        Dialog::Groups(form) => {
                            ScrollArea::vertical().show(ui, |ui| {
                                self.group_dialog_ui(ui, form);
                                if !self.issue.is_empty() {
                                    ui.label(&self.issue);
                                }
                            });
                            return;
                        }
                        Dialog::Profile => self.edit_profile_ui(ui),
                        Dialog::Info => {
                            ScrollArea::vertical().show(ui, |ui| self.buddy_info_ui(ui));
                        }
                        Dialog::ConfirmBuddy(action, id) => {
                            let buddy = self.prefs.buddies.get(id.as_str());
                            let request = self.prefs.requests.get(id.as_str());
                            match (*action, buddy, request) {
                                (BuddyAction::Remove, Some(buddy), _) => {
                                    ui.label(format!("Remove {} from your Buddy List?", buddy.card.name));
                                    ui.label("This clears your conversation and draft with them. You can add them again using their invite.");
                                }
                                (BuddyAction::Block, Some(buddy), _) => {
                                    ui.label(format!("Block {}?", buddy.card.name));
                                    ui.label("This removes them from your Buddy List, clears your conversation and draft with them, and blocks future contact.");
                                }
                                (BuddyAction::Block, None, Some(card)) => {
                                    ui.label(format!("Block {}?", card.name));
                                    ui.label("This dismisses their buddy request and blocks future contact.");
                                }
                                _ => {
                                    self.dialog = None;
                                    return;
                                }
                            }
                            ui.horizontal(|ui| {
                                if ui.button("Cancel").clicked() {
                                    self.dialog = None;
                                    self.issue.clear();
                                }
                                if ui.button(action.title()).clicked() {
                                    match self.apply_buddy_action(*action, id, ctx) {
                                        Ok(()) => {
                                            self.issue.clear();
                                            self.dialog = None;
                                        }
                                        Err(error) => {
                                            self.issue = format!("Could not save your Buddy List: {error}");
                                        }
                                    }
                                }
                            });
                        }
                        Dialog::Away => self.away_editor_ui(ui),
                        Dialog::About => {
                            ScrollArea::vertical().show(ui, about::contents);
                            return;
                        }
                        Dialog::Blocked => {
                            ScrollArea::vertical().show(ui, |ui| {
                                for id in self.prefs.blocked.clone() {
                                    ui.push_id(&id, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            if let Some(name) = self.prefs.blocked_names.get(&id) {
                                                ui.label(name);
                                            }
                                            ui.monospace(id.get(..8).unwrap_or(&id));
                                            if ui.button("Unblock").clicked() {
                                                match self.unblock(&id) {
                                                    Ok(()) => self.issue.clear(),
                                                    Err(error) => {
                                                        self.issue = format!("Could not unblock buddy: {error}");
                                                    }
                                                }
                                            }
                                        });
                                    });
                                }
                            });
                            if self.prefs.blocked.is_empty() {
                                ui.label("No blocked buddies.");
                            }
                        }
                    }
                    if !self.issue.is_empty() {
                        ui.label(&self.issue);
                    }
                });
            },
        );
    }
    fn windows(&mut self, ctx: &Context) {
        let now = Instant::now();
        let mut first_unconfirmed_at: Option<Instant> = None;
        let ids: Vec<_> = self
            .chats
            .iter()
            .filter(|(_, c)| c.open)
            .map(|(i, _)| i.clone())
            .collect();
        for id in ids {
            let Some(peer) = self.prefs.buddies.get(&id) else {
                continue;
            };
            let name = peer.card.name.clone();
            let online = self.me.is_some() && self.live.contains_key(&id);
            let icon = self
                .peer_icon_bytes(&id)
                .and_then(|bytes| self.icon_textures.frame(ctx, bytes, true));
            let mut outgoing = None;
            let mut retry = None;
            let mut changed = false;
            let chat = self.chats.get_mut(&id).unwrap();
            ctx.show_viewport_immediate(
                im_viewport_id(&id),
                crate::vaim_viewport()
                    .with_title(format!("{name} — Instant Message"))
                    .with_inner_size([475., 370.])
                    .with_min_inner_size([340., 285.]),
                |ctx, _| {
                    if ctx.input(|i| i.viewport().close_requested()) {
                        chat.open = false;
                        return;
                    }
                    if ctx.input(|i| {
                        i.viewport().focused == Some(true) && i.viewport().minimized != Some(true)
                    }) {
                        chat.unread = false;
                    }
                    // Keep room for the buddy header and conversation even at the largest drag.
                    let max_controls = (ctx.available_rect().height() - 100.).max(140.);
                    TopBottomPanel::bottom(Id::new(("im-controls", &id)))
                        .frame(Frame::central_panel(&ctx.style()))
                        .resizable(true)
                        .default_height(176.)
                        .height_range(140.0..=max_controls)
                        .show(ctx, |ui| {
                            ui.set_min_height(ui.available_height());
                            // Mark the draggable edge just above the formatting toolbar.
                            let grip = ui.max_rect().center_top() - vec2(0., 6.);
                            ui.painter().rect_filled(
                                Rect::from_center_size(grip, vec2(36., 3.)),
                                1.,
                                Color32::GRAY,
                            );
                            changed |= style_picker(ui, &mut self.prefs.style);
                            let footer_height = ui.spacing().interact_size.y
                                + ui.text_style_height(&TextStyle::Small).ceil()
                                + 2. * ui.spacing().item_spacing.y;
                            let editor_height = (ui.available_height() - footer_height).max(50.);
                            let response = buddy_icons::composer(
                                ui,
                                &id,
                                &mut chat.draft,
                                icon.as_ref(),
                                editor_height,
                            );
                            if chat.lines.is_empty()
                                && ctx.input(|i| i.viewport().focused.unwrap_or(false))
                                && !ui.memory(|m| m.has_focus(response.id))
                                && ctx.memory(|m| m.focused().is_none())
                            {
                                response.request_focus();
                            }
                            let enter = response.has_focus()
                                && ui.input_mut(|i| {
                                    // egui also matches Shift+Enter as plain Enter. The editor
                                    // already inserted a newline, so consume that shortcut first.
                                    i.consume_key(Modifiers::SHIFT, Key::Enter);
                                    i.consume_key(Modifiers::NONE, Key::Enter)
                                });
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), ui.spacing().interact_size.y),
                                Layout::right_to_left(Align::Center),
                                |ui| {
                                    let ready = online && !chat.draft.trim().is_empty();
                                    if ui.add_enabled(ready, Button::new("Send")).clicked()
                                        || (enter && ready)
                                    {
                                        outgoing = Some(std::mem::take(&mut chat.draft));
                                        response.request_focus();
                                    }
                                    if ui.button("Get Info").clicked() {
                                        self.selected = id.clone();
                                        self.dialog = Some(Dialog::Info);
                                    }
                                },
                            );
                            ui.small("Your local transcript clears when you sign off.");
                        });
                    CentralPanel::default().show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(&name);
                            ui.label(if !online {
                                "Offline"
                            } else if self.live[&id].away.is_some() {
                                "Away"
                            } else {
                                "Online"
                            });
                        });
                        paper().show(ui, |ui| {
                            ScrollArea::vertical()
                                .stick_to_bottom(true)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for l in &chat.lines {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 3.;
                                            let sender =
                                                if l.mine { &self.prefs.name } else { &name };
                                            links::message(ui, sender, l);
                                            let delivery = l.delivery.current(now);
                                            if let Delivery::Sending(start) = delivery {
                                                ui.small("Sending…");
                                                let due = start + DELIVERY_TIMEOUT;
                                                first_unconfirmed_at = Some(
                                                    first_unconfirmed_at
                                                        .map_or(due, |first| first.min(due)),
                                                );
                                            }
                                            if l.mine && delivery == Delivery::Delivered {
                                                delivery_check(ui);
                                            }
                                            if l.mine
                                                && delivery == Delivery::Unconfirmed
                                                && ui
                                                    .add_enabled(
                                                        online,
                                                        Button::new("Unconfirmed · Retry").small(),
                                                    )
                                                    .on_hover_text("Delivery unconfirmed")
                                                    .clicked()
                                            {
                                                retry = Some(l.note.clone());
                                            }
                                        });
                                    }
                                });
                        });
                    });
                },
            );
            if changed {
                self.persist();
            }
            if let Some(n) = retry {
                self.retry(&id, n);
                ctx.request_repaint();
            }
            if let Some(t) = outgoing {
                self.post(&id, t);
                ctx.request_repaint();
            }
        }
        if let Some(due) = first_unconfirmed_at {
            ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
        self.icon_textures.finish_pass();
    }
}
fn styled(text: &str, s: &Style) -> RichText {
    let mut t = RichText::new(text).color(PALETTE[s.color % PALETTE.len()]);
    if s.font == 1 {
        t = t.monospace();
    }
    if s.bold {
        t = t.family(bold_family(s.font == 1));
    }
    if s.italic {
        t = t.italics();
    }
    t
}
fn style_picker(ui: &mut Ui, s: &mut Style) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ComboBox::from_id_salt("font")
            .selected_text(if s.font == 1 { "Mono" } else { "Sans" })
            .width(57.)
            .show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut s.font, 0, "Sans").changed();
                changed |= ui.selectable_value(&mut s.font, 1, "Mono").changed();
            });
        changed |= ui
            .toggle_value(&mut s.bold, RichText::new("B").strong())
            .changed();
        changed |= ui
            .toggle_value(&mut s.italic, RichText::new("I").italics())
            .changed();
        for (i, c) in PALETTE.iter().enumerate() {
            changed |= ui
                .selectable_value(&mut s.color, i, RichText::new("■").color(*c))
                .changed();
        }
    });
    changed
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let was_signed = self.signed;
        if crate::session_lock::take() && !self.demo {
            if self.signed {
                self.lock_session();
            } else {
                self.auth = Form::default();
                match crate::vault::inspect(&self.path) {
                    Ok(crate::vault::Existing::Legacy(prefs)) => {
                        self.prefs = prefs;
                        self.auth.page = Page::Setup;
                    }
                    Ok(crate::vault::Existing::New) => {
                        self.prefs = Settings::default();
                        self.auth.page = Page::Setup;
                    }
                    _ => {
                        self.prefs = Settings::default();
                    }
                }
            }
        }
        self.poll();
        if ctx.input(|i| i.viewport().close_requested()) && self.updates.installing {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        } else if ctx.input(|i| i.viewport().close_requested())
            && self.link.is_some()
            && self.closing.is_none()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.stop();
            self.closing = Some(Instant::now());
        }
        if self
            .closing
            .is_some_and(|t| self.link.is_none() || t.elapsed() >= SHUTDOWN_TIMEOUT)
        {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        let title = if self.locked {
            "VAIM — Locked".into()
        } else if self.signed {
            format!("{}’s Buddy List — VAIM", self.prefs.name)
        } else {
            "VAIM — Sign On".into()
        };
        if self.window_title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
        if !self.demo && self.closing.is_none() && self.updates.panel(ctx) {
            self.stop();
            self.closing = Some(Instant::now());
            ctx.request_repaint();
        }
        CentralPanel::default().show(ctx, |ui| {
            if !self.demo && (!self.signed || self.locked || self.auth.page != Page::Unlock) {
                ScrollArea::vertical().show(ui, |ui| self.auth_screen(ui));
                return;
            }
            if self.signed {
                if crate::session_lock::UNAVAILABLE.load(std::sync::atomic::Ordering::Acquire) {
                    ui.small("System lock detection unavailable. Use My VAIM → Lock VAIM.");
                }
                self.list(ui);
            } else {
                banner(ui, true);
                ui.add_space(20.);
                ui.label("Screen Name");
                let r = ui.add(
                    TextEdit::singleline(&mut self.prefs.name)
                        .char_limit(64)
                        .desired_width(f32::INFINITY),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(8.);
                if ui
                    .add_enabled(self.link.is_none(), Button::new("Sign On"))
                    .clicked()
                    || (enter && self.link.is_none())
                {
                    self.start(Some(ctx));
                }
                ui.add_space(12.);
                ui.small(if self.link.is_some() {
                    "Signing off…"
                } else {
                    "Your screen name and Buddy List live on this computer."
                });
            }
            if !self.issue.is_empty() {
                ui.label(&self.issue);
            }
        });
        if self.signed && !self.locked && self.auth.page == Page::Unlock {
            self.dialog(ctx);
            self.windows(ctx);
        }
        if was_signed && !self.signed {
            // Discard editor undo histories along with the signed-off session.
            ctx.data_mut(|data| data.clear());
        }
        if let Some(deadline) = self
            .closing
            .map(|started| started + SHUTDOWN_TIMEOUT)
            .or_else(|| self.next_buddy_deadline())
        {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_demo_buddy_list_does_not_poll_for_repaints() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.preview();
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let mut delay = Duration::ZERO;
        for second in 0..6 {
            let input = RawInput {
                time: Some(f64::from(second)),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| eframe::App::update(&mut app, ctx, &mut frame));
            delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        }
        assert_eq!(delay, Duration::MAX);
    }

    #[test]
    fn fresh_demo_opens_profile_info_and_im_from_the_main_update() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile.json");
        let mut app = App::from_profile(path.clone(), crate::vault::inspect(&path).unwrap());
        app.preview();
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        ctx.set_embed_viewports(true);
        let mut frame = eframe::Frame::_new_kittest();
        let mut displays = |app: &mut App, label: &str| {
            let output = ctx.run(Default::default(), |ctx| {
                eframe::App::update(app, ctx, &mut frame)
            });
            output.shapes.iter().any(
                |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == label),
            )
        };
        app.begin_profile_edit();
        app.dialog = Some(Dialog::Profile);
        assert!(displays(&mut app, "Upload…"));
        app.begin_away_edit();
        assert!(displays(&mut app, "Save for later"));
        app.selected = app.live.keys().next().unwrap().clone();
        app.dialog = Some(Dialog::Info);
        assert!(displays(&mut app, "Buddy Info"));
        app.dialog = None;
        app.open_chat(&ctx);
        assert!(displays(&mut app, "Send"));
    }

    #[test]
    fn demo_away_reply_matches_buddy_info_and_only_appears_once() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.preview();
        let (id, away) = app
            .live
            .iter()
            .find_map(|(id, live)| Some((id.clone(), live.away.clone()?)))
            .unwrap();
        app.selected = id.clone();
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let output = ctx.run(Default::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| app.buddy_info_ui(ui));
        });
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            Shape::Text(text) if text.galley.text() == away.text && text.galley.job.sections.iter().any(
                |section| section.format.color == PALETTE[away.style.color] && section.format.italics
            )
        )));
        app.post(&id, "First IM".into());
        app.post(&id, "Second IM".into());
        let replies: Vec<_> = app.chats[&id]
            .lines
            .iter()
            .filter(|line| !line.mine && line.note.auto)
            .collect();
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].note.text, away.text);
        assert_eq!(replies[0].note.style, away.style);
    }

    pub(super) fn setup() -> (tempfile::TempDir, App, Card) {
        let dir = tempfile::tempdir().unwrap();
        let mut a = App::new(dir.path().join("profile.json"), Settings::default());
        let record = format!("VLD0:{}", encode(&[7; 32]));
        a.me = Some(a.prefs.identity.card(record.clone(), "Local".into()));
        let peer = Identity::default().card(record, "Friend".into());
        a.prefs.add(peer.clone(), "Friends", true).unwrap();
        a.vault = Some(Vault::create("test password").unwrap().0);
        a.prefs.muted = true;
        a.signed = true;
        (dir, a, peer)
    }
    fn chat(from: &Card, id: &str, auto: bool) -> Packet {
        Packet {
            from: from.clone(),
            body: Body::Chat(Note {
                id: id.into(),
                text: "test transcript".into(),
                style: Default::default(),
                auto,
            }),
        }
    }
    #[test]
    fn double_click_restores_only_the_selected_im_and_preserves_its_draft() {
        use eframe::egui::Event;
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.preview();
        let mut buddies = app.live.keys();
        let id = buddies.next().unwrap().clone();
        let other = buddies.next().unwrap().clone();
        let buddy = app.prefs.buddies[&id].card.clone();
        app.receive(chat(&buddy, "first", false));
        app.receive(chat(&app.prefs.buddies[&other].card, "second", false));
        app.chats.get_mut(&id).unwrap().draft = "unsent reply".into();

        // Run the two IMs as separate minimized windows, like the native backend.
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        ctx.set_embed_viewports(false);
        Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
            let mut input = RawInput {
                viewport_id: viewport.ids.this,
                ..Default::default()
            };
            input.viewports.insert(
                viewport.ids.this,
                ViewportInfo {
                    parent: Some(viewport.ids.parent),
                    minimized: Some(true),
                    focused: Some(false),
                    ..Default::default()
                },
            );
            let _ = ctx.run(input, |ctx| (viewport.viewport_ui_cb)(ctx));
        });
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = |events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(275., 450.))),
                    events,
                    ..Default::default()
                },
                |ctx| eframe::App::update(&mut app, ctx, &mut frame),
            )
        };
        let initial = render(vec![]);
        let target = im_viewport_id(&id);
        assert!(initial.viewport_output[&target].commands.is_empty());
        let pos = initial
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == buddy.name => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        let pointer = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(vec![Event::PointerMoved(pos), pointer(true)]);
        let single = render(vec![pointer(false)]);
        assert!(single.viewport_output[&target].commands.is_empty());
        render(vec![pointer(true)]);
        let double = render(vec![pointer(false)]);
        assert!(double.viewport_output[&target]
            .commands
            .starts_with(&[ViewportCommand::Minimized(false), ViewportCommand::Focus,]));
        assert!(double.viewport_output[&im_viewport_id(&other)]
            .commands
            .is_empty());
        assert!(render(vec![]).viewport_output[&target].commands.is_empty());
        let chat = &app.chats[&id];
        assert!(chat.open && chat.unread);
        assert_eq!(chat.draft, "unsent reply");
        assert_eq!(chat.lines.len(), 1);
        assert_eq!(chat.lines[0].note.id, "first");
    }

    #[test]
    fn removing_a_buddy_persists_and_allows_a_fresh_request() {
        let (_dir, mut app, buddy) = setup();
        let other = Identity::default().card(buddy.record.clone(), "Other".into());
        app.prefs.add(other.clone(), "School", true).unwrap();
        app.receive(chat(&buddy, "first", false));
        app.receive(chat(&other, "second", false));
        app.selected = other.id.clone();
        app.replied.insert(buddy.id.clone());
        app.announced.insert(buddy.id.clone());
        let (link, mut outgoing) = Link::test_channel();
        app.link = Some(link);
        app.apply_buddy_action(BuddyAction::Remove, &buddy.id, &Context::default())
            .unwrap();
        let (to, body, _, _) = outgoing.try_recv().unwrap();
        assert_eq!(to.id, buddy.id);
        assert!(matches!(body, Body::Bye));
        assert!(!app.announced.contains(&buddy.id) && !app.replied.contains(&buddy.id));
        assert_eq!(app.selected, other.id);
        assert_eq!(app.chats[&other.id].lines.len(), 1);
        let (_, saved) = Vault::unlock(&app.path, "test password", false).unwrap();
        assert!(!saved.buddies.contains_key(&buddy.id));
        assert!(!saved.blocked.contains(&buddy.id));
        assert_eq!(saved.buddies[&other.id].group, "School");

        app.receive(chat(&buddy, "late", false));
        app.receive(Packet {
            from: buddy.clone(),
            body: Body::Accept,
        });
        assert!(!app.chats.contains_key(&buddy.id));
        assert!(!app.prefs.buddies.contains_key(&buddy.id));
        assert!(outgoing.try_recv().is_err());
        app.receive(Packet {
            from: buddy.clone(),
            body: Body::Request,
        });
        assert!(app.prefs.requests.contains_key(&buddy.id));
        app.prefs
            .add(Card::parse(&buddy.invite()).unwrap(), "Friends", false)
            .unwrap();
    }

    #[test]
    fn failed_removal_keeps_the_buddy_and_open_draft() {
        let (dir, mut app, buddy) = setup();
        app.receive(chat(&buddy, "first", false));
        app.chats.get_mut(&buddy.id).unwrap().draft = "still typing".into();
        app.selected = buddy.id.clone();
        app.path = dir.path().join("missing").join("profile.json");
        let (link, mut outgoing) = Link::test_channel();
        app.link = Some(link);

        assert!(app
            .apply_buddy_action(BuddyAction::Remove, &buddy.id, &Context::default())
            .is_err());
        assert!(app.prefs.buddies.contains_key(&buddy.id));
        assert_eq!(app.selected, buddy.id);
        let chat = &app.chats[&buddy.id];
        assert!(chat.open);
        assert_eq!(chat.draft, "still typing");
        assert_eq!(chat.lines.len(), 1);
        assert!(outgoing.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires public Veilid connectivity"]
    fn live_away_exchange() {
        let (_a, mut a, _) = setup();
        let (_b, mut b, _) = setup();
        for app in [&mut a, &mut b] {
            app.me = None;
            app.prefs.buddies.clear();
            app.link = Some(Link::start(
                app.path.parent().unwrap().into(),
                app.prefs.identity.clone(),
                "Exchange test".into(),
                None,
                None,
            ));
        }
        fn wait(a: &mut App, b: &mut App, ready: impl Fn(&App, &App) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(120);
            loop {
                a.poll();
                b.poll();
                if ready(a, b) {
                    return;
                }
                assert!(Instant::now() < deadline, "exchange timed out");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        wait(&mut a, &mut b, |a, b| a.me.is_some() && b.me.is_some());
        let first = a.me.clone().unwrap();
        let second = b.me.clone().unwrap();
        a.prefs.add(second.clone(), "Friends", true).unwrap();
        b.prefs.add(first.clone(), "Friends", true).unwrap();
        b.away = Some(AwayMessage {
            text: "brb".into(),
            ..Default::default()
        });
        a.post(&second.id, "hello".into());
        let confirmed = |app: &App, peer: &Card, count| {
            app.chats.get(&peer.id).is_some_and(|c| {
                c.lines.len() == count && c.lines.iter().all(|l| l.delivery == Delivery::Delivered)
            })
        };
        wait(&mut a, &mut b, |a, b| {
            confirmed(a, &second, 2) && confirmed(b, &first, 2)
        });
        assert!(a.chats[&second.id].lines[1].note.auto);
        b.post(&first.id, "manual control".into());
        wait(&mut a, &mut b, |a, b| {
            confirmed(a, &second, 3) && confirmed(b, &first, 3)
        });
        a.stop();
        b.stop();
    }
    #[test]
    fn two_clients_exchange_only_current_icons_from_accepted_buddies() {
        let (_dir_a, mut alice, _) = setup();
        let (_dir_b, mut bob, _) = setup();
        let a = alice.me.clone().unwrap();
        let b = bob.me.clone().unwrap();
        alice.prefs.add(b.clone(), "Buddies", true).unwrap();
        bob.prefs.add(a.clone(), "Buddies", true).unwrap();
        let (link, mut a_to_b) = Link::test_channel();
        alice.link = Some(link);
        let (link, mut b_to_a) = Link::test_channel();
        bob.link = Some(link);
        let deliver = |app: &mut App, from: &Card, body| {
            app.receive(Packet {
                from: from.clone(),
                body,
            });
        };
        let tape = crate::buddy_icons::bundled(2).bytes;
        let stars = crate::buddy_icons::bundled(1).bytes;
        deliver(&mut bob, &a, alice.presence());
        assert!(bob.peer_icon_bytes(&a.id).is_none());
        assert!(b_to_a.try_recv().is_err());
        alice.prefs.show_icon = true;
        alice.prefs.custom_icon = Some(encode(tape));
        deliver(&mut bob, &a, alice.presence());
        assert!(bob.peer_icon_bytes(&a.id).is_none());
        deliver(&mut alice, &b, b_to_a.try_recv().unwrap().1);
        let old = a_to_b.try_recv().unwrap().1;
        alice.prefs.custom_icon = Some(encode(stars));
        deliver(&mut bob, &a, alice.presence());
        deliver(&mut bob, &a, old);
        assert!(bob.peer_icon_bytes(&a.id).is_none());
        deliver(&mut alice, &b, b_to_a.try_recv().unwrap().1);
        deliver(&mut bob, &a, a_to_b.try_recv().unwrap().1);
        assert_eq!(bob.peer_icon_bytes(&a.id), Some(stars));
        deliver(&mut bob, &a, alice.presence());
        assert!(b_to_a.try_recv().is_err());

        let outdated = icon_transfer::reply(
            &icon_transfer::fingerprint(stars),
            alice.prefs.published_custom_icon(),
        )
        .unwrap();
        alice.prefs.show_icon = false;
        deliver(&mut bob, &a, alice.presence());
        deliver(&mut bob, &a, outdated);
        assert!(bob.peer_icon_bytes(&a.id).is_none());
        assert!(!bob.icon_transfers.has_custom(&a.id));
        deliver(
            &mut alice,
            &b,
            Body::IconRequest(icon_transfer::fingerprint(stars)),
        );
        assert!(a_to_b.try_recv().is_err());
        deliver(&mut bob, &a, Body::Bye);
        assert!(bob.peer_icon_bytes(&a.id).is_none());
        alice.prefs.custom_icon = None;
        alice.prefs.show_icon = true;
        alice.prefs.icon = 5;
        deliver(&mut bob, &a, alice.presence());
        assert_eq!(
            bob.peer_icon_bytes(&a.id),
            Some(crate::buddy_icons::bundled(5).bytes)
        );

        bob.prefs.custom_icon = Some(encode(tape));
        bob.prefs.show_icon = true;
        bob.prefs.buddies.get_mut(&a.id).unwrap().accepted = false;
        let request = Body::IconRequest(icon_transfer::fingerprint(tape));
        deliver(&mut bob, &a, request.clone());
        assert!(b_to_a.try_recv().is_err());
        bob.apply_buddy_action(BuddyAction::Block, &a.id, &Context::default())
            .unwrap();
        assert!(matches!(b_to_a.try_recv().unwrap().1, Body::Bye));
        deliver(&mut bob, &a, request);
        deliver(&mut bob, &a, alice.presence());
        assert!(b_to_a.try_recv().is_err());
        assert!(bob.peer_icon_bytes(&a.id).is_none());
    }

    #[test]
    fn receipt_recovery_is_bounded_and_uses_the_original_note() {
        use crate::network::Lookup;
        let (_dir, mut app, peer) = setup();
        let (link, mut sent) = Link::test_channel();
        app.link = Some(link);
        app.receive(Packet {
            from: peer.clone(),
            body: app.presence(),
        });
        app.post(&peer.id, "hello".into());
        let (_, Body::Chat(first), _, Lookup::Cached) = sent.try_recv().unwrap() else {
            panic!("expected initial IM");
        };
        let started = app.receipt_checks[0].started;
        let due = started + RESEND_AFTER;
        app.next_ping = started + PRESENCE_INTERVAL;
        assert_eq!(app.next_buddy_deadline(), Some(due));
        app.check_receipts(due - Duration::from_millis(1));
        assert!(sent.try_recv().is_err());
        app.check_receipts(due);
        let (_, Body::Chat(second), _, Lookup::Fresh) = sent.try_recv().unwrap() else {
            panic!("expected fresh route");
        };
        assert_eq!(second.id, first.id);
        assert_eq!(second.text, first.text);
        app.check_receipts(due + RESEND_AFTER);
        assert!(sent.try_recv().is_err());
        let chat = &app.chats[&peer.id];
        assert_eq!(chat.lines.len(), 1);
        assert_eq!(
            chat.lines[0].delivery.current(started + DELIVERY_TIMEOUT),
            Delivery::Unconfirmed
        );
        app.retry(&peer.id, first.clone());
        assert!(
            matches!(sent.try_recv().unwrap(), (_, Body::Chat(n), _, Lookup::Fresh) if n.id == first.id)
        );
        app.receive(Packet {
            from: peer.clone(),
            body: Body::Ack(first.id.clone()),
        });
        app.retry(&peer.id, first);
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn no_replay_after_receipt_sleep_signoff_or_removal() {
        let (_dir, mut app, peer) = setup();
        let (link, mut sent) = Link::test_channel();
        app.link = Some(link);
        let incoming = |body| Packet {
            from: peer.clone(),
            body,
        };
        for action in ["ack", "sleep", "bye", "remove", "stop"] {
            app.receive(incoming(app.presence()));
            app.post(&peer.id, action.into());
            let (_, Body::Chat(note), _, _) = sent.try_recv().unwrap() else {
                panic!()
            };
            let start = app.receipt_checks[0].started;
            match action {
                "ack" => app.receive(incoming(Body::Ack(note.id))),
                "sleep" => app.check_receipts(start + DELIVERY_TIMEOUT),
                "bye" => {
                    app.receive(incoming(Body::Bye));
                    app.receive(incoming(app.presence()));
                }
                "remove" => app.clear_buddy_session(&peer.id),
                "stop" => {
                    app.stop();
                    assert!(matches!(sent.try_recv().unwrap().1, Body::Bye));
                }
                _ => unreachable!(),
            }
            app.check_receipts(start + RESEND_AFTER);
            assert!(sent.try_recv().is_err(), "{action}");
            assert!(app.receipt_checks.is_empty());
        }
    }

    #[test]
    fn two_client_delivery_with_lost_ack() {
        let (_a, mut sender, _) = setup();
        let (_b, mut away, other_buddy) = setup();
        let a = sender.me.clone().unwrap();
        let b = away.me.clone().unwrap();
        sender.prefs.add(b.clone(), "Friends", true).unwrap();
        away.prefs.add(a.clone(), "Friends", true).unwrap();
        let (link, mut outgoing) = Link::test_channel();
        sender.link = Some(link);
        let (link, mut returning) = Link::test_channel();
        away.link = Some(link);
        let first = AwayMessage {
            text: "At dinner".into(),
            style: Style {
                color: 3,
                font: 1,
                bold: true,
                italic: true,
            },
        };
        away.away = Some(first.clone());

        sender.post(&b.id, "hello".into());
        let original = sender.chats[&b.id].lines[0].note.clone();
        let Delivery::Sending(start) = sender.chats[&b.id].lines[0].delivery else {
            panic!("expected pending message")
        };
        assert_eq!(
            Delivery::Sending(start).current(start + Duration::from_secs(30)),
            Delivery::Unconfirmed
        );
        let receive = |app: &mut App, from: &Card, body| {
            app.receive(Packet {
                from: from.clone(),
                body,
            })
        };
        receive(&mut away, &a, outgoing.try_recv().unwrap().1);
        assert!(matches!(returning.try_recv().unwrap().1, Body::Ack(id) if id == original.id));
        receive(&mut sender, &b, returning.try_recv().unwrap().1);
        receive(&mut away, &a, outgoing.try_recv().unwrap().1);
        assert_eq!(away.chats[&a.id].lines[1].delivery, Delivery::Delivered);
        let arrivals_before_retry = away.tones.get();
        receive(&mut sender, &b, away.presence());
        sender.check_receipts(start + RESEND_AFTER);
        let (_, retry, _, lookup) = outgoing.try_recv().unwrap();
        assert_eq!(lookup, crate::network::Lookup::Fresh);
        receive(&mut away, &a, retry);
        assert_eq!(away.tones.get(), arrivals_before_retry);
        // A late acknowledgment still confirms a line already shown as unconfirmed.
        sender.chats.get_mut(&b.id).unwrap().lines[0].delivery = Delivery::Unconfirmed;
        let (_, ack, _, lookup) = returning.try_recv().unwrap();
        assert_eq!(lookup, crate::network::Lookup::Fresh);
        receive(&mut sender, &b, ack);
        assert_eq!(sender.chats[&b.id].lines[0].delivery, Delivery::Delivered);
        assert_eq!(sender.chats[&b.id].lines.len(), 2);
        assert_eq!(away.chats[&a.id].lines.len(), 2);
        let reply = &sender.chats[&b.id].lines[1].note;
        assert!(reply.auto);
        assert_eq!(reply.text, first.text);
        assert_eq!(reply.style, first.style);
        assert!(returning.try_recv().is_err());
        away.post(&a.id, "manual control".into());
        receive(&mut sender, &b, returning.try_recv().unwrap().1);
        receive(&mut away, &a, outgoing.try_recv().unwrap().1);
        assert_eq!(away.chats[&a.id].lines[2].delivery, Delivery::Delivered);
        assert_eq!(sender.chats[&b.id].lines[2].note.style, away.prefs.style);

        let revised = AwayMessage {
            text: "Back after dessert".into(),
            style: Style {
                italic: true,
                ..Default::default()
            },
        };
        away.away = Some(revised.clone());
        receive(&mut sender, &b, away.presence());
        assert_eq!(sender.live[&b.id].away.as_ref(), Some(&revised));
        away.receive(chat(&a, "same buddy", false));
        assert!(matches!(returning.try_recv().unwrap().1, Body::Ack(_)));
        assert!(returning.try_recv().is_err());
        away.receive(chat(&other_buddy, "new buddy", false));
        assert!(matches!(returning.try_recv().unwrap().1, Body::Ack(_)));
        assert!(matches!(returning.try_recv().unwrap().1, Body::Chat(note)
            if note.auto && note.text == revised.text && note.style == revised.style));

        // A delivered line cannot be retried. Simulate the manual Retry
        // action on an unconfirmed reply after the away message changed.
        away.chats.get_mut(&a.id).unwrap().lines[1].delivery = Delivery::Unconfirmed;
        let original_reply = away.chats[&a.id].lines[1].note.clone();
        let reply_id = original_reply.id.clone();
        away.retry(&a.id, original_reply);
        assert!(matches!(returning.try_recv().unwrap().1, Body::Chat(note)
            if note.id == reply_id && note.text == first.text && note.style == first.style));
    }
    #[test]
    fn away_reply_once_and_retry_is_idempotent() {
        let (_d, mut a, peer) = setup();
        a.away = Some(AwayMessage {
            text: "brb".into(),
            ..Default::default()
        });
        a.receive(chat(&peer, "1", false));
        a.receive(chat(&peer, "1", false));
        a.receive(chat(&peer, "2", false));
        let lines = &a.chats[&peer.id].lines;
        assert_eq!(lines.len(), 3);
        assert_eq!(lines.iter().filter(|l| l.note.auto).count(), 1);
    }
    #[test]
    fn auto_responses_do_not_loop() {
        let (_d, mut a, peer) = setup();
        a.away = Some(AwayMessage {
            text: "brb".into(),
            ..Default::default()
        });
        a.receive(chat(&peer, "1", true));
        assert_eq!(a.chats[&peer.id].lines.len(), 1);
    }
    #[test]
    fn blocked_or_unapproved_sender_cannot_open_im() {
        let (_d, mut a, peer) = setup();
        a.prefs.buddies.get_mut(&peer.id).unwrap().accepted = false;
        a.receive(chat(&peer, "1", false));
        assert!(a.chats.is_empty());
        a.apply_buddy_action(BuddyAction::Block, &peer.id, &Context::default())
            .unwrap();
        a.receive(Packet {
            from: peer.clone(),
            body: Body::Request,
        });
        a.receive(chat(&peer, "2", false));
        assert!(a.chats.is_empty() && a.prefs.requests.is_empty());
    }
    #[test]
    fn sign_off_clears_chat_and_preserves_buddy() {
        let (_d, mut a, peer) = setup();
        a.receive(chat(&peer, "1", false));
        a.persist();
        a.stop();
        assert!(a.chats.is_empty() && a.me.is_none());
        assert!(Vault::unlock(&a.path, "test password", false)
            .unwrap()
            .1
            .buddies
            .contains_key(&peer.id));
        assert!(!std::fs::read_to_string(&a.path)
            .unwrap()
            .contains("test transcript"));
    }
}
