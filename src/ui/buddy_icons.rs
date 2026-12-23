use super::*;
use crate::buddy_icons::{bundled, decode, extension, read_import, DecodedIcon};
use std::{cell::RefCell, io::Write, mem, path::Path};

pub(super) struct ProfileDraft {
    profile: String,
    style: Style,
    show_icon: bool,
    custom_icon: Option<String>,
    preview_bytes: Option<Vec<u8>>,
    issue: String,
}

impl ProfileDraft {
    fn new(prefs: &Settings) -> Self {
        Self {
            profile: prefs.profile.clone(),
            style: prefs.profile_style.clone(),
            show_icon: prefs.show_icon,
            custom_icon: prefs.custom_icon.clone(),
            preview_bytes: prefs
                .custom_icon
                .as_deref()
                .and_then(crate::icon_transfer::original),
            issue: String::new(),
        }
    }

    fn remove_icon(&mut self) {
        self.show_icon = false;
        self.custom_icon = None;
        self.preview_bytes = None;
        self.issue.clear();
    }

    fn import(&mut self, path: &Path) {
        match read_import(path) {
            Ok(bytes) => {
                self.show_icon = true;
                self.custom_icon = Some(encode(&bytes));
                self.preview_bytes = Some(bytes);
                self.issue.clear();
            }
            Err(e) => self.issue = e.to_string(),
        }
    }

    fn exchange(&mut self, prefs: &mut Settings) {
        mem::swap(&mut self.profile, &mut prefs.profile);
        mem::swap(&mut self.style, &mut prefs.profile_style);
        mem::swap(&mut self.show_icon, &mut prefs.show_icon);
        mem::swap(&mut self.custom_icon, &mut prefs.custom_icon);
    }
}

struct CachedIcon {
    decoded: DecodedIcon,
    poster: TextureHandle,
    moving: Option<(usize, TextureHandle)>,
    started: Option<Instant>,
    used_this_pass: bool,
}

#[derive(Default)]
pub(super) struct IconTextures {
    entries: RefCell<BTreeMap<Vec<u8>, CachedIcon>>,
}

pub(super) struct DisplayIcon {
    texture: TextureHandle,
    size: Vec2,
    next_frame: Option<Duration>,
}

impl DisplayIcon {
    fn image(&self, name: &str) -> Image<'static> {
        Image::new((self.texture.id(), self.size))
            .fit_to_exact_size(self.size)
            .alt_text(name)
    }

    fn show(&self, ui: &mut Ui, name: &str) -> Response {
        let response = ui.add(self.image(name));
        if let Some(delay) = self.next_frame {
            if ui.is_rect_visible(response.rect)
                && ui.input(|i| i.viewport().minimized != Some(true))
            {
                ui.ctx().request_repaint_after_for(delay, ViewportId::ROOT);
            }
        }
        response
    }
}

impl IconTextures {
    pub(super) fn clear(&mut self) {
        self.entries.get_mut().clear();
    }

    pub(super) fn finish_pass(&mut self) {
        self.entries
            .get_mut()
            .retain(|_, icon| mem::take(&mut icon.used_this_pass));
    }

    pub(super) fn frame(&self, ctx: &Context, bytes: &[u8], animate: bool) -> Option<DisplayIcon> {
        let mut entries = self.entries.borrow_mut();
        if !entries.contains_key(bytes) {
            let decoded = decode(bytes).ok()?;
            let pixels =
                ColorImage::from_rgba_unmultiplied([decoded.size; 2], &decoded.frames[0].rgba);
            let poster = ctx.load_texture("Buddy icon", pixels, TextureOptions::NEAREST);
            entries.insert(
                bytes.to_vec(),
                CachedIcon {
                    decoded,
                    poster,
                    moving: None,
                    started: None,
                    used_this_pass: true,
                },
            );
        }
        let entry = entries.get_mut(bytes)?;
        entry.used_this_pass = true;
        let (index, next_frame) = if animate {
            entry
                .decoded
                .frame_at(entry.started.get_or_insert_with(Instant::now).elapsed())
        } else {
            (0, None)
        };
        let size = entry.decoded.size;
        let texture = if index == 0 {
            &entry.poster
        } else {
            if entry
                .moving
                .as_ref()
                .is_none_or(|(current, _)| *current != index)
            {
                let pixels = ColorImage::from_rgba_unmultiplied(
                    [size; 2],
                    &entry.decoded.frames[index].rgba,
                );
                if let Some((current, texture)) = &mut entry.moving {
                    texture.set(pixels, TextureOptions::NEAREST);
                    *current = index;
                } else {
                    entry.moving = Some((
                        index,
                        ctx.load_texture("Animated buddy icon", pixels, TextureOptions::NEAREST),
                    ));
                }
            }
            &entry.moving.as_ref()?.1
        };
        Some(DisplayIcon {
            texture: texture.clone(),
            size: Vec2::splat(size as f32),
            next_frame,
        })
    }
}

impl App {
    pub(super) fn begin_profile_edit(&mut self) {
        self.profile_draft = Some(ProfileDraft::new(&self.prefs));
        self.issue.clear();
    }

    pub(super) fn cancel_profile_edit(&mut self) {
        self.profile_draft = None;
        self.dialog = None;
    }

    fn commit_profile_edit(&mut self) {
        let Some(mut draft) = self.profile_draft.take() else {
            return;
        };
        draft.exchange(&mut self.prefs);
        match self.save_profile() {
            Ok(()) => {
                self.broadcast(self.presence());
                self.dialog = None;
            }
            Err(error) => {
                draft.exchange(&mut self.prefs);
                draft.issue = format!("Could not save your profile: {error}");
                self.profile_draft = Some(draft);
            }
        }
    }

    pub(super) fn edit_profile_ui(&mut self, ui: &mut Ui) {
        let Some(draft) = self.profile_draft.as_mut() else {
            return;
        };
        let textures = &self.icon_textures;
        let mut save = false;
        let mut cancel = false;
        ScrollArea::vertical().show(ui, |ui| {
            ui.strong("Buddy icon");
            ui.horizontal(|ui| {
                if draft.show_icon {
                    let (bytes, alt) = if draft.custom_icon.is_some() {
                        (draft.preview_bytes.as_deref(), "Current buddy icon")
                    } else {
                        let saved = bundled(self.prefs.icon);
                        (Some(saved.bytes), saved.name)
                    };
                    if let Some(frame) =
                        bytes.and_then(|bytes| textures.frame(ui.ctx(), bytes, true))
                    {
                        frame.show(ui, alt);
                    } else {
                        ui.label("Icon unavailable");
                    }
                } else {
                    ui.label("No buddy icon");
                }
                if ui.button("Upload…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Buddy icons", &["gif", "jpg", "jpeg"])
                        .pick_file()
                    {
                        draft.import(&path);
                    }
                }
                if draft.show_icon && ui.button("Remove Icon").clicked() {
                    draft.remove_icon();
                }
            });
            ui.small("48×48 or 50×50 GIF or JPG, under 7,168 bytes.");
            ui.separator();
            ui.label("Personal profile");
            ui.add(
                TextEdit::multiline(&mut draft.profile)
                    .char_limit(1000)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
            style_picker(ui, &mut draft.style);
            if !draft.issue.is_empty() {
                ui.label(&draft.issue);
            }
            ui.horizontal(|ui| {
                save = ui.button("Save Profile").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if save {
            self.commit_profile_edit();
        } else if cancel {
            self.cancel_profile_edit();
        }
    }

    pub(super) fn buddy_info_ui(&mut self, ui: &mut Ui) {
        let Some(buddy) = self.prefs.buddies.get(&self.selected) else {
            ui.label("Select a buddy first.");
            return;
        };
        let Some(live) = self.live.get(&self.selected) else {
            ui.heading(&buddy.card.name);
            ui.label(if buddy.accepted {
                "Offline"
            } else {
                "Waiting for buddy approval"
            });
            return;
        };
        let bytes = self.peer_icon_bytes(&self.selected);
        let frame = bytes.and_then(|bytes| self.icon_textures.frame(ui.ctx(), bytes, true));
        ui.horizontal(|ui| {
            if let Some(frame) = &frame {
                frame.show(ui, "Buddy icon");
            }
            ui.heading(&buddy.card.name);
        });
        let save = frame.is_some() && ui.button("Save Buddy Icon As…").clicked();
        if let Some(away) = &live.away {
            ui.strong("Away Message");
            links::paragraph(ui, &away.text, &away.style);
        } else {
            ui.label("Available");
        }
        ui.separator();
        links::paragraph(ui, &live.profile, &live.style);
        if save {
            if let Some((bytes, ext)) = bytes.and_then(|bytes| Some((bytes, extension(bytes)?))) {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Buddy icon", &[ext])
                    .set_file_name(format!("Buddy Icon.{ext}"))
                    .save_file()
                {
                    self.issue = match export_icon(&path, bytes) {
                        Ok(()) => format!("Saved buddy icon to {}.", path.display()),
                        Err(e) => format!("Could not save buddy icon: {e}"),
                    };
                }
            }
        }
    }
}

fn export_icon(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    file.write_all(bytes)?;
    file.persist(path)?;
    Ok(())
}

pub(super) fn editor_id(peer: &str) -> Id {
    Id::new(("im-editor", peer))
}

pub(super) fn composer(
    ui: &mut Ui,
    peer: &str,
    draft: &mut String,
    icon: Option<&DisplayIcon>,
    height: f32,
) -> Response {
    let row = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Min), |ui| {
        if let Some(icon) = icon {
            icon.show(ui, "Buddy icon");
        }
        // Keep the border fixed while the text scrolls inside it.
        let id = editor_id(peer);
        let stroke = if ui.memory(|m| m.has_focus(id)) {
            ui.visuals().selection.stroke
        } else {
            ui.visuals().widgets.inactive.bg_stroke
        };
        Frame::new()
            .fill(ui.visuals().text_edit_bg_color())
            .stroke(stroke)
            .inner_margin(Margin::symmetric(4, 3))
            .show(ui, |ui| {
                ui.visuals_mut().clip_rect_margin = 0.;
                ui.spacing_mut().scroll = style::ScrollStyle {
                    bar_width: 12.,
                    foreground_color: true,
                    ..style::ScrollStyle::solid()
                };
                ScrollArea::vertical()
                    .id_salt(("im-draft", peer))
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.)
                    .animated(false)
                    .show(ui, |ui| draft_editor(ui, id, draft))
                    .inner
            })
            .inner
    })
    .inner
}

fn draft_editor(ui: &mut Ui, id: Id, draft: &mut String) -> Response {
    let size = ui.available_size();
    let resized = ui
        .ctx()
        .read_response(id)
        .is_some_and(|previous| (previous.interact_rect.size() - size).length() > 1.);
    let editor = TextEdit::multiline(draft)
        .id(id)
        .frame(false)
        .margin(Margin::ZERO)
        .char_limit(3000)
        .desired_width(f32::INFINITY)
        .desired_rows(1)
        // Rounding the content up to a physical pixel can otherwise create overflow.
        .min_size(vec2(size.x, ui.clip_rect().height().floor()))
        .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
        .show(ui);
    // The scrollbar takes width when it appears. Follow the caret after rewrapping,
    // but let the user scroll away from it when the layout is stable.
    if resized && editor.response.has_focus() {
        if let Some(cursor) = editor.cursor_range {
            let caret = editor.galley.pos_from_cursor(cursor.primary);
            ui.scroll_to_rect(caret.translate(editor.galley_pos.to_vec2()), None);
        }
    }
    editor.response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buddy_icons::BUNDLED;
    use eframe::egui::Event;

    #[test]
    fn displayed_icons_stay_cached_until_their_views_close() {
        let ctx = Context::default();
        let mut textures = IconTextures::default();
        let originals: Vec<_> = (0..32)
            .map(|index| {
                let mut gif = BUNDLED[0].bytes.to_vec();
                assert_eq!(gif.pop(), Some(0x3b));
                gif.extend([0x21, 0xfe, 1, index, 0, 0x3b]);
                gif
            })
            .collect();
        let posters: Vec<_> = originals
            .iter()
            .map(|bytes| textures.frame(&ctx, bytes, false).unwrap().texture.id())
            .collect();
        textures.finish_pass();
        for (bytes, poster) in originals.iter().zip(posters) {
            assert_eq!(
                textures.frame(&ctx, bytes, false).unwrap().texture.id(),
                poster
            );
        }
        textures.finish_pass();
        textures.frame(&ctx, &originals[0], false);
        textures.finish_pass();
        assert_eq!(textures.entries.borrow().len(), 1);
    }

    #[test]
    fn preview_cancel_and_failed_save_preserve_published_profile() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().join("profile.json"), Settings::default());
        app.prefs.profile = "Original".into();
        app.prefs.icon = 1;
        app.prefs.show_icon = true;
        app.begin_profile_edit();
        app.profile_draft.as_mut().unwrap().remove_icon();
        app.cancel_profile_edit();
        app.begin_profile_edit();
        let draft = app.profile_draft.as_mut().unwrap();
        assert!(draft.show_icon);
        draft.remove_icon();
        assert!(!draft.show_icon);
        draft.profile = "New profile".into();
        draft.style.bold = true;
        let source = dir.path().join("a.gif");
        std::fs::write(&source, BUNDLED[3].bytes).unwrap();
        draft.import(&source);
        assert!(draft.show_icon);
        assert_eq!(draft.preview_bytes.as_deref(), Some(BUNDLED[3].bytes));
        std::fs::write(&source, b"broken").unwrap();
        draft.import(&source);
        assert!(!draft.issue.is_empty());
        assert_eq!(draft.preview_bytes.as_deref(), Some(BUNDLED[3].bytes));
        assert!(app.prefs.custom_icon.is_none());
        assert!(
            matches!(app.presence(), Body::Presence { profile, icon: 1, icon_hash: None, .. } if profile == "Original")
        );

        // A missing vault forces a save error. The user can retry the same edit.
        app.commit_profile_edit();
        assert!(!app.prefs.profile_style.bold);
        assert!(app.prefs.custom_icon.is_none());
        assert_eq!(app.prefs.profile, "Original");
        assert!(app
            .profile_draft
            .as_ref()
            .unwrap()
            .issue
            .contains("Could not save"));
        app.vault = Some(Vault::create("test password").unwrap().0);
        app.commit_profile_edit();
        assert!(app.profile_draft.is_none());
        let (_, prefs) = Vault::unlock(&app.path, "test password", false).unwrap();
        assert!(prefs.profile_style.bold);
        assert_eq!(prefs.profile, "New profile");
        assert!(prefs.show_icon);
        assert_eq!(prefs.custom_icon, Some(encode(BUNDLED[3].bytes)));
        app.begin_profile_edit();
        app.profile_draft.as_mut().unwrap().remove_icon();
        assert!(app.prefs.show_icon);
        app.commit_profile_edit();
        let (_, prefs) = Vault::unlock(&app.path, "test password", false).unwrap();
        assert!(!prefs.show_icon && prefs.custom_icon.is_none());
    }

    #[test]
    fn save_as_keeps_the_original_file_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("icon.gif");
        export_icon(&path, BUNDLED[0].bytes).unwrap();
        export_icon(&path, BUNDLED[1].bytes).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), BUNDLED[1].bytes);
    }

    #[test]
    fn profile_editor_shows_upload_and_only_the_current_icon() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.dialog = Some(Dialog::Profile);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(355., 315.));
        let ctx = Context::default();
        assert!(!app.prefs.show_icon);
        for legacy_icon in [false, true] {
            app.prefs.show_icon = legacy_icon;
            app.begin_profile_edit();
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| app.dialog(ctx),
            );
            let mut visible = BTreeSet::new();
            let mut images = 0;
            for clipped in &output.shapes {
                if matches!(&clipped.shape, Shape::Rect(rect) if rect.brush.is_some()) {
                    images += 1;
                }
                if let Shape::Text(text) = &clipped.shape {
                    let rect = Rect::from_min_size(text.pos, text.galley.size());
                    if screen.contains_rect(rect) && clipped.clip_rect.contains_rect(rect) {
                        visible.insert(text.galley.text());
                    }
                }
            }
            for label in ["Upload…", "Personal profile", "Save Profile", "Cancel"] {
                assert!(
                    visible.contains(label),
                    "{label} should fit the default profile window"
                );
            }
            assert_eq!(images, usize::from(legacy_icon));
            assert_eq!(visible.contains("No buddy icon"), !legacy_icon);
            assert_eq!(visible.contains("Remove Icon"), legacy_icon);
            assert!(BUNDLED.iter().all(|art| !visible.contains(art.name)));
        }
    }

    #[test]
    fn buddy_info_offers_export_only_for_visible_icons() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.preview();
        app.selected = app.live.keys().next().unwrap().clone();
        let ctx = Context::default();
        for visible in [false, true] {
            app.live.get_mut(&app.selected).unwrap().show_icon = visible;
            let output = ctx.run(RawInput::default(), |ctx| {
                CentralPanel::default().show(ctx, |ui| app.buddy_info_ui(ui));
            });
            let export = output.shapes.iter().any(
                |s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "Save Buddy Icon As…"),
            );
            assert_eq!(export, visible);
        }
    }

    #[test]
    fn minimum_im_window_fits_icon_draft_and_send_controls() {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.preview();
        app.selected = app.live.keys().next().unwrap().clone();
        app.live.get_mut(&app.selected).unwrap().show_icon = true;
        let ctx = Context::default();
        app.open_chat(&ctx);
        for (viewport, size, draft) in [
            (vec2(340., 285.), 48, String::from("Hello!")),
            (vec2(340., 285.), 50, "A longer draft. ".repeat(180)),
            (vec2(475., 370.), 50, String::from("Hello!")),
        ] {
            if size == 50 {
                // This GIF's frame also fits in a 50×50 logical screen.
                let mut original = BUNDLED[0].bytes.to_vec();
                original[6..10].copy_from_slice(&[50, 0, 50, 0]);
                let hash = crate::icon_transfer::fingerprint(&original);
                app.icon_transfers
                    .advertise(&app.selected, Some(&hash), Instant::now());
                app.icon_transfers
                    .receive(&app.selected, &hash, &encode(&original));
            }
            app.chats.get_mut(&app.selected).unwrap().draft = draft.clone();
            let screen = Rect::from_min_size(Pos2::ZERO, viewport);
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| app.windows(ctx),
            );
            let mut icon = None;
            let mut labels = BTreeMap::new();
            for clipped in &output.shapes {
                match &clipped.shape {
                    Shape::Rect(rect) if rect.brush.is_some() => icon = Some(rect.rect),
                    Shape::Text(text) => {
                        let bounds = Rect::from_min_size(text.pos, text.galley.size());
                        labels.insert(text.galley.text(), (bounds, clipped.clip_rect));
                    }
                    _ => (),
                }
            }
            let icon = icon.expect("buddy icon should be visible");
            assert_eq!(icon.size(), Vec2::splat(size as f32));
            assert!(screen.contains_rect(icon));
            let (draft_bounds, draft_clip) = labels[draft.as_str()];
            let displayed = draft_bounds.intersect(draft_clip);
            assert!(displayed.is_positive() && icon.right() < displayed.left());
            assert!(
                (icon.top() - displayed.top()).abs() < 8.,
                "icon and draft should align at the top"
            );
            for label in [
                "Send",
                "Get Info",
                "Your local transcript clears when you sign off.",
            ] {
                let (bounds, clip) = labels[label];
                assert!(
                    screen.contains_rect(bounds) && clip.contains_rect(bounds),
                    "{label} must be visible at {viewport:?}: {bounds:?}, clip {clip:?}"
                );
            }
            let footer = labels["Your local transcript clears when you sign off."].0;
            assert!(
                screen.bottom() - footer.bottom() <= 12.,
                "The footer should sit at the bottom: {footer:?}"
            );
        }
    }

    fn im_window() -> (App, Context) {
        let mut app = App::new(PathBuf::new(), Settings::default());
        app.preview();
        app.selected = app.live.keys().next().unwrap().clone();
        let ctx = Context::default();
        app.open_chat(&ctx);
        crate::classic::theme(&ctx);
        (app, ctx)
    }

    fn draw_im(app: &mut App, ctx: &Context, events: Vec<Event>) -> (Response, FullOutput) {
        let mut editor = None;
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(475., 370.))),
                time: Some(ctx.input(|i| i.time) + 0.1),
                events,
                ..Default::default()
            },
            |ctx| {
                app.windows(ctx);
                editor = ctx.read_response(editor_id(&app.selected));
            },
        );
        (editor.unwrap(), output)
    }

    fn pointer(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn dragging_the_divider_resizes_the_editor_and_keeps_the_draft() {
        let (mut app, ctx) = im_window();
        let id = app.selected.clone();
        app.chats.get_mut(&id).unwrap().draft = "Still typing".into();
        let panel = || {
            panel::PanelState::load(&ctx, Id::new(("im-controls", &id)))
                .unwrap()
                .rect
        };
        let (initial, _) = draw_im(&mut app, &ctx, vec![]);
        assert!(initial.rect.height() >= 80., "{:?}", initial.rect);
        let grip = panel().center_top() + vec2(0., 2.);
        draw_im(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(grip), pointer(grip, true)],
        );
        draw_im(&mut app, &ctx, vec![Event::PointerMoved(pos2(grip.x, 20.))]);
        let (larger, _) = draw_im(&mut app, &ctx, vec![]);
        assert!(larger.rect.height() > initial.rect.height() + 60.);
        assert!(panel().top() >= 99.);
        let end = pos2(grip.x, 350.);
        draw_im(&mut app, &ctx, vec![Event::PointerMoved(end)]);
        draw_im(&mut app, &ctx, vec![pointer(end, false)]);
        let (smaller, _) = draw_im(&mut app, &ctx, vec![]);
        assert!(smaller.rect.height() >= 50. && smaller.rect.height() < initial.rect.height());
        assert_eq!(app.chats[&id].draft, "Still typing");
    }

    #[test]
    fn overflowing_draft_scrolls_to_the_caret_and_can_be_scrolled_back() {
        let (mut app, ctx) = im_window();
        let (empty, _) = draw_im(&mut app, &ctx, vec![]);
        empty.request_focus();
        let draft = "A longer draft that should wrap. ".repeat(80);
        draw_im(&mut app, &ctx, vec![Event::Paste(draft.clone())]);
        for _ in 0..4 {
            draw_im(&mut app, &ctx, vec![]);
        }
        let (bottom, frame) = draw_im(&mut app, &ctx, vec![]);
        assert!(bottom.rect.height() > empty.rect.height());
        assert!(
            (bottom.rect.bottom() - bottom.interact_rect.bottom()).abs() < 1.,
            "end of draft should be visible: {:?} in {:?}",
            bottom.rect,
            bottom.interact_rect
        );
        let track = frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(r)
                    if r.rect.left() > bottom.rect.right()
                        && r.rect.width() >= 10.
                        && (r.rect.height() - empty.rect.height()).abs() < 1. =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("visible scrollbar beside the text even without hovering");
        let pos = track.center_top() + vec2(0., 1.);
        draw_im(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(pos), pointer(pos, true)],
        );
        draw_im(&mut app, &ctx, vec![pointer(pos, false)]);
        let (top, _) = draw_im(&mut app, &ctx, vec![]);
        assert_eq!(top.rect.top(), top.interact_rect.top());
        assert_eq!(app.chats[&app.selected].draft, draft);

        top.request_focus();
        let enter = |modifiers| Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        draw_im(
            &mut app,
            &ctx,
            vec![enter(Modifiers::SHIFT), Event::Text("Done".into())],
        );
        let (end, _) = draw_im(&mut app, &ctx, vec![]);
        let message = format!("{draft}\nDone");
        assert_eq!(app.chats[&app.selected].draft, message);
        assert_eq!(end.rect.bottom(), end.interact_rect.bottom());
        draw_im(&mut app, &ctx, vec![enter(Modifiers::NONE)]);
        let chat = &app.chats[&app.selected];
        assert_eq!(chat.lines[0].note.text, message);
        assert!(chat.draft.is_empty());
        for _ in 0..4 {
            draw_im(&mut app, &ctx, vec![]);
        }
        let (cleared, _) = draw_im(&mut app, &ctx, vec![]);
        assert_eq!(
            cleared.rect, empty.rect,
            "scrollbar should disappear after sending"
        );
    }

    #[test]
    fn short_draft_keeps_full_width_at_different_display_scales() {
        let (mut app, ctx) = im_window();
        app.chats.get_mut(&app.selected).unwrap().draft = "Short draft".into();
        for scale in [1., 1.25, 1.5, 2.] {
            ctx.set_pixels_per_point(scale);
            for _ in 0..6 {
                draw_im(&mut app, &ctx, vec![]);
            }
            let (editor, _) = draw_im(&mut app, &ctx, vec![]);
            assert!(
                editor.rect.right() > 460.,
                "unexpected scrollbar at {scale}: {:?}",
                editor.rect
            );
        }
    }
}
