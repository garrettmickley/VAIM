use eframe::egui::*;
use rodio::{source::SineWave, OutputStream, Sink, Source};
use std::time::Duration;

pub const FACE: Color32 = Color32::from_rgb(236, 233, 216);
pub const NAVY: Color32 = Color32::from_rgb(16, 47, 125);
pub const INK: Color32 = Color32::from_rgb(25, 28, 33);
pub const PALETTE: [Color32; 5] = [
    INK,
    NAVY,
    Color32::from_rgb(133, 27, 57),
    Color32::from_rgb(66, 38, 127),
    Color32::from_rgb(15, 99, 73),
];
pub fn theme(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = if cfg!(target_os = "windows") {
        std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "C:/Windows".into())
            .join("Fonts")
    } else if cfg!(target_os = "macos") {
        "/System/Library/Fonts/Supplemental".into()
    } else {
        "/usr/share/fonts/truetype/dejavu".into()
    };
    let names = if cfg!(target_os = "windows") {
        ["tahoma.ttf", "tahomabd.ttf", "cour.ttf", "courbd.ttf"]
    } else if cfg!(target_os = "macos") {
        [
            "Tahoma.ttf",
            "Tahoma Bold.ttf",
            "Courier New.ttf",
            "Courier New Bold.ttf",
        ]
    } else {
        [
            "DejaVuSans.ttf",
            "DejaVuSans-Bold.ttf",
            "DejaVuSansMono.ttf",
            "DejaVuSansMono-Bold.ttf",
        ]
    };
    for (index, basename) in names.into_iter().enumerate() {
        let base = if index < 2 {
            FontFamily::Proportional
        } else {
            FontFamily::Monospace
        };
        let family = if index % 2 == 0 {
            base.clone()
        } else {
            bold_family(index >= 2)
        };
        let mut stack = fonts.families[&base].clone();
        if let Ok(data) = std::fs::read(dir.join(basename)) {
            fonts
                .font_data
                .insert(basename.into(), FontData::from_owned(data).into());
            stack.insert(0, basename.into());
        }
        fonts.families.insert(family, stack);
    }
    ctx.set_fonts(fonts);
    let mut s = (*ctx.style()).clone();
    s.visuals = Visuals::light();
    s.visuals.panel_fill = FACE;
    s.visuals.window_fill = FACE;
    s.visuals.override_text_color = Some(INK);
    s.visuals.extreme_bg_color = Color32::WHITE;
    s.visuals.widgets.inactive.bg_fill = FACE;
    s.visuals.widgets.inactive.weak_bg_fill = FACE;
    s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::GRAY);
    s.visuals.widgets.inactive.corner_radius = CornerRadius::same(2);
    s.spacing.item_spacing = vec2(4., 4.);
    ctx.set_style(s);
}
pub fn banner(ui: &mut Ui, large: bool) {
    let h = if large { 99. } else { 56. };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 2., NAVY);
    let c = r.left_center() + vec2(if large { 43. } else { 35. }, 0.);
    for (dy, w) in [(-8., 22.), (-1., 28.), (6., 16.)] {
        p.line_segment(
            [c + vec2(-w, dy), c + vec2(-7., dy)],
            Stroke::new(3.0_f32, Color32::from_rgb(133, 207, 235)),
        );
    }
    let env = Rect::from_center_size(c + vec2(5., 0.), vec2(31., 23.));
    p.rect_filled(env, 2., Color32::from_rgb(255, 202, 62));
    p.line_segment(
        [env.left_top(), env.center() + vec2(0., 3.)],
        Stroke::new(2.0_f32, NAVY),
    );
    p.line_segment(
        [env.center() + vec2(0., 3.), env.right_top()],
        Stroke::new(2.0_f32, NAVY),
    );
    p.text(
        c + vec2(32., -7.),
        Align2::LEFT_CENTER,
        "VAIM",
        FontId::proportional(if large { 38. } else { 27. }),
        Color32::WHITE,
    );
    p.text(
        c + vec2(34., 15.),
        Align2::LEFT_CENTER,
        "Veilid Analog Instant Messenger",
        FontId::proportional(11.),
        Color32::from_rgb(216, 231, 255),
    );
    if large {
        p.text(
            c + vec2(34., 32.),
            Align2::LEFT_CENTER,
            concat!("Version ", env!("CARGO_PKG_VERSION")),
            FontId::proportional(11.),
            Color32::from_rgb(216, 231, 255),
        );
    }
}
pub fn paper() -> Frame {
    Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0_f32, Color32::GRAY))
        .inner_margin(4)
}
pub fn sound(freq: f32) {
    std::thread::spawn(move || {
        if let Ok((_stream, handle)) = OutputStream::try_default() {
            if let Ok(sink) = Sink::try_new(&handle) {
                for f in [freq, freq * 1.26] {
                    sink.append(
                        SineWave::new(f)
                            .take_duration(Duration::from_millis(62))
                            .amplify(0.07),
                    );
                }
                sink.sleep_until_end();
            }
        }
    });
}

/// Small hand-drawn toolbar pictures stay legible at classic desktop sizes.
pub fn tool_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let response = ui.add_enabled(
        enabled,
        Button::new(format!("\n{label}")).min_size(vec2(65., 39.)),
    );
    let c = response.rect.center_top() + vec2(0., 11.);
    let p = ui.painter();
    let outline = Stroke::new(1.0_f32, if enabled { NAVY } else { Color32::GRAY });
    let fill = if enabled {
        Color32::from_rgb(255, 213, 91)
    } else {
        Color32::LIGHT_GRAY
    };
    match label {
        "IM" => {
            envelope(p, Rect::from_center_size(c, vec2(19., 13.)), fill, outline);
        }
        "Get Info" => {
            p.circle_filled(c, 8., if enabled { NAVY } else { Color32::GRAY });
            p.text(
                c,
                Align2::CENTER_CENTER,
                "i",
                FontId::proportional(14.),
                Color32::WHITE,
            );
        }
        _ => {
            p.circle_filled(c + vec2(-3., -3.), 4., fill);
            p.rect_filled(
                Rect::from_center_size(c + vec2(-3., 5.), vec2(12., 7.)),
                3.,
                if enabled { NAVY } else { Color32::GRAY },
            );
            p.line_segment([c + vec2(4., 1.), c + vec2(12., 1.)], outline);
            p.line_segment([c + vec2(8., -3.), c + vec2(8., 5.)], outline);
        }
    }
    response
}

fn envelope(painter: &Painter, rect: Rect, fill: Color32, outline: Stroke) {
    let fold = rect.center() + vec2(0., 2.);
    painter.rect_filled(rect, 1., fill);
    painter.rect_stroke(rect, 1., outline, StrokeKind::Inside);
    painter.line_segment([rect.left_top(), fold], outline);
    painter.line_segment([fold, rect.right_top()], outline);
}

pub fn unread_envelope(ui: &mut Ui) {
    let (rect, response) = ui.allocate_exact_size(vec2(14., 10.), Sense::hover());
    envelope(
        ui.painter(),
        rect,
        Color32::from_rgb(255, 213, 91),
        Stroke::new(1.0_f32, NAVY),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, ui.is_enabled(), "Unread IM"));
    response.on_hover_text("Unread IM");
}

pub fn delivery_check(ui: &mut Ui) {
    let (rect, response) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
    let center = rect.center();
    let bend = center + vec2(-1., 3.);
    let stroke = Stroke::new(1.5_f32, ui.visuals().text_color());
    let painter = ui.painter();
    painter.line_segment([center + vec2(-4., 0.), bend], stroke);
    painter.line_segment([bend, center + vec2(4., -3.)], stroke);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, ui.is_enabled(), "Delivered"));
    response.on_hover_text("Delivered");
}

pub fn buddy_mark(ui: &mut Ui, status: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(12., 14.), Sense::hover());
    let c = r.center();
    let p = ui.painter();
    match status {
        "Away" => {
            let note = Rect::from_center_size(c, vec2(10., 11.));
            p.rect_filled(note, 0., Color32::from_rgb(255, 221, 93));
            p.rect_stroke(
                note,
                0.,
                Stroke::new(1.0_f32, Color32::from_rgb(155, 117, 30)),
                StrokeKind::Inside,
            );
            for y in [-2., 1.] {
                p.line_segment(
                    [c + vec2(-3., y), c + vec2(2., y)],
                    Stroke::new(1.0_f32, Color32::from_rgb(155, 117, 30)),
                );
            }
        }
        "Online" => {
            p.circle_filled(c, 4., Color32::from_rgb(44, 132, 69));
        }
        "Pending" => {
            p.text(
                c,
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional(12.),
                INK,
            );
        }
        _ => {
            p.circle_stroke(c, 4., Stroke::new(1.0_f32, Color32::GRAY));
        }
    }
}

pub fn bold_family(mono: bool) -> FontFamily {
    FontFamily::Name(if mono { "bold-mono" } else { "bold-sans" }.into())
}
