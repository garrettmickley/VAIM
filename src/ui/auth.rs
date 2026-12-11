use super::*;
use crate::vault::{Existing, Vault};
use anyhow::{ensure, Result};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Page {
    #[default]
    Unlock,
    Setup,
    Recover,
    Change,
    SaveKey,
    Restore,
}
#[derive(Default)]
pub(super) struct Form {
    pub page: Page,
    password: Zeroizing<String>,
    confirmation: Zeroizing<String>,
    credential: Zeroizing<String>,
    pending: Option<(Vault, Zeroizing<String>)>,
    saved: bool,
    screen_name: String,
    backup: Option<PathBuf>,
    use_recovery: bool,
}
impl App {
    pub fn from_profile(path: PathBuf, existing: Existing) -> Self {
        let setup = !matches!(existing, Existing::Locked);
        let legacy = matches!(existing, Existing::Legacy(_));
        let prefs = match existing {
            Existing::Legacy(s) => s,
            _ => Settings::default(),
        };
        let mut app = Self::new(path, prefs);
        app.legacy = legacy;
        if setup {
            app.auth.page = Page::Setup;
        }
        app
    }
    pub(super) fn lock_session(&mut self) {
        self.profile_draft = None;
        self.away_draft = None;
        self.locked = true;
        self.auth = Form::default();
        self.issue.clear();
        self.dialog = None;
    }
    pub(super) fn auth_screen(&mut self, ui: &mut Ui) {
        let page = self.auth.page;
        if !self.signed && matches!(page, Page::Setup | Page::Unlock) {
            banner(ui, true);
        }
        let title = match page {
            Page::Setup if self.legacy => "Protect Your Existing Profile",
            Page::Setup => "Set Up VAIM",
            Page::Unlock => "Unlock VAIM",
            Page::Recover => "Recover Profile",
            Page::Change => "Change Password",
            Page::SaveKey => "Save Your Recovery Key",
            Page::Restore => "Restore Encrypted Backup",
        };
        ui.heading(title);
        ui.separator();
        if page == Page::Setup && !self.legacy && ui.button("Restore Encrypted Backup…").clicked()
        {
            if let Some(backup) = rfd::FileDialog::new()
                .add_filter("VAIM backup", &["vaimbackup"])
                .pick_file()
            {
                self.auth = Form {
                    page: Page::Restore,
                    backup: Some(backup),
                    ..Default::default()
                };
                self.issue.clear();
                return;
            }
        }
        if page == Page::Restore {
            if let Some(name) = self.auth.backup.as_ref().and_then(|path| path.file_name()) {
                ui.label(name.to_string_lossy());
            }
            ui.label("Sign off on the old computer before using this profile here.");
            if ui
                .checkbox(&mut self.auth.use_recovery, "Use recovery key")
                .changed()
            {
                self.auth.password = Default::default();
            }
        }
        if page == Page::Setup && !self.legacy {
            ui.label("Screen Name");
            ui.text_edit_singleline(&mut self.prefs.name);
        }
        if page == Page::Unlock && !self.signed {
            ui.collapsing("Change screen name", |ui| {
                ui.label("Optional new screen name");
                ui.text_edit_singleline(&mut self.auth.screen_name);
            });
        }
        if page == Page::Setup && self.legacy {
            ui.label("Protect your current identity and Buddy List with a local password.");
        }
        if page == Page::Recover || page == Page::Change {
            secret(
                ui,
                if page == Page::Recover {
                    "Recovery key"
                } else {
                    "Current password"
                },
                &mut self.auth.credential,
            );
        }
        let mut enter = false;
        if page == Page::SaveKey {
            ui.label("Keep this key somewhere private. It can unlock this profile if you forget your password. To move to another computer, keep an encrypted backup as well.");
            if let Some((_, key)) = &self.auth.pending {
                if ui.button("Copy Recovery Key").clicked() {
                    ui.ctx().copy_text(key.to_string());
                }
                ui.monospace(key.as_str());
            }
            ui.checkbox(&mut self.auth.saved, "I saved my recovery key");
        } else {
            enter = secret(
                ui,
                if page == Page::Restore {
                    if self.auth.use_recovery {
                        "Recovery key from the time of backup"
                    } else {
                        "Password from the time of backup"
                    }
                } else if page == Page::Unlock {
                    "Password"
                } else {
                    "New password"
                },
                &mut self.auth.password,
            );
            if !matches!(page, Page::Unlock | Page::Restore) {
                ui.small("Use at least 12 characters.");
                enter = secret(ui, "Confirm new password", &mut self.auth.confirmation);
            }
        }
        let label = match page {
            Page::Unlock if self.signed => "Unlock",
            Page::Unlock => "Sign On",
            Page::Setup | Page::Recover => "Continue",
            Page::Change => "Save Password",
            Page::SaveKey => "Finish",
            Page::Restore => "Restore Profile",
        };
        let ready = self.link.is_none() || self.signed;
        if ui.add_enabled(ready, Button::new(label)).clicked() || (ready && enter) {
            if let Err(e) = self.auth_submit(ui.ctx()) {
                self.issue = e.to_string();
            }
        }
        if page == Page::Unlock && ui.button("Use Recovery Key").clicked() {
            self.auth = Form {
                page: Page::Recover,
                ..Default::default()
            };
            self.issue.clear();
        }
        if matches!(page, Page::Change | Page::Recover | Page::Restore)
            && ui.button("Cancel").clicked()
        {
            self.auth = Form::default();
            if page == Page::Restore {
                self.auth.page = Page::Setup;
            }
            self.issue.clear();
        }
        if !self.issue.is_empty() {
            ui.label(&self.issue);
        }
    }
    fn auth_submit(&mut self, ctx: &Context) -> Result<()> {
        let page = self.auth.page;
        if matches!(page, Page::Setup | Page::Recover | Page::Change) {
            ensure!(
                self.auth.password.chars().count() >= 12,
                "Use at least 12 characters."
            );
            ensure!(
                self.auth.password == self.auth.confirmation,
                "The passwords do not match."
            );
        }
        match page {
            Page::Restore => {
                ensure!(
                    !self.signed && !self.legacy && self.link.is_none(),
                    "Restore on a new installation."
                );
                let backup = self
                    .auth
                    .backup
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Choose a backup first."))?;
                Vault::restore_backup(
                    backup,
                    &self.path,
                    &self.auth.password,
                    self.auth.use_recovery,
                )?;
                self.auth = Form::default();
                self.issue = "Profile restored. Sign on with your password or choose Use Recovery Key to set a new one.".into();
                return Ok(());
            }
            Page::Unlock => {
                let (vault, prefs) = Vault::unlock(&self.path, &self.auth.password, false)?;
                if !self.signed {
                    let new_name = self.auth.screen_name.trim();
                    ensure!(
                        new_name.len() <= 64,
                        "Use at most 64 bytes for your screen name."
                    );
                    self.prefs = prefs;
                    if !new_name.is_empty() {
                        self.prefs.name = new_name.into();
                    }
                }
                self.vault = Some(vault);
            }
            Page::Setup | Page::Recover => {
                if page == Page::Recover {
                    let (_, prefs) = Vault::unlock(&self.path, &self.auth.credential, true)?;
                    if !self.signed {
                        self.prefs = prefs;
                    }
                }
                ensure!(
                    !self.prefs.name.trim().is_empty() && self.prefs.name.trim().len() <= 64,
                    "Choose a screen name of 1–64 bytes."
                );
                let pending = Vault::create(&self.auth.password)?;
                self.auth = Form {
                    page: Page::SaveKey,
                    pending: Some(pending),
                    ..Default::default()
                };
                self.issue.clear();
                return Ok(());
            }
            Page::SaveKey => {
                ensure!(self.auth.saved, "Confirm you saved the recovery key first.");
                let (vault, _) = self
                    .auth
                    .pending
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Start setup again"))?;
                vault.save(&self.path, &self.prefs)?;
                self.vault = self.auth.pending.take().map(|p| p.0);
                self.legacy = false;
            }
            Page::Change => {
                let vault = self
                    .vault
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Unlock your profile first"))?
                    .change(&self.auth.credential, &self.auth.password)?;
                vault.save(&self.path, &self.prefs)?;
                self.vault = Some(vault);
            }
        }
        self.auth = Form::default();
        self.locked = false;
        self.issue.clear();
        if !self.signed {
            self.start(Some(ctx));
        }
        Ok(())
    }
}
fn secret(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    ui.label(label);
    // The default editor keeps plaintext undo history, including in masked fields.
    let mut output = TextEdit::singleline(value)
        .password(true)
        .desired_width(f32::INFINITY)
        .show(ui);
    output.state.clear_undoer();
    output.state.store(ui.ctx(), output.response.id);
    output.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Body, Note, Packet, Style};
    #[test]
    fn locked_session_keeps_away_replies_and_conversations_private() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut a = App::new(dir.path().join("profile.json"), Settings::default());
        a.prefs.name = "Private name".into();
        a.prefs.muted = true;
        let record = format!("VLD0:{}", encode(&[6; 32]));
        a.me = Some(a.prefs.identity.card(record.clone(), a.prefs.name.clone()));
        for name in ["One", "Two"] {
            let card = Identity::default().card(record.clone(), name.into());
            a.prefs.add(card.clone(), "Friends", true)?;
            a.chats.insert(
                card.id,
                Chat {
                    open: true,
                    draft: "secret draft".into(),
                    ..Default::default()
                },
            );
        }
        a.signed = true;
        a.away = Some(AwayMessage {
            text: "at dinner".into(),
            ..Default::default()
        });
        a.vault = Some(Vault::create("initial password")?.0);
        a.save_profile()?;
        a.begin_away_edit();
        a.lock_session();
        assert!(a.away_draft.is_none());
        let card = a.prefs.buddies.values().next().unwrap().card.clone();
        a.receive(Packet {
            from: card.clone(),
            body: Body::Chat(Note {
                id: "test".into(),
                text: "private message".into(),
                style: Style::default(),
                auto: false,
            }),
        });
        assert!(a.locked && a.signed);
        assert_eq!(a.chats[&card.id].lines.len(), 2);
        let ctx = Context::default();
        let out = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| a.auth_screen(ui));
        });
        let shapes = format!("{:?}", out.shapes);
        for private in [
            "private message",
            "secret draft",
            "Private name",
            "at dinner",
        ] {
            assert!(!shapes.contains(private));
        }
        a.auth.password = Zeroizing::new("wrong".into());
        assert!(a.auth_submit(&ctx).is_err());
        assert!(a.locked);
        a.auth.password = Zeroizing::new("initial password".into());
        a.auth_submit(&ctx)?;
        assert!(!a.locked);
        assert!(a
            .chats
            .values()
            .all(|c| c.open && c.draft == "secret draft"));
        a.stop();
        assert!(a.vault.is_none() && a.chats.is_empty() && a.prefs.buddies.is_empty());
        Ok(())
    }
    #[test]
    fn incomplete_setup_preserves_previous_file() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("profile.json");
        let s = Settings {
            name: "Alpha User".into(),
            ..Default::default()
        };
        let old = serde_json::to_vec(&s)?;
        std::fs::write(&path, &old)?;
        let mut a = App::from_profile(path.clone(), crate::vault::inspect(&path)?);
        let ctx = Context::default();
        a.auth.password = Zeroizing::new("strong test password".into());
        assert!(a.auth_submit(&ctx).is_err());
        a.auth.confirmation = a.auth.password.clone();
        a.auth_submit(&ctx)?;
        assert!(matches!(a.auth.page, Page::SaveKey));
        assert!(a.auth_submit(&ctx).is_err());
        drop(a);
        assert_eq!(std::fs::read(path)?, old);
        Ok(())
    }
}
