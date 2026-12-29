use super::{bold_family, styled, Line, Style, NAVY};
use eframe::egui::{
    text::LayoutJob, text_selection::LabelSelectionState, Color32, CursorIcon, FontSelection,
    Galley, Id, Label, OpenUrl, Pos2, Rect, RichText, Sense, Stroke, Ui, WidgetInfo, WidgetType,
};
use linkify::{LinkFinder, LinkKind};
use std::{borrow::Cow, ops::Range};
use url::Url;

pub(super) struct WebLink {
    bytes: Range<usize>,
    chars: Range<usize>,
    target: Url,
}

fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
}

// Only change the scanner's view. Keep byte offsets into the original message
// for both the visible text and the browser target.
fn scan_text(text: &str) -> Cow<'_, str> {
    // linkify 0.12 stops at '#' directly after a host.
    let mut scan = if text.contains('#') {
        Cow::Owned(text.replace('#', "?"))
    } else {
        Cow::Borrowed(text)
    };
    // A dot is legal in a scheme, so "still...https" looks like one scheme.
    // Both forms of ellipsis occupy three UTF-8 bytes.
    for (i, _) in text.match_indices(['h', 'H', 'w', 'W']) {
        let before = &text[..i];
        if (before.ends_with("...") || before.ends_with('…'))
            && ["https://", "http://", "www."]
                .iter()
                .any(|prefix| starts_with_ignore_ascii_case(&text[i..], prefix))
        {
            scan.to_mut().replace_range(i - 3..i, "   ");
        }
    }
    scan
}

// Transcript lines keep these ranges for the session so redraws don't reparse old IMs.
pub(super) fn find(text: &str) -> Vec<WebLink> {
    let scan = scan_text(text);
    let mut last_byte = 0;
    let mut last_char = 0;
    LinkFinder::new()
        .kinds(&[LinkKind::Url])
        .url_must_have_scheme(false)
        .links(&scan)
        .filter_map(|link| {
            let range = link.start()..link.end();
            let address = &text[range.clone()];
            // Only infer a scheme for www. addresses. VAIM invites also contain a dot.
            let target = if starts_with_ignore_ascii_case(address, "www.") {
                Url::parse(&format!("https://{address}"))
            } else {
                Url::parse(address)
            }
            .ok()?;
            if !matches!(target.scheme(), "http" | "https")
                || !target.has_host()
                || !target.username().is_empty()
                || target.password().is_some()
            {
                return None;
            }
            // linkify reports byte offsets, but egui lays out one glyph per character.
            let start = last_char + text[last_byte..range.start].chars().count();
            last_char = start + address.chars().count();
            last_byte = range.end;
            Some(WebLink {
                bytes: range,
                chars: start..last_char,
                target,
            })
        })
        .collect()
}

pub(super) fn paragraph(ui: &mut Ui, text: &str, style: &Style) {
    show(ui, LayoutJob::default(), text, style, &find(text));
}

pub(super) fn message(ui: &mut Ui, sender: &str, line: &Line) {
    // Lay out the sender and message together. With separate labels, egui 0.33
    // can subtract the sender's indent again when a later word fills a whole row.
    let mut job = LayoutJob::default();
    if line.note.auto {
        append(ui, &mut job, RichText::new("Auto response from ").italics());
    }
    let color = if line.mine {
        Color32::from_rgb(164, 18, 33)
    } else {
        NAVY
    };
    append(
        ui,
        &mut job,
        RichText::new(format!("{sender}: "))
            .family(bold_family(false))
            .color(color),
    );
    show(ui, job, &line.note.text, &line.note.style, &line.links);
}

fn append(ui: &Ui, job: &mut LayoutJob, text: RichText) {
    text.append_to(job, ui.style(), FontSelection::Default, ui.text_valign());
}

fn show(ui: &mut Ui, mut job: LayoutJob, text: &str, style: &Style, links: &[WebLink]) {
    let prefix_chars = job.text.chars().count();
    let mut start = 0;
    for link in links {
        if start < link.bytes.start {
            append(ui, &mut job, styled(&text[start..link.bytes.start], style));
        }
        let label = styled(&text[link.bytes.clone()], style)
            .color(ui.visuals().hyperlink_color)
            .underline();
        append(ui, &mut job, label);
        start = link.bytes.end;
    }
    if start < text.len() || job.sections.is_empty() {
        append(ui, &mut job, styled(&text[start..], style));
    }

    let label = Label::new(job).wrap();
    if links.is_empty() {
        ui.add(label);
        return;
    }
    let (pos, galley, response) = label.selectable(true).layout_in_ui(ui);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, ui.is_enabled(), galley.text()));
    if !ui.is_rect_visible(response.rect) {
        return;
    }

    LabelSelectionState::label_text_selection(
        ui,
        &response,
        pos,
        galley.clone(),
        ui.visuals().text_color(),
        Stroke::NONE,
    );
    link_targets(ui, response.id, pos, &galley, prefix_chars, links);
}

// Intersect each URL with its rendered rows. One big rectangle would also
// capture clicks on the text before and after a wrapped link.
fn link_targets(ui: &Ui, id: Id, pos: Pos2, galley: &Galley, prefix: usize, links: &[WebLink]) {
    let mut links = links.iter().peekable();
    let mut first = 0;
    for (index, row) in galley.rows.iter().enumerate() {
        let end = first + row.glyphs.len();
        while let Some(link) = links.peek() {
            let start = prefix + link.chars.start;
            let stop = prefix + link.chars.end;
            if start >= end {
                break;
            }
            let left = row.x_offset(start.saturating_sub(first));
            let right = row.x_offset(stop.min(end) - first);
            let rect = Rect::from_x_y_ranges(left..=right, 0.0..=row.height())
                .translate(pos.to_vec2() + row.pos.to_vec2());
            link_target(ui, id.with((start, index)), rect, &link.target);
            if stop > end {
                break;
            }
            links.next();
        }
        first += row.char_count_including_newline();
    }
}

fn link_target(ui: &Ui, id: Id, rect: Rect, target: &Url) {
    let hit = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| WidgetInfo::labeled(WidgetType::Link, ui.is_enabled(), target.as_str()));
    let new_tab = hit.clicked_with_open_in_background();
    if hit.clicked() || new_tab {
        ui.ctx().open_url(OpenUrl {
            url: target.to_string(),
            new_tab,
        });
    }
    if ui.style().url_in_tooltip {
        hit.on_hover_text(target.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::find;
    use crate::ui::{App, Dialog, Settings};
    use eframe::egui::*;

    #[test]
    fn web_links_preserve_the_displayed_text_and_exclude_surrounding_punctuation() {
        let text = "Café (https://example.org/wiki/Track_(song)),\nWWW.Example.com/play?a=1&b=2#intro! http://localhost:8080/";
        let links = find(text);
        let found: Vec<_> = links
            .iter()
            .map(|link| (&text[link.bytes.clone()], link.target.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (
                    "https://example.org/wiki/Track_(song)",
                    "https://example.org/wiki/Track_(song)"
                ),
                (
                    "WWW.Example.com/play?a=1&b=2#intro",
                    "https://www.example.com/play?a=1&b=2#intro"
                ),
                ("http://localhost:8080/", "http://localhost:8080/"),
            ]
        );
    }

    #[test]
    fn a_fragment_immediately_after_the_host_is_part_of_the_link() {
        let text = "Read https://example.org#faq.";
        let links = find(text);
        assert_eq!(&text[links[0].bytes.clone()], "https://example.org#faq");
        assert_eq!(links[0].target.as_str(), "https://example.org/#faq");
    }

    #[test]
    fn an_ellipsis_between_a_word_and_a_web_address_stays_outside_the_link() {
        for address in [
            "https://example.org/compare/one...two#commits",
            "http://example.org/page",
            "www.example.org/page",
        ] {
            for dots in ["...", "…"] {
                let text = format!("And if still{dots}{address}.");
                let links = find(&text);
                assert_eq!(links.len(), 1, "{text}");
                assert_eq!(&text[links[0].bytes.clone()], address);
            }
        }
    }

    #[test]
    fn long_unbroken_text_after_words_stays_inside_the_transcript() {
        let mut app = App::new(Default::default(), Settings::default());
        app.preview();
        app.prefs.name = "cassetteKid1989".into();
        app.prefs.style.font = 1;
        let id = app.live.keys().next().unwrap().clone();
        let body = format!("And if still...{}", "x".repeat(120));
        app.post(&id, body.clone());
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        for (width, scale) in [(340., 1.), (475., 1.25), (520., 2.), (340., 2.)] {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 530.))),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let frame = ctx.run(input, |ctx| app.windows(ctx));
            let (text, clip) = frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text().contains(&body) => {
                        Some((text, shape.clip_rect))
                    }
                    _ => None,
                })
                .unwrap();
            assert!(text.galley.rows.len() > 1);
            assert_eq!(text.galley.pixels_per_point, scale);
            for row in &text.galley.rows {
                let rect = row
                    .rect_without_leading_space()
                    .translate(text.pos.to_vec2());
                assert!(
                    clip.contains_rect(rect),
                    "row {rect:?} outside {clip:?} at {width}"
                );
            }
        }
    }

    #[test]
    fn resizing_with_a_long_message_above_the_view_keeps_later_senders_aligned() {
        let mut app = App::new(Default::default(), Settings::default());
        app.preview();
        app.prefs.name = "mixtapeFan1989".into();
        app.prefs.style.font = 1;
        let id = app
            .live
            .iter()
            .find(|(_, b)| b.away.is_none())
            .unwrap()
            .0
            .clone();
        app.post(
            &id,
            "And if still...https://github.com/garrettmickley/VAIM/releases/tag/v1.0.0-beta.7"
                .into(),
        );
        // Each post also gets a reply in the demo. Scroll the URL out of sight.
        for _ in 0..12 {
            app.post(&id, "Short message".into());
        }
        app.chats.get_mut(&id).unwrap().draft = "Still typing".into();
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let mut left = None;
        for width in [860., 515., 475., 340., 515., 860.] {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 451.))),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(2.);
            // Let the scroll area follow the bottom after the text reflows.
            let _ = ctx.run(input.clone(), |ctx| app.windows(ctx));
            let frame = ctx.run(input, |ctx| app.windows(ctx));
            let mut visible = 0;
            for shape in &frame.shapes {
                let Shape::Text(text) = &shape.shape else {
                    continue;
                };
                let line = text.galley.text();
                assert!(
                    !line.contains("https://"),
                    "test URL should be above the view"
                );
                if line.starts_with("mixtapeFan1989:") || line.starts_with("Auto response from") {
                    assert_eq!(text.pos.x, *left.get_or_insert(text.pos.x), "width {width}");
                    visible += 1;
                }
            }
            assert!(visible >= 2, "missing senders at width {width}");
        }
        assert_eq!(app.chats[&id].draft, "Still typing");
    }

    #[test]
    fn invites_and_non_web_targets_stay_plain_text() {
        for text in [
            "vaim1.eyJpZCI6ImFiYyJ9",
            "me@example.org file:///tmp/example.txt ftp://www.example.org/file",
            "javascript:alert(1) mailto:friend@example.org still...ftp://www.example.org/file",
            "https://example.org@other.example/path",
            "https:// http://example.org:99999/path",
        ] {
            assert!(find(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn clicks_in_a_wrapped_im_and_its_auto_reply_open_only_the_selected_link() {
        let mut app = App::new(Default::default(), Settings::default());
        app.preview();
        let (id, away) = app
            .live
            .iter_mut()
            .find_map(|(id, buddy)| Some((id.clone(), buddy.away.as_mut()?)))
            .unwrap();
        let song = "https://example.org/music/long-album-title?track=1&repeat=true#chorus";
        away.text = format!("Café…www.example.org/music.\nPlay {song}");
        let url = "https://github.com/garrettmickley/VAIM/releases/tag/v1.0.0-beta.7";
        app.prefs.name = "cassetteKid1989".into();
        app.prefs.style.font = 1;
        app.post(&id, format!("And if still...{url} please."));
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let mut render = |events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(340., 510.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.windows(ctx),
            )
        };
        render(vec![]);
        let frame = render(vec![]);
        let urls = |out: FullOutput| {
            out.platform_output
                .commands
                .into_iter()
                .filter_map(|command| match command {
                    OutputCommand::OpenUrl(open) => Some(open.url),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        // Use the positions of the actual rendered glyphs, independent of
        // the link detector and hit testing code.
        let positions = |needle: &str| {
            let text = frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text().contains(needle) => Some(text),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text {needle}"));
            let full = text.galley.text();
            let start = full[..full.find(needle).unwrap()]
                .chars()
                .filter(|&ch| ch != '\n')
                .count();
            text.galley
                .rows
                .iter()
                .flat_map(|row| {
                    row.glyphs.iter().map(move |glyph| {
                        text.pos + row.pos.to_vec2() + glyph.logical_rect().center().to_vec2()
                    })
                })
                .skip(start)
                .take(needle.chars().count())
                .collect::<Vec<_>>()
        };
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let glyphs = positions(url);
        let start = glyphs[0] - vec2(1., 0.);
        let end = *glyphs.last().unwrap() + vec2(1., 0.);
        let hover = render(vec![Event::PointerMoved(start)]);
        assert_eq!(hover.platform_output.cursor_icon, CursorIcon::PointingHand);
        assert!(urls(render(vec![pointer(start, true)])).is_empty());
        assert!(urls(render(vec![Event::PointerMoved(end)])).is_empty());
        assert!(urls(render(vec![pointer(end, false)])).is_empty());
        let copy = render(vec![Event::Copy]);
        assert!(
            copy.platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd, OutputCommand::CopyText(text) if text == url)),
            "{:?}",
            copy.platform_output.commands
        );

        let mut click = |pos| {
            assert!(urls(render(vec![Event::PointerMoved(pos), pointer(pos, true)])).is_empty());
            urls(render(vec![pointer(pos, false)]))
        };
        assert!(click(*positions("still...").last().unwrap()).is_empty());
        assert!(click(positions("please.")[0]).is_empty());
        let mut rows = glyphs;
        rows.dedup_by_key(|pos| pos.y as i32);
        assert!(rows.len() > 1);
        for pos in rows {
            assert_eq!(click(pos), [url]);
        }
        assert_eq!(
            click(positions("www.example.org/music")[0]),
            ["https://www.example.org/music"]
        );
        assert!(click(*positions("music.").last().unwrap()).is_empty());
        assert_eq!(click(*positions(song).last().unwrap()), [song]);
        assert!(urls(frame).is_empty());
    }

    #[test]
    fn buddy_info_keeps_formatting_around_links_in_profiles_and_away_messages() {
        let mut app = App::new(Default::default(), Settings::default());
        app.preview();
        let (id, buddy) = app.live.iter_mut().find(|(_, b)| b.away.is_some()).unwrap();
        app.selected = id.clone();
        app.dialog = Some(Dialog::Info);
        buddy.profile = "Music: https://example.org/one and https://example.org/two".into();
        buddy.style.bold = true;
        let away = buddy.away.as_mut().unwrap();
        away.text = "Playing www.example.org/live".into();
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let frame = ctx.run(Default::default(), |ctx| app.dialog(ctx));
        let format = |name: &str| {
            frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) => text
                        .galley
                        .job
                        .sections
                        .iter()
                        .find(|s| &text.galley.text()[s.byte_range.clone()] == name)
                        .map(|s| &s.format),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label {name}"))
        };
        assert!(format("Playing ").italics);
        assert!(format("www.example.org/live").italics);
        assert!(format(" and ").underline.is_empty());
        for link in ["https://example.org/one", "https://example.org/two"] {
            assert_eq!(format(link).font_id, format("Music: ").font_id);
            assert!(!format(link).underline.is_empty());
        }
    }
}
