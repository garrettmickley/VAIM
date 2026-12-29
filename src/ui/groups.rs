use super::*;
use anyhow::{anyhow, ensure, Context as _, Result};

#[derive(Clone, PartialEq)]
pub(super) enum GroupChoice {
    Existing(String),
    New(String),
}

impl GroupChoice {
    fn picker(&mut self, ui: &mut Ui, groups: &BTreeSet<String>) {
        let label = match self {
            Self::Existing(name) => name.as_str(),
            Self::New(_) => "New Group…",
        };
        ComboBox::from_label("Group")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for name in std::iter::once(DEFAULT_GROUP).chain(groups.iter().map(String::as_str))
                {
                    if ui
                        .selectable_label(
                            matches!(self, Self::Existing(current) if current == name),
                            name,
                        )
                        .clicked()
                    {
                        *self = Self::Existing(name.into());
                    }
                }
                ui.separator();
                if ui
                    .selectable_label(matches!(self, Self::New(_)), "New Group…")
                    .clicked()
                    && !matches!(self, Self::New(_))
                {
                    *self = Self::New(String::new());
                }
            });
        if let Self::New(name) = self {
            ui.label("New group name");
            ui.text_edit_singleline(name);
        }
    }

    fn resolve<'a>(&'a self, prefs: &mut Settings) -> Result<&'a str> {
        match self {
            Self::Existing(name) => {
                ensure!(
                    name == DEFAULT_GROUP || prefs.groups.contains(name),
                    "That group no longer exists."
                );
                Ok(name)
            }
            Self::New(name) => {
                prefs.create_group(name)?;
                Ok(name.trim())
            }
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum GroupForm {
    Add(GroupChoice),
    Move { buddy: String, choice: GroupChoice },
    Create(String),
    Delete(String),
}

impl GroupForm {
    pub(super) fn add() -> Self {
        Self::Add(GroupChoice::Existing(DEFAULT_GROUP.into()))
    }

    pub(super) fn title(&self) -> &'static str {
        match self {
            Self::Add(_) => "Add Buddy",
            Self::Move { .. } => "Move to Group",
            Self::Create(_) => "Create Group",
            Self::Delete(_) => "Delete Group",
        }
    }
}

impl App {
    pub(super) fn open_group_form(&mut self, form: GroupForm) {
        self.issue.clear();
        self.dialog = Some(Dialog::Groups(form));
    }

    pub(super) fn begin_move_buddy(&mut self) {
        if let Some(buddy) = self.prefs.buddies.get(&self.selected) {
            self.open_group_form(GroupForm::Move {
                buddy: self.selected.clone(),
                choice: GroupChoice::Existing(buddy.group.clone()),
            });
        }
    }

    pub(super) fn first_buddy_help(&self, ui: &mut Ui) {
        if self.prefs.buddies.is_empty() {
            if self.me.is_none() {
                ui.label("You can copy your invite once VAIM is online.");
            } else {
                ui.label("Send your invite privately, then accept your friend's request here.");
            }
            self.copy_invite_button(ui);
            ui.small("Got an invite? Use Add Buddy to paste it.");
        } else if self.prefs.buddies.len() == 1 && self.chats.is_empty() {
            let Some((id, buddy)) = self.prefs.buddies.first_key_value() else {
                return;
            };
            if !buddy.accepted {
                ui.label("Stay signed on together. VAIM retries the request automatically.");
            } else if self.live.contains_key(id) {
                ui.label("Double-click your buddy's name to send an IM.");
            } else {
                ui.label("When your buddy comes online, double-click their name to send an IM.");
            }
        }
    }

    fn copy_invite_button(&self, ui: &mut Ui) {
        let button = ui.add_enabled(self.me.is_some(), Button::new("Copy My Invite"));
        let Some(card) = &self.me else { return };
        let feedback = button.id.with("copied");
        let now = ui.input(|input| input.time);
        if button.clicked() {
            ui.ctx().copy_text(card.invite());
            ui.data_mut(|data| data.insert_temp(feedback, now + 3.));
        }
        if let Some(until) = ui
            .data(|data| data.get_temp::<f64>(feedback))
            .filter(|until| *until > now)
        {
            ui.small("Invite copied");
            ui.ctx()
                .request_repaint_after_for(Duration::from_secs_f64(until - now), ViewportId::ROOT);
        }
    }

    pub(super) fn group_dialog_ui(&mut self, ui: &mut Ui, form: &mut GroupForm) {
        let submit = match form {
            GroupForm::Create(name) => {
                ui.label("Group name");
                ui.text_edit_singleline(name);
                "Create Group"
            }
            GroupForm::Delete(name) => {
                ComboBox::from_label("Group")
                    .selected_text(name.as_str())
                    .show_ui(ui, |ui| {
                        for group in &self.prefs.groups {
                            ui.selectable_value(name, group.clone(), group);
                        }
                    });
                let count = self
                    .prefs
                    .buddies
                    .values()
                    .filter(|b| b.group == *name)
                    .count();
                ui.label(match count {
                    0 => format!("Delete the empty group {name}?"),
                    1 => format!("Delete {name}? Its one buddy will move to Buddies."),
                    _ => format!("Delete {name}? Its {count} buddies will move to Buddies."),
                });
                "Delete Group"
            }
            GroupForm::Move { buddy, choice } => {
                let Some(buddy) = self.prefs.buddies.get(buddy) else {
                    self.dialog = None;
                    return;
                };
                ui.label(format!("Move {} to:", buddy.card.name));
                choice.picker(ui, &self.prefs.groups);
                "Move Buddy"
            }
            GroupForm::Add(choice) => {
                if self.demo {
                    ui.label("Start VAIM without --demo to exchange real invites.");
                    return;
                }
                self.copy_invite_button(ui);
                ui.label("Paste your friend's VAIM invite");
                ui.add(
                    TextEdit::singleline(&mut self.invite)
                        .desired_width(f32::INFINITY)
                        .hint_text("vaim1.…"),
                );
                if self.me.is_none() {
                    ui.small("Wait for Online, then click Add Buddy. Your invite will stay here.");
                }
                choice.picker(ui, &self.prefs.groups);
                "Add Buddy"
            }
        };
        self.dialog = Some(Dialog::Groups(form.clone()));
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                self.dialog = None;
                self.issue.clear();
            }
            let ready = !matches!(form, GroupForm::Add(_))
                || (self.me.is_some() && !self.invite.trim().is_empty());
            if ui.add_enabled(ready, Button::new(submit)).clicked() {
                match self.commit_group_form(form) {
                    Ok(()) => {
                        self.dialog = None;
                        self.issue.clear();
                    }
                    Err(error) => self.issue = format!("{error:#}"),
                }
            }
        });
    }

    fn commit_group_form(&mut self, form: &GroupForm) -> Result<()> {
        // Keep the two pieces of profile state together, including when a save fails.
        let groups = self.prefs.groups.clone();
        let buddies = self.prefs.buddies.clone();
        let mut invite_id = None;
        let result = (|| {
            match form {
                GroupForm::Create(name) => self.prefs.create_group(name)?,
                GroupForm::Delete(name) => self.prefs.delete_group(name)?,
                GroupForm::Move { buddy, choice } => {
                    let group = choice.resolve(&mut self.prefs)?;
                    self.prefs
                        .buddies
                        .get_mut(buddy)
                        .ok_or_else(|| anyhow!("That buddy is no longer on your list."))?
                        .group = group.into();
                }
                GroupForm::Add(choice) => {
                    let card = Card::parse(&self.invite).map_err(|_| {
                        anyhow!("Paste the entire invite, starting with vaim1. Ask your friend to copy it again if needed.")
                    })?;
                    let me = self
                        .me
                        .as_ref()
                        .ok_or_else(|| anyhow!("Wait until VAIM connects."))?;
                    ensure!(card.id != me.id, "That’s your own invite. Send it to your friend and accept their request in the Buddy List.");
                    ensure!(
                        !self.prefs.buddies.contains_key(&card.id),
                        "Already on your Buddy List."
                    );
                    let group = choice.resolve(&mut self.prefs)?;
                    invite_id = Some(card.id.clone());
                    self.prefs.add(card, group, false)?;
                }
            }
            self.save_profile()
                .context("Could not save your Buddy List")
        })();
        if let Err(error) = result {
            self.prefs.groups = groups;
            self.prefs.buddies = buddies;
            return Err(error);
        }
        if let Some(id) = invite_id {
            self.invite.clear();
            self.send_buddy_request(id, Instant::now());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_invite_survives_connection_and_stays_in_view_until_submitted() -> Result<()> {
        let (_dir, mut app, peer) = super::super::tests::setup();
        app.prefs.buddies.clear();
        let me = app.me.take();
        let (link, mut sent) = Link::test_channel();
        app.link = Some(link);
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let render = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(355., 315.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.heading("Add Buddy");
                        ui.separator();
                        app.group_dialog_ui(ui, &mut GroupForm::add());
                    });
                },
            )
        };
        let submit = |frame: &FullOutput| {
            frame
                .shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == "Add Buddy" => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let click = |app: &mut App| {
            let pos = submit(&render(app, vec![]));
            assert!(pos.y > 60. && pos.y < 310.);
            for pressed in [true, false] {
                render(
                    app,
                    vec![
                        eframe::egui::Event::PointerMoved(pos),
                        eframe::egui::Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        app.invite = peer.invite();
        click(&mut app);
        assert_eq!(app.invite, peer.invite());
        assert!(sent.try_recv().is_err() && app.issue.is_empty());
        app.me = me;
        app.invite = "vaim1.incomplete".into();
        click(&mut app);
        assert!(app.issue.contains("entire invite"));
        assert!(app.prefs.buddies.is_empty() && sent.try_recv().is_err());
        app.invite = peer.invite();
        click(&mut app);
        assert!(app.invite.is_empty() && app.dialog.is_none());
        assert!(!app.prefs.buddies[&peer.id].accepted);
        assert!(matches!(sent.try_recv()?.1, Body::Request));
        assert!(sent.try_recv().is_err());
        Ok(())
    }

    #[test]
    fn copy_invite_feedback_expires_while_idle() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.me = Some(app.prefs.identity.card(String::new(), "Seanald".into()));
        let ctx = Context::default();
        let render = |time, events| {
            ctx.run(
                RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| app.copy_invite_button(ui));
                },
            )
        };
        let label = |out: &FullOutput, name: &str| {
            out.shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == name => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let pos = label(&render(0., vec![]), "Copy My Invite")
            .unwrap()
            .center();
        for pressed in [true, false] {
            render(
                1.,
                vec![
                    eframe::egui::Event::PointerMoved(pos),
                    eframe::egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        render(1.1, vec![eframe::egui::Event::PointerGone]);
        render(2., vec![]);
        let visible = render(3.5, vec![]);
        assert!(label(&visible, "Invite copied").is_some());
        let delay = visible.viewport_output[&ViewportId::ROOT].repaint_delay;
        assert!((Duration::from_millis(450)..=Duration::from_millis(500)).contains(&delay));
        assert!(label(&render(4., vec![]), "Invite copied").is_none());
    }

    #[test]
    fn empty_groups_persist_and_move_stays_with_the_original_buddy() -> Result<()> {
        let (_dir, mut app, peer) = super::super::tests::setup();
        app.commit_group_form(&GroupForm::Create("  Bandmates ".into()))?;
        for duplicate in [" Bandmates ", DEFAULT_GROUP, "   "] {
            assert!(app
                .commit_group_form(&GroupForm::Create(duplicate.into()))
                .is_err());
        }
        app.commit_group_form(&GroupForm::Create("bandmates".into()))?;
        app.selected = peer.id.clone();
        app.begin_move_buddy();
        let Some(Dialog::Groups(GroupForm::Move { buddy, choice })) = app.dialog.take() else {
            panic!("expected a move dialog");
        };
        assert!(choice == GroupChoice::Existing("Friends".into()));
        app.selected.clear();
        app.commit_group_form(&GroupForm::Move {
            buddy,
            choice: GroupChoice::New("On tour".into()),
        })?;
        assert!(app
            .commit_group_form(&GroupForm::Delete(DEFAULT_GROUP.into()))
            .is_err());
        app.commit_group_form(&GroupForm::Delete("bandmates".into()))?;
        let (_, saved) = Vault::unlock(&app.path, "test password", false)?;
        assert!(saved.groups.contains("Friends"));
        assert!(saved.groups.contains("Bandmates"));
        assert!(!saved.groups.contains("bandmates"));
        assert_eq!(saved.buddies[&peer.id].group, "On tour");
        Ok(())
    }

    #[test]
    fn deleting_a_group_preserves_conversations_and_pending_invites() -> Result<()> {
        let (_dir, mut app, peer) = super::super::tests::setup();
        let pending = Identity::default().card(peer.record.clone(), "Seanald".into());
        let (link, mut outgoing) = Link::test_channel();
        app.link = Some(link);
        app.invite = pending.invite();
        app.commit_group_form(&GroupForm::Add(GroupChoice::New("School".into())))?;
        assert!(matches!(outgoing.try_recv()?.1, Body::Request));
        app.commit_group_form(&GroupForm::Move {
            buddy: peer.id.clone(),
            choice: GroupChoice::Existing("School".into()),
        })?;
        app.chats.insert(
            peer.id.clone(),
            Chat {
                open: true,
                draft: "working on it".into(),
                ..Default::default()
            },
        );
        app.receive(Packet {
            from: peer.clone(),
            body: Body::Chat(Note {
                id: "test".into(),
                text: "hello".into(),
                style: Style::default(),
                auto: false,
            }),
        });
        assert!(matches!(outgoing.try_recv()?.1, Body::Ack(_)));
        let retries = app.invite_retries.clone();
        app.commit_group_form(&GroupForm::Delete("School".into()))?;
        assert_eq!(app.chats[&peer.id].lines[0].note.text, "hello");
        assert!(app.chats[&peer.id].open);
        assert_eq!(app.chats[&peer.id].draft, "working on it");
        assert_eq!(app.invite_retries, retries);
        assert!(outgoing.try_recv().is_err());
        let (_, saved) = Vault::unlock(&app.path, "test password", false)?;
        assert!(!saved.groups.contains("School"));
        assert_eq!(saved.buddies[&peer.id].group, DEFAULT_GROUP);
        assert_eq!(saved.buddies[&pending.id].group, DEFAULT_GROUP);
        assert!(saved.buddies[&peer.id].accepted);
        assert!(!saved.buddies[&pending.id].accepted);
        Ok(())
    }

    #[test]
    fn failed_group_edits_preserve_assignments_and_do_not_send_an_invite() -> Result<()> {
        let (dir, mut app, peer) = super::super::tests::setup();
        app.path = dir.path().join("missing").join("profile.json");
        let (link, mut outgoing) = Link::test_channel();
        app.link = Some(link);
        let pending = Identity::default().card(peer.record.clone(), "Seanald".into());
        app.invite = pending.invite();
        let before = serde_json::to_value(&app.prefs)?;
        for form in [
            GroupForm::Create("Empty".into()),
            GroupForm::Delete("Friends".into()),
            GroupForm::Move {
                buddy: peer.id,
                choice: GroupChoice::New("School".into()),
            },
            GroupForm::Add(GroupChoice::New("School".into())),
        ] {
            assert!(app.commit_group_form(&form).is_err());
            assert_eq!(serde_json::to_value(&app.prefs)?, before);
        }
        assert!(app.invite_retries.is_empty());
        assert_eq!(app.invite, pending.invite());
        assert!(outgoing.try_recv().is_err());
        Ok(())
    }

    #[test]
    fn buddy_list_scrollbar_stays_at_the_right_edge_on_both_tabs() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.preview();
        let long_name = "A screen name long enough to wrap in a narrow window";
        app.prefs
            .buddies
            .values_mut()
            .find(|b| b.card.name == "cassetteKid")
            .unwrap()
            .card
            .name = long_name.into();
        for i in 0..16 {
            app.prefs.create_group(&format!("Group {i}")).unwrap();
        }
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        ctx.style_mut(|style| style.animation_time = 0.);
        let bar_width = ctx.style().spacing.scroll.bar_width;
        let inset = Frame::central_panel(&ctx.style()).total_margin().right + paper().stroke.width;
        for setup in [false, true] {
            app.setup_list = setup;
            for width in [250., 380.] {
                let edge = width - inset;
                let hover = pos2(edge - bar_width / 2., 210.);
                let mut render = || {
                    ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 450.))),
                            events: vec![eframe::egui::Event::PointerMoved(hover)],
                            ..Default::default()
                        },
                        |ctx| {
                            CentralPanel::default().show(ctx, |ui| app.list(ui));
                        },
                    )
                };
                render(); // The first pass measures the scrolling content.
                let frame = render();
                let bar = frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Rect(r) if r.rect.width() == bar_width && r.rect.contains(hover) => {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .expect("scrollbar should expand at the right edge");
                assert_eq!(bar.right(), edge, "setup={setup}, width={width}");
                let name = frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Text(t) if t.galley.text() == long_name => {
                            Some(t.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(name.right() <= bar.left(), "{name:?} overlaps {bar:?}");
            }
        }
    }

    #[test]
    fn empty_groups_and_setup_controls_fit_the_minimum_buddy_list_window() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.prefs.create_group("Bandmates").unwrap();
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(250., 345.));
        for setup in [false, true] {
            app.setup_list = setup;
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| app.list(ui));
                },
            );
            let visible = |label| {
                output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, Shape::Text(text) if text.galley.text() == label
                    && screen.intersect(shape.clip_rect).contains_rect(text.visual_bounding_rect()))
                })
            };
            assert!(visible("Bandmates (0/0)"));
            assert_eq!(visible("Create Group…"), setup);
            assert_eq!(visible("Delete Group…"), setup);
        }
    }

    #[test]
    fn canceling_group_dialogs_keeps_the_list_intact() {
        let (_dir, mut app, _) = super::super::tests::setup();
        let ctx = Context::default();
        let before = serde_json::to_value(&app.prefs).unwrap();
        for form in [
            GroupForm::Create("New".into()),
            GroupForm::Delete("Friends".into()),
        ] {
            app.open_group_form(form.clone());
            let mut render = |events| {
                ctx.run(
                    RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default()
                            .show(ctx, |ui| app.group_dialog_ui(ui, &mut form.clone()));
                    },
                )
            };
            let frame = render(vec![]);
            let cancel = frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == "Cancel" => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap();
            for pressed in [true, false] {
                render(vec![
                    eframe::egui::Event::PointerMoved(cancel),
                    eframe::egui::Event::PointerButton {
                        pos: cancel,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            assert!(app.dialog.is_none());
            assert_eq!(serde_json::to_value(&app.prefs).unwrap(), before);
        }
    }
}
