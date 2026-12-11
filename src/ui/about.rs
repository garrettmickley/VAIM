use eframe::egui::Ui;

pub(super) fn contents(ui: &mut Ui) {
    ui.strong("Veilid Analog Instant Messenger");
    ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
    ui.add_space(6.0);
    ui.label(concat!(
        "VAIM brings the buddy lists, away messages, and one-on-one chats of classic AIM ",
        "to the Veilid network. Choose a screen name, trade invites with friends, and ",
        "double-click a buddy to start an encrypted conversation."
    ));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label("Created by ");
        ui.hyperlink_to("Garrett Mickley", "https://garrettmickley.com/");
        ui.label(" and released under the ");
        ui.hyperlink_to(
            "MIT License",
            "https://github.com/garrettmickley/VAIM/blob/main/LICENSE",
        );
        ui.label(".");
    });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.hyperlink_to("GitHub", "https://github.com/garrettmickley/VAIM");
        ui.hyperlink_to(
            "Documentation",
            "https://github.com/garrettmickley/VAIM/blob/main/docs/user-guide.md",
        );
        ui.hyperlink_to("Support", "https://github.com/garrettmickley/VAIM/issues");
    });
}
