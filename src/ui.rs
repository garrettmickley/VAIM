mod auth;
use crate::model::Style;
use crate::vault::Vault;
use crate::{
    classic::*,
    model::*,
    network::{Event, Link},
};
use auth::{Form, Page};
use eframe::egui::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::{Duration, Instant},
};

struct Live {
    seen: Instant,
    away: Option<String>,
    profile: String,
    style: Style,
    icon: usize,
}
struct Line {
    note: Note,
    mine: bool,
    delivered: bool,
}
#[derive(Default)]
struct Chat {
    open: bool,
    draft: String,
    lines: Vec<Line>,
}
#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Add,
    Away,
    Profile,
    Info,
    Group,
    Blocked,
}
pub struct App {
    path: PathBuf,
    prefs: Settings,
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
    live: BTreeMap<String, Live>,
    chats: BTreeMap<String, Chat>,
    away: Option<String>,
    replied: BTreeSet<String>,
    selected: String,
    dialog: Option<Dialog>,
    invite: String,
    group: String,
    away_title: String,
    away_text: String,
    issue: String,
    last_ping: Instant,
    announced: BTreeSet<String>,
    closing: Option<Instant>,
    window_title: String,
    quiet_until: Instant,
}
impl App {
    pub fn new(path: PathBuf, prefs: Settings) -> Self {
        Self {
            path,
            prefs,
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
            live: Default::default(),
            chats: Default::default(),
            away: None,
            replied: Default::default(),
            selected: String::new(),
            dialog: None,
            invite: String::new(),
            group: "Buddies".into(),
            away_title: String::new(),
            away_text: String::new(),
            issue: String::new(),
            last_ping: Instant::now(),
            announced: Default::default(),
            closing: None,
            window_title: String::new(),
            quiet_until: Instant::now(),
        }
    }
    pub fn preview(&mut self) {
        self.demo = true;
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
        self.start();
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
                    away: (b.card.name == "paperSatellite")
                        .then(|| "Making a mixtape. Back after side B.".into()),
                    profile: "Usually here after school.".into(),
                    style: Default::default(),
                    icon: 2,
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
    fn start(&mut self) {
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
        ));
    }
    fn stop(&mut self) {
        self.broadcast(Body::Bye);
        if let Some(l) = &mut self.link {
            l.stop();
        }
        self.me = None;
        self.live.clear();
        self.chats.clear();
        self.announced.clear();
        self.replied.clear();
        self.away = None;
        self.signed = false;
        self.selected.clear();
        self.dialog = None;
        self.issue.clear();
        self.invite.clear();
        self.away_title.clear();
        self.away_text.clear();
        self.group = "Buddies".into();
        self.vault = None;
        self.auth = Form::default();
        self.locked = false;
        if !self.demo {
            self.prefs = Settings::default();
        }
    }
    fn send(&self, id: &str, b: Body) {
        if self.me.is_some() {
            if let (Some(l), Some(peer)) = (&self.link, self.prefs.buddies.get(id)) {
                l.send(&peer.card, b);
            }
        }
    }
    fn presence(&self) -> Body {
        Body::Presence {
            away: self.away.clone(),
            profile: self.prefs.profile.clone(),
            style: self.prefs.profile_style.clone(),
            icon: self.prefs.icon,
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
                    self.ping();
                }
                Event::Offline(s) => {
                    self.me = None;
                    self.live.clear();
                    self.status = s;
                }
                Event::Incoming(p) => self.receive(p),
            }
        }
        if self.me.is_some() && self.last_ping.elapsed() > Duration::from_secs(15) {
            self.ping();
        }
        self.live
            .retain(|_, l| l.seen.elapsed() < Duration::from_secs(65));
    }
    fn ping(&mut self) {
        self.last_ping = Instant::now();
        for (id, b) in &self.prefs.buddies {
            self.send(
                id,
                if b.accepted {
                    Body::Ping
                } else {
                    Body::Request
                },
            );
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
            Body::Ping => self.send(&id, self.presence()),
            Body::Presence {
                away,
                profile,
                style,
                icon,
            } => {
                if self.prefs.buddies[&id].card.name != p.from.name {
                    self.prefs.buddies.get_mut(&id).unwrap().card.name = p.from.name;
                    self.persist();
                }
                self.live.insert(
                    id.clone(),
                    Live {
                        away,
                        profile,
                        style,
                        icon,
                        seen: Instant::now(),
                    },
                );
                if self.announced.insert(id) && Instant::now() > self.quiet_until {
                    self.tone(440.);
                }
            }
            Body::Chat(n) => {
                let chat = self.chats.entry(id.clone()).or_default();
                let new = !chat.lines.iter().any(|l| !l.mine && l.note.id == n.id);
                if new {
                    chat.open = true;
                    chat.lines.push(Line {
                        note: n.clone(),
                        mine: false,
                        delivered: true,
                    });
                    self.tone(670.);
                }
                self.send(&id, Body::Ack(n.id));
                if new && !n.auto {
                    if let Some(text) = self.away.clone() {
                        if self.replied.insert(id.clone()) {
                            self.post(&id, text, true);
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
                    l.delivered = true;
                }
            }
            Body::Bye => {
                self.announced.remove(&id);
                if self.live.remove(&id).is_some() {
                    self.tone(290.);
                }
            }
            _ => (),
        }
    }
    fn post(&mut self, id: &str, text: String, auto: bool) {
        let note = Note {
            id: token(),
            text,
            style: self.prefs.style.clone(),
            auto,
        };
        self.send(id, Body::Chat(note.clone()));
        self.chats.entry(id.into()).or_default().lines.push(Line {
            note,
            mine: true,
            delivered: self.demo,
        });
        if self.demo && !auto {
            let text = self
                .live
                .get(id)
                .and_then(|b| b.away.clone())
                .unwrap_or_else(|| "hey! this is the local VAIM demo.".into());
            self.receive(Packet {
                from: self.prefs.buddies[id].card.clone(),
                body: Body::Chat(Note {
                    id: token(),
                    text,
                    style: Default::default(),
                    auto: true,
                }),
            });
        }
    }
    fn open_chat(&mut self) {
        if self
            .prefs
            .buddies
            .get(&self.selected)
            .is_some_and(|b| b.accepted)
        {
            self.chats.entry(self.selected.clone()).or_default().open = true;
        }
    }
    fn block(&mut self, id: &str) {
        self.send(id, Body::Bye);
        self.prefs.blocked.insert(id.into());
        self.prefs.buddies.remove(id);
        self.prefs.requests.remove(id);
        self.live.remove(id);
        self.chats.remove(id);
        self.persist();
    }
    fn list(&mut self, ui: &mut Ui) {
        menu::bar(ui, |ui| {
            ui.menu_button("My VAIM", |ui| {
                for (title, d) in [
                    ("Edit Profile…", Dialog::Profile),
                    ("Away Message…", Dialog::Away),
                    ("Blocked Buddies…", Dialog::Blocked),
                ] {
                    if ui.button(title).clicked() {
                        self.dialog = Some(d);
                        ui.close_menu();
                    }
                }
                if !self.demo {
                    if ui.button("Back Up Profile…").clicked() {
                        ui.close_menu();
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
                        ui.close_menu();
                    }
                    if ui.button("Change Password…").clicked() {
                        self.auth.page = Page::Change;
                        ui.close_menu();
                    }
                }
                if ui.checkbox(&mut self.prefs.muted, "Mute sounds").changed() {
                    self.persist();
                }
                if ui.button("Sign Off").clicked() {
                    self.stop();
                    ui.close_menu();
                }
            });
            ui.menu_button("People", |ui| {
                for (title, d) in [
                    ("Add Buddy…", Dialog::Add),
                    ("Get Info", Dialog::Info),
                    ("Move to Group…", Dialog::Group),
                ] {
                    if ui
                        .add_enabled(
                            d == Dialog::Add || self.prefs.buddies.contains_key(&self.selected),
                            Button::new(title),
                        )
                        .clicked()
                    {
                        self.dialog = Some(d);
                        ui.close_menu();
                    }
                }
            });
        });
        banner(ui, false);
        ui.horizontal(|ui| {
            ui.strong(&self.prefs.name);
            ui.label(if self.away.is_some() {
                "• Away"
            } else {
                "•"
            });
            ui.label(&self.status);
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
                    let _ = self.prefs.add(card, "Buddies", true);
                    self.prefs.requests.remove(&id);
                    self.persist();
                    self.send(&id, Body::Accept);
                    self.send(&id, self.presence());
                }
                if ui.button("Block").clicked() {
                    self.block(&id);
                }
            });
        }
        let mut groups: BTreeMap<String, Vec<(String, String, bool)>> = BTreeMap::new();
        groups.entry("Buddies".into()).or_default();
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
        paper().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let height = (ui.available_height() - 77.).max(80.);
            ScrollArea::vertical().max_height(height).show(ui, |ui| {
                ui.set_min_height(height);
                for (g, mut rows) in groups {
                    rows.sort_by_key(|r| r.1.to_lowercase());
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
                                    ui.selectable_label(
                                        self.selected == id,
                                        RichText::new(name).color(if live.is_some() {
                                            INK
                                        } else {
                                            Color32::DARK_GRAY
                                        }),
                                    )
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
                                    self.dialog = Some(Dialog::Group);
                                } else {
                                    self.open_chat();
                                }
                            }
                            r.context_menu(|ui| {
                                self.selected = id.clone();
                                if ui.button("Send IM").clicked() {
                                    self.open_chat();
                                    ui.close_menu();
                                }
                                if ui.button("Get Info").clicked() {
                                    self.dialog = Some(Dialog::Info);
                                    ui.close_menu();
                                }
                                if ui.button("Move to Group…").clicked() {
                                    self.dialog = Some(Dialog::Group);
                                    ui.close_menu();
                                }
                                if ui.button("Block Buddy").clicked() {
                                    self.block(&id);
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                }
            });
        });
        ui.horizontal(|ui| {
            let selected = self.prefs.buddies.get(&self.selected);
            if self.setup_list {
                if ui.button("Add Buddy…").clicked() {
                    self.dialog = Some(Dialog::Add);
                }
                if ui
                    .add_enabled(selected.is_some(), Button::new("Move to Group…"))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Group);
                }
            } else {
                let accepted = selected.is_some_and(|b| b.accepted);
                if tool_button(ui, "IM", accepted).clicked() {
                    self.open_chat();
                }
                if tool_button(ui, "Get Info", accepted).clicked() {
                    self.dialog = Some(Dialog::Info);
                }
                if tool_button(ui, "Add Buddy", true).clicked() {
                    self.dialog = Some(Dialog::Add);
                }
            }
        });
        if self.away.is_some() {
            if ui.button("I’m Back").clicked() {
                self.away = None;
                self.replied.clear();
                self.broadcast(self.presence());
            }
        } else if ui.button("Away…").clicked() {
            self.dialog = Some(Dialog::Away);
        }
    }
    fn dialog(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog else { return };
        let title = match dialog {
            Dialog::Add => "Add Buddy",
            Dialog::Away => "Away Message",
            Dialog::Profile => "Edit Profile",
            Dialog::Info => "Buddy Info",
            Dialog::Group => "Move to Group",
            Dialog::Blocked => "Blocked Buddies",
        };
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of(("dialog", title)),
            ViewportBuilder::default()
                .with_title(format!("VAIM — {title}"))
                .with_inner_size([355., 315.]),
            |ctx, _| {
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.dialog = None;
                    return;
                }
                CentralPanel::default().show(ctx, |ui| {
                    ui.heading(title);
                    ui.separator();
                    match dialog {
                        Dialog::Add if self.demo => {
                            ui.label("Start VAIM without --demo to exchange real invites.");
                        }
                        Dialog::Add => {
                            if ui
                                .add_enabled(self.me.is_some(), Button::new("Copy My Invite"))
                                .clicked()
                            {
                                ctx.copy_text(self.me.as_ref().unwrap().invite());
                                self.issue = "Your invite was copied.".into();
                            }
                            ui.label("Paste your friend's VAIM invite");
                            ui.text_edit_multiline(&mut self.invite);
                            ui.label("Group");
                            ui.text_edit_singleline(&mut self.group);
                            if ui.button("Add Buddy").clicked() {
                                match Card::parse(&self.invite) {
                                    Ok(c) if self.me.as_ref().is_some_and(|m| c.id == m.id) => {
                                        self.issue = "That’s your own invite.".into()
                                    }
                                    Ok(c) if self.prefs.buddies.contains_key(&c.id) => {
                                        self.issue = "Already on your Buddy List.".into()
                                    }
                                    Ok(c) if self.me.is_some() => {
                                        let id = c.id.clone();
                                        match self.prefs.add(c, group_name(&self.group), false) {
                                            Ok(()) => {
                                                self.persist();
                                                self.send(&id, Body::Request);
                                                self.invite.clear();
                                                self.dialog = None;
                                            }
                                            Err(e) => self.issue = e.to_string(),
                                        }
                                    }
                                    Ok(_) => self.issue = "Wait until VAIM connects.".into(),
                                    Err(e) => self.issue = e.to_string(),
                                }
                            }
                        }
                        Dialog::Profile => {
                            ui.label("Buddy icon");
                            ui.horizontal(|ui| {
                                for (i, label) in ICONS.iter().enumerate() {
                                    ui.selectable_value(&mut self.prefs.icon, i, *label);
                                }
                            });
                            ui.label("Personal profile");
                            ui.add(
                                TextEdit::multiline(&mut self.prefs.profile)
                                    .char_limit(1000)
                                    .desired_rows(5),
                            );
                            style_picker(ui, &mut self.prefs.profile_style);
                            if ui.button("Save Profile").clicked() {
                                self.persist();
                                self.broadcast(self.presence());
                                self.dialog = None;
                            }
                        }
                        Dialog::Info => {
                            if let Some(b) = self.prefs.buddies.get(&self.selected) {
                                if let Some(l) = self.live.get(&self.selected) {
                                    ui.heading(format!(
                                        "{}  {}",
                                        ICONS[l.icon % ICONS.len()],
                                        b.card.name
                                    ));
                                    if let Some(a) = &l.away {
                                        ui.strong("Away Message");
                                        ui.label(a);
                                    } else {
                                        ui.label("Available");
                                    }
                                    ui.separator();
                                    ui.label(styled(&l.profile, &l.style));
                                } else {
                                    ui.heading(&b.card.name);
                                    ui.label(if b.accepted {
                                        "Offline"
                                    } else {
                                        "Waiting for buddy approval"
                                    });
                                }
                            } else {
                                ui.label("Select a buddy first.");
                            }
                        }
                        Dialog::Group => {
                            ui.label("Group name");
                            ui.text_edit_singleline(&mut self.group);
                            if ui.button("Move Buddy").clicked() {
                                if let Some(b) = self.prefs.buddies.get_mut(&self.selected) {
                                    b.group = group_name(&self.group).into();
                                    self.persist();
                                }
                                self.dialog = None;
                            }
                        }
                        Dialog::Away => {
                            ComboBox::from_label("Saved messages")
                                .selected_text(if self.away_title.is_empty() {
                                    "Choose…"
                                } else {
                                    &self.away_title
                                })
                                .show_ui(ui, |ui| {
                                    for (k, v) in &self.prefs.away {
                                        if ui.selectable_label(false, k).clicked() {
                                            self.away_title = k.clone();
                                            self.away_text = v.clone();
                                        }
                                    }
                                });
                            ui.label("Name");
                            ui.add(TextEdit::singleline(&mut self.away_title).char_limit(64));
                            ui.label("Away message");
                            ui.add(
                                TextEdit::multiline(&mut self.away_text)
                                    .char_limit(1000)
                                    .desired_rows(4),
                            );
                            if ui
                                .add_enabled(
                                    !self.away_text.trim().is_empty()
                                        && !self.away_title.trim().is_empty(),
                                    Button::new("Save and Go Away"),
                                )
                                .clicked()
                            {
                                self.prefs
                                    .away
                                    .insert(self.away_title.trim().into(), self.away_text.clone());
                                self.persist();
                                self.away = Some(self.away_text.clone());
                                self.replied.clear();
                                self.broadcast(self.presence());
                                self.dialog = None;
                            }
                        }
                        Dialog::Blocked => {
                            for id in self.prefs.blocked.clone() {
                                ui.horizontal(|ui| {
                                    ui.monospace(&id[..8]);
                                    if ui.button("Unblock").clicked() {
                                        self.prefs.blocked.remove(&id);
                                        self.persist();
                                    }
                                });
                            }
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
            let mut outgoing = None;
            let mut retry = None;
            let mut changed = false;
            let chat = self.chats.get_mut(&id).unwrap();
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of(("im", &id)),
                ViewportBuilder::default()
                    .with_title(format!("{name} — Instant Message"))
                    .with_inner_size([475., 370.])
                    .with_min_inner_size([340., 285.]),
                |ctx, _| {
                    if ctx.input(|i| i.viewport().close_requested()) {
                        chat.open = false;
                        return;
                    }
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
                        let height = (ui.available_height() - 155.).max(65.);
                        paper().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ScrollArea::vertical()
                                .stick_to_bottom(true)
                                .max_height(height)
                                .show(ui, |ui| {
                                    ui.set_min_height(height);
                                    for l in &chat.lines {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 3.;
                                            if l.note.auto {
                                                ui.label(
                                                    RichText::new("Auto response from").italics(),
                                                );
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}:",
                                                    if l.mine { &self.prefs.name } else { &name }
                                                ))
                                                .family(bold_family(false))
                                                .color(if l.mine {
                                                    Color32::from_rgb(164, 18, 33)
                                                } else {
                                                    NAVY
                                                }),
                                            );
                                            ui.label(styled(&l.note.text, &l.note.style));
                                            if l.mine && l.delivered {
                                                ui.small("✓").on_hover_text("Delivered");
                                            }
                                            if l.mine
                                                && !l.delivered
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
                        changed = style_picker(ui, &mut self.prefs.style);
                        let response = ui.add(
                            TextEdit::multiline(&mut chat.draft)
                                .char_limit(3000)
                                .desired_width(f32::INFINITY)
                                .desired_rows(2)
                                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                        );
                        if chat.lines.is_empty()
                            && ctx.input(|i| i.viewport().focused.unwrap_or(false))
                            && !ui.memory(|m| m.has_focus(response.id))
                            && ctx.memory(|m| m.focused().is_none())
                        {
                            response.request_focus();
                        }
                        let enter = response.has_focus()
                            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                        });
                        ui.small("Your local transcript clears when you sign off.");
                    });
                },
            );
            if changed {
                self.persist();
            }
            if let Some(n) = retry {
                self.send(&id, Body::Chat(n));
            }
            if let Some(t) = outgoing {
                self.post(&id, t, false);
            }
        }
    }
}
fn group_name(g: &str) -> &str {
    if g.trim().is_empty() {
        "Buddies"
    } else {
        g.trim()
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
        if ctx.input(|i| i.viewport().close_requested())
            && self.link.is_some()
            && self.closing.is_none()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.stop();
            self.closing = Some(Instant::now());
        }
        if self
            .closing
            .is_some_and(|t| self.link.is_none() || t.elapsed() > Duration::from_secs(5))
        {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        ctx.request_repaint_after(Duration::from_millis(200));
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
                    self.start();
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, App, Card) {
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
    fn away_reply_once_and_retry_is_idempotent() {
        let (_d, mut a, peer) = setup();
        a.away = Some("brb".into());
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
        a.away = Some("brb".into());
        a.receive(chat(&peer, "1", true));
        assert_eq!(a.chats[&peer.id].lines.len(), 1);
    }
    #[test]
    fn blocked_or_unapproved_sender_cannot_open_im() {
        let (_d, mut a, peer) = setup();
        a.prefs.buddies.get_mut(&peer.id).unwrap().accepted = false;
        a.receive(chat(&peer, "1", false));
        assert!(a.chats.is_empty());
        a.block(&peer.id);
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
