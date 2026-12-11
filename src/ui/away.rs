use super::*;
use anyhow::{ensure, Result};

const MESSAGE_FIELD: &str = "vaim_away_message_body";
const NAME_FIELD: &str = "vaim_away_message_name";

#[derive(PartialEq)]
enum Source {
    New,
    CurrentTemporary,
    Saved(String),
}

pub(super) struct AwayDraft {
    source: Source,
    name: String,
    message: AwayMessage,
    save_for_later: bool,
    reset_text_edits: bool,
    confirm_delete: bool,
    issue: String,
}

impl AwayDraft {
    fn new(style: &Style) -> Self {
        Self {
            source: Source::New,
            name: String::new(),
            message: AwayMessage {
                text: String::new(),
                style: style.clone(),
            },
            save_for_later: false,
            reset_text_edits: true,
            confirm_delete: false,
            issue: String::new(),
        }
    }

    fn from_message(name: Option<&str>, message: &AwayMessage) -> Self {
        Self {
            source: match name {
                Some(name) => Source::Saved(name.into()),
                None => Source::CurrentTemporary,
            },
            name: name.unwrap_or_default().into(),
            message: message.clone(),
            save_for_later: name.is_some(),
            reset_text_edits: true,
            confirm_delete: false,
            issue: String::new(),
        }
    }

    fn saved_name(&self) -> Option<&str> {
        match &self.source {
            Source::Saved(name) => Some(name),
            _ => None,
        }
    }

    fn prepare_text_edits(&mut self, ctx: &Context) {
        if std::mem::take(&mut self.reset_text_edits) {
            // Reuse the widget IDs but start a separate cursor and undo history for each draft.
            for field in [MESSAGE_FIELD, NAME_FIELD] {
                TextEdit::store_state(ctx, Id::new(field), Default::default());
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Activate,
    Save,
    SaveAndActivate,
    Delete,
    Cancel,
}

impl App {
    pub(super) fn begin_away_edit(&mut self) {
        self.away_draft = Some(match &self.away {
            Some(message) => AwayDraft::from_message(self.away_saved_name.as_deref(), message),
            None => AwayDraft::new(&self.prefs.style),
        });
        self.issue.clear();
        self.dialog = Some(Dialog::Away);
    }

    pub(super) fn return_from_away(&mut self) {
        self.away = None;
        self.away_saved_name = None;
        self.replied.clear();
        self.away_draft = None;
        if self.dialog == Some(Dialog::Away) {
            self.dialog = None;
        }
        self.broadcast(self.presence());
    }

    // Restore just the affected entry if the encrypted profile cannot be written.
    fn replace_saved_away(
        &mut self,
        original: Option<&str>,
        replacement: Option<(&str, &AwayMessage)>,
    ) -> Result<()> {
        if let Some((name, _)) = replacement {
            ensure!(!name.is_empty(), "Give the saved message a name.");
            ensure!(
                original == Some(name) || !self.prefs.away.contains_key(name),
                "A saved message already uses that name."
            );
        }
        let previous = original.and_then(|name| self.prefs.away.remove_entry(name));
        if let Some((name, message)) = replacement {
            self.prefs.away.insert(name.into(), message.clone());
        }
        if let Err(error) = self.save_profile() {
            if let Some((name, _)) = replacement {
                self.prefs.away.remove(name);
            }
            if let Some((name, message)) = previous {
                self.prefs.away.insert(name, message);
            }
            anyhow::bail!("Could not save your away messages: {error}");
        }
        Ok(())
    }

    fn is_current_away(&self, draft: &AwayDraft) -> bool {
        self.away.is_some()
            && match &draft.source {
                Source::New => false,
                Source::CurrentTemporary => self.away_saved_name.is_none(),
                Source::Saved(name) => self.away_saved_name.as_ref() == Some(name),
            }
    }

    fn apply_away_action(&mut self, action: Action, draft: &AwayDraft) -> Result<()> {
        let current = self.is_current_away(draft);
        let original = draft.saved_name();
        if action == Action::Cancel {
            return Ok(());
        }
        if action == Action::Delete {
            ensure!(
                draft.confirm_delete && original.is_some(),
                "Select a saved message to delete."
            );
            self.replace_saved_away(original, None)?;
            if current {
                self.away_saved_name = None;
            }
            return Ok(());
        }
        ensure!(
            !draft.message.text.trim().is_empty(),
            "Enter an away message."
        );
        let save = matches!(action, Action::Save | Action::SaveAndActivate);
        let name = draft.name.trim();
        if save {
            self.replace_saved_away(original, Some((name, &draft.message)))?;
        }
        if action != Action::Save || current {
            if self.away.is_none() {
                self.replied.clear();
            }
            self.away = Some(draft.message.clone());
            self.away_saved_name = if save { Some(name) } else { original }.map(str::to_owned);
            self.broadcast(self.presence());
        }
        Ok(())
    }

    fn finish_away_edit(&mut self, action: Action, mut draft: AwayDraft) {
        match self.apply_away_action(action, &draft) {
            Ok(()) if action == Action::Delete => {
                let remaining = &self.prefs.away;
                let next = draft
                    .saved_name()
                    .and_then(|name| remaining.range(name.to_owned()..).next())
                    .or_else(|| remaining.last_key_value());
                self.away_draft = Some(match next {
                    Some((name, message)) => AwayDraft::from_message(Some(name), message),
                    None => AwayDraft::new(&self.prefs.style),
                });
            }
            Ok(()) => {
                self.away_draft = None;
                self.dialog = None;
            }
            Err(error) => {
                draft.issue = error.to_string();
                self.away_draft = Some(draft);
            }
        }
    }

    pub(super) fn away_editor_ui(&mut self, ui: &mut Ui) {
        let Some(mut draft) = self.away_draft.take() else {
            return;
        };
        let mut action = None;
        ScrollArea::vertical().show(ui, |ui| {
            if draft.confirm_delete {
                ui.label(format!(
                    "Delete “{}” from your saved messages?",
                    draft.saved_name().unwrap_or_default()
                ));
                if self.is_current_away(&draft) {
                    ui.label("Your current away message will stay active.");
                }
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        action = Some(Action::Delete);
                    }
                    if ui.button("Keep Message").clicked() {
                        draft.confirm_delete = false;
                        draft.issue.clear();
                    }
                });
            } else {
                self.away_message_picker(ui, &mut draft);
                draft.prepare_text_edits(ui.ctx());
                ui.label("Away message");
                style_picker(ui, &mut draft.message.style);
                ScrollArea::vertical()
                    .id_salt("away_text")
                    .max_height(86.)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut draft.message.text)
                                .id(Id::new(MESSAGE_FIELD))
                                .char_limit(1000)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                    });
                if !draft.message.text.is_empty() {
                    ui.label("Preview");
                    ScrollArea::vertical()
                        .id_salt("away_preview")
                        .max_height(64.)
                        .show(ui, |ui| {
                            ui.add(
                                Label::new(styled(&draft.message.text, &draft.message.style))
                                    .wrap(),
                            );
                        });
                }
                if draft.saved_name().is_none() {
                    ui.checkbox(&mut draft.save_for_later, "Save for later");
                }
                if draft.save_for_later {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.add(
                            TextEdit::singleline(&mut draft.name)
                                .id(Id::new(NAME_FIELD))
                                .char_limit(64)
                                .desired_width(ui.available_width()),
                        );
                    });
                }
                let saved = draft.saved_name().is_some();
                let dirty_saved = draft.saved_name().is_some_and(|key| {
                    key != draft.name.trim() || self.prefs.away.get(key) != Some(&draft.message)
                });
                let can_apply = !draft.message.text.trim().is_empty()
                    && (!draft.save_for_later || !draft.name.trim().is_empty());
                let current = self.is_current_away(&draft);
                ui.horizontal_wrapped(|ui| {
                    if draft.save_for_later && (!current || saved) {
                        let label = if saved { "Save Changes" } else { "Save" };
                        if ui
                            .add_enabled(can_apply && (!saved || dirty_saved), Button::new(label))
                            .clicked()
                        {
                            action = Some(Action::Save);
                        }
                    }
                    if !(saved && current) {
                        let will_save = draft.save_for_later && (!saved || dirty_saved);
                        let label = match (self.away.is_some(), will_save) {
                            (false, false) => "Go Away",
                            (false, true) => "Save and Go Away",
                            (true, false) => "Update Away",
                            (true, true) => "Save and Update Away",
                        };
                        if ui.add_enabled(can_apply, Button::new(label)).clicked() {
                            action = Some(if will_save {
                                Action::SaveAndActivate
                            } else {
                                Action::Activate
                            });
                        }
                    }
                    if saved && ui.button("Delete…").clicked() {
                        draft.confirm_delete = true;
                        draft.issue.clear();
                    }
                    if ui.button("Cancel").clicked() {
                        action = Some(Action::Cancel);
                    }
                });
            }
            if !draft.issue.is_empty() {
                ui.label(&draft.issue);
            }
        });
        if let Some(action) = action {
            self.finish_away_edit(action, draft);
        } else {
            self.away_draft = Some(draft);
        }
    }

    fn away_message_picker(&self, ui: &mut Ui, draft: &mut AwayDraft) {
        fn picked(ui: &mut Ui, selected: bool, label: &str) -> bool {
            ui.selectable_label(selected, label).clicked() && !selected
        }
        ui.horizontal(|ui| {
            ui.label("Saved messages");
            let width = ui.available_width();
            let selected = match &draft.source {
                Source::New => "New Message",
                Source::CurrentTemporary => "Current message",
                Source::Saved(name) => name.as_str(),
            };
            ComboBox::from_id_salt("saved_away_messages")
                .width(width)
                .truncate()
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.set_max_width(width);
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                    if picked(ui, draft.source == Source::New, "New Message") {
                        *draft = AwayDraft::new(&self.prefs.style);
                    }
                    if let Some(current) = self
                        .away
                        .as_ref()
                        .filter(|_| self.away_saved_name.is_none())
                    {
                        if picked(
                            ui,
                            draft.source == Source::CurrentTemporary,
                            "Current message",
                        ) {
                            *draft = AwayDraft::from_message(None, current);
                        }
                    }
                    if !self.prefs.away.is_empty() {
                        ui.separator();
                    }
                    for (name, message) in &self.prefs.away {
                        if picked(ui, draft.saved_name() == Some(name), name) {
                            *draft = AwayDraft::from_message(Some(name), message);
                        }
                    }
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::setup;
    use super::*;

    #[test]
    fn undo_history_lasts_only_for_the_current_draft() {
        let ctx = Context::default();
        let mut draft = AwayDraft::new(&Style::default());
        draft.prepare_text_edits(&ctx);
        let old = (Default::default(), String::from("previous text"));
        let current = (Default::default(), String::from("current text"));
        for field in [MESSAGE_FIELD, NAME_FIELD] {
            let id = Id::new(field);
            let mut state = TextEdit::load_state(&ctx, id).unwrap();
            let mut history = state.undoer();
            history.add_undo(&old);
            state.set_undoer(history);
            TextEdit::store_state(&ctx, id, state);
        }
        let has_undo = |field| {
            TextEdit::load_state(&ctx, Id::new(field))
                .unwrap()
                .undoer()
                .has_undo(&current)
        };
        draft.prepare_text_edits(&ctx);
        assert!(has_undo(MESSAGE_FIELD) && has_undo(NAME_FIELD));
        let mut next = AwayDraft::from_message(Some("Dinner"), &draft.message);
        next.prepare_text_edits(&ctx);
        assert!(!has_undo(MESSAGE_FIELD) && !has_undo(NAME_FIELD));
    }

    #[test]
    fn one_time_away_changes_only_the_session_until_saved() {
        let (_dir, mut app, peer) = setup();
        app.prefs.style.italic = true;
        app.begin_away_edit();
        let mut draft = app.away_draft.take().unwrap();
        assert!(!draft.save_for_later);
        assert_eq!(draft.message.style, app.prefs.style);
        draft.message.text = "Dinner".into();
        draft.message.style.bold = true;
        app.finish_away_edit(Action::Activate, draft);
        assert!(!app.path.exists());
        assert!(app.prefs.away.is_empty());
        assert!(!app.prefs.style.bold);
        assert!(app.away.as_ref().unwrap().style.bold);

        app.replied.insert(peer.id.clone());
        app.begin_away_edit();
        let mut draft = app.away_draft.take().unwrap();
        assert!(draft.source == Source::CurrentTemporary);
        draft.message.text = "Almost back".into();
        app.finish_away_edit(Action::Activate, draft);
        assert_eq!(app.away.as_ref().unwrap().text, "Almost back");
        assert!(!app.path.exists());

        app.begin_away_edit();
        let mut draft = app.away_draft.take().unwrap();
        draft.save_for_later = true;
        draft.name = " Dinner ".into();
        app.finish_away_edit(Action::SaveAndActivate, draft);
        assert_eq!(app.away_saved_name.as_deref(), Some("Dinner"));
        assert!(app.replied.contains(&peer.id));
        app.begin_away_edit();
        app.return_from_away();
        assert!(app.away.is_none() && app.away_saved_name.is_none() && app.replied.is_empty());
        assert!(app.dialog.is_none() && app.away_draft.is_none());
        let (_, stored) = Vault::unlock(&app.path, "test password", false).unwrap();
        assert_eq!(stored.away["Dinner"].text, "Almost back");
        assert!(stored.away["Dinner"].style.bold);
    }

    #[test]
    fn editing_active_saved_message_updates_presence_and_deleting_it_detaches_the_name() {
        let (_dir, mut app, peer) = setup();
        let (link, mut outgoing) = Link::test_channel();
        app.link = Some(link);
        let mut draft = AwayDraft::new(&app.prefs.style);
        draft.name = "Break".into();
        draft.message.text = "Back soon".into();
        app.finish_away_edit(Action::SaveAndActivate, draft);
        assert!(matches!(
            outgoing.try_recv().unwrap().1,
            Body::Presence { .. }
        ));
        app.replied.insert(peer.id.clone());

        app.begin_away_edit();
        let mut draft = app.away_draft.take().unwrap();
        draft.name = " Lunch ".into();
        draft.message.text = "Back at noon".into();
        draft.message.style.font = 1;
        app.finish_away_edit(Action::Save, draft);
        assert!(matches!(outgoing.try_recv().unwrap().1,
            Body::Presence { away: Some(text), away_style: Some(style), .. }
            if text == "Back at noon" && style.font == 1));
        assert!(!app.prefs.away.contains_key("Break"));
        assert_eq!(app.away_saved_name.as_deref(), Some("Lunch"));

        app.begin_away_edit();
        let mut draft = app.away_draft.take().unwrap();
        draft.confirm_delete = true;
        app.finish_away_edit(Action::Delete, draft);
        assert!(app.away_saved_name.is_none() && app.prefs.away.is_empty());
        assert!(outgoing.try_recv().is_err());
        let mut unrelated = AwayDraft::new(&app.prefs.style);
        unrelated.name = "Lunch".into();
        unrelated.message.text = "Lunch tomorrow".into();
        app.finish_away_edit(Action::Save, unrelated);
        assert!(outgoing.try_recv().is_err());
        assert_eq!(app.away.as_ref().unwrap().text, "Back at noon");
        assert!(app.away_saved_name.is_none() && app.replied.contains(&peer.id));
        let (_, stored) = Vault::unlock(&app.path, "test password", false).unwrap();
        assert_eq!(stored.away, app.prefs.away);
    }

    #[test]
    fn canceled_edits_collisions_and_failed_writes_keep_the_original_message() {
        let (_dir, mut app, _peer) = setup();
        let mut draft = AwayDraft::new(&app.prefs.style);
        draft.name = "One".into();
        draft.message.text = "Original".into();
        app.finish_away_edit(Action::Save, draft);
        assert!(app.away.is_none() && app.away_saved_name.is_none());
        assert_eq!(app.prefs.away["One"].text, "Original");
        let saved = AwayDraft::from_message(Some("One"), &app.prefs.away["One"]);
        app.finish_away_edit(Action::Activate, saved);
        let active = app.away.clone();
        let mut second = AwayDraft::new(&app.prefs.style);
        second.name = "Two".into();
        second.message.text = "Second".into();
        app.finish_away_edit(Action::Save, second);
        let original = app.prefs.away.clone();
        app.begin_away_edit();
        let mut draft = app.away_draft.take().unwrap();
        draft.name = "Two".into();
        draft.message.text = "Edited".into();
        app.finish_away_edit(Action::Save, draft);
        let mut draft = app.away_draft.take().unwrap();
        assert!(draft.issue.contains("already uses"));
        assert_eq!(app.prefs.away, original);

        app.vault = None;
        draft.name = "Three".into();
        app.finish_away_edit(Action::Save, draft);
        let mut draft = app.away_draft.take().unwrap();
        assert_eq!(draft.message.text, "Edited");
        assert!(draft.issue.contains("Could not save"));
        assert_eq!(app.prefs.away, original);
        draft.confirm_delete = true;
        app.finish_away_edit(Action::Delete, draft);
        assert_eq!(app.prefs.away, original);
        assert_eq!(app.away, active);
        assert_eq!(app.away_saved_name.as_deref(), Some("One"));
        let draft = app.away_draft.take().unwrap();
        app.finish_away_edit(Action::Cancel, draft);
        app.begin_away_edit();
        let draft = app.away_draft.as_ref().unwrap();
        assert_eq!(draft.name, "One");
        assert_eq!(draft.message.text, "Original");
        assert!(draft.issue.is_empty());
    }
}
