use super::*;
use crate::updates::{self, Installed, Offer};
use std::sync::mpsc::{self, Receiver, TryRecvError};

enum Outcome {
    Check(anyhow::Result<Option<Offer>>),
    Install(anyhow::Result<Installed>),
}
pub(super) struct Updates {
    worker: Option<Receiver<Outcome>>,
    next: Instant,
    offer: Option<Offer>,
    dismissed: Option<String>,
    message: String,
    manual: bool,
    pub(super) installing: bool,
}
impl Default for Updates {
    fn default() -> Self {
        Self {
            worker: None,
            next: Instant::now(),
            offer: None,
            dismissed: None,
            message: String::new(),
            manual: false,
            installing: false,
        }
    }
}
impl Updates {
    fn run(&mut self, job: impl FnOnce() -> Outcome + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }
    pub(super) fn check_now(&mut self) {
        if self.worker.is_some() {
            return;
        }
        self.manual = true;
        self.dismissed = None;
        self.next = Instant::now();
        self.message = "Checking for updates…".into();
    }
    pub(super) fn panel(&mut self, ctx: &Context) -> bool {
        if self.worker.is_none()
            && Instant::now() >= self.next
            && (updates::configured() || self.manual)
        {
            self.next = Instant::now() + Duration::from_secs(3600);
            self.run(|| Outcome::Check(updates::check()));
        }
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(result) => {
                    self.worker = None;
                    match result {
                        Outcome::Check(Ok(offer)) => {
                            self.message = if self.manual && offer.is_none() {
                                "No newer release for this computer.".into()
                            } else {
                                String::new()
                            };
                            self.offer = offer;
                        }
                        Outcome::Check(Err(e)) => {
                            self.message = if self.manual {
                                format!("Could not check for updates. {e}")
                            } else {
                                String::new()
                            };
                            self.next = Instant::now() + Duration::from_secs(900);
                        }
                        Outcome::Install(Ok(done)) => {
                            self.installing = false;
                            updates::schedule_restart(done);
                            return true;
                        }
                        Outcome::Install(Err(e)) => {
                            self.message = format!("Update failed. {e}");
                            self.installing = false;
                        }
                    }
                    self.manual = false;
                }
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.installing = false;
                    self.message = "Update interrupted. Please try again.".into();
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let visible = self
            .offer
            .as_ref()
            .filter(|o| self.dismissed.as_ref() != Some(&o.version))
            .cloned();
        if visible.is_some() || !self.message.is_empty() {
            TopBottomPanel::top("vaim-update").show(ctx, |ui| {
                if let Some(offer) = visible {
                    ui.strong(format!("VAIM {} is available", offer.version));
                    if !self.installing {
                        ui.small("Restarting ends open conversations.");
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    self.worker.is_none(),
                                    Button::new("Update and restart"),
                                )
                                .clicked()
                            {
                                self.installing = true;
                                self.message = "Downloading and verifying the update…".into();
                                self.run(move || Outcome::Install(updates::install(offer)));
                            } else if ui.button("Later").clicked() {
                                self.dismissed = self.offer.as_ref().map(|o| o.version.clone());
                                self.message.clear();
                            }
                        });
                    }
                }
                if !self.message.is_empty() {
                    ui.label(&self.message);
                    if self.worker.is_none() && ui.small_button("Dismiss").clicked() {
                        self.message.clear();
                    }
                }
            });
        }
        false
    }
}
