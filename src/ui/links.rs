use super::{styled, Style};
use eframe::egui::{Label, Ui};
use linkify::{LinkFinder, LinkKind};
use std::ops::Range;
use url::Url;

pub(super) struct WebLink {
    range: Range<usize>,
    target: Url,
}

// Transcript lines keep these ranges for the session so redraws don't reparse old IMs.
pub(super) fn find(text: &str) -> Vec<WebLink> {
    // linkify 0.12 stops at '#' directly after a host. Scan it as a same-width
    // '?' so the fragment is included, then take the actual URL from the original.
    let scan = text.contains('#').then(|| text.replace('#', "?"));
    LinkFinder::new()
        .kinds(&[LinkKind::Url])
        .url_must_have_scheme(false)
        .links(scan.as_deref().unwrap_or(text))
        .filter_map(|link| {
            let range = link.start()..link.end();
            let address = &text[range.clone()];
            // Only infer a scheme for www. addresses. VAIM invites also contain a dot.
            let target = if address
                .get(..4)
                .is_some_and(|s| s.eq_ignore_ascii_case("www."))
            {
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
            Some(WebLink { range, target })
        })
        .collect()
}

pub(super) fn paragraph(ui: &mut Ui, text: &str, style: &Style) {
    let links = find(text);
    if links.is_empty() {
        ui.add(Label::new(styled(text, style)).wrap());
    } else {
        ui.horizontal_wrapped(|ui| inline(ui, text, style, &links));
    }
}

// The IM window already has a wrapped row for the sender, body and delivery status.
pub(super) fn inline(ui: &mut Ui, text: &str, style: &Style, links: &[WebLink]) {
    if links.is_empty() {
        ui.label(styled(text, style));
        return;
    }
    // Preserve the original whitespace between spans and the gap before the receipt.
    let spacing = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 0.0;
    let mut start = 0;
    for link in links {
        if start < link.range.start {
            ui.label(styled(&text[start..link.range.start], style));
        }
        if link.range.end == text.len() {
            ui.spacing_mut().item_spacing.x = spacing;
        }
        let label = styled(&text[link.range.clone()], style)
            .color(ui.visuals().hyperlink_color)
            .underline();
        ui.hyperlink_to(label, &link.target);
        start = link.range.end;
    }
    if start < text.len() {
        ui.spacing_mut().item_spacing.x = spacing;
        ui.label(styled(&text[start..], style));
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
            .map(|link| (&text[link.range.clone()], link.target.as_str()))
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
        assert_eq!(&text[links[0].range.clone()], "https://example.org#faq");
        assert_eq!(links[0].target.as_str(), "https://example.org/#faq");
    }

    #[test]
    fn invites_and_non_web_targets_stay_plain_text() {
        for text in [
            "vaim1.eyJpZCI6ImFiYyJ9",
            "me@example.org file:///tmp/example.txt ftp://www.example.org/file",
            "javascript:alert(1) mailto:friend@example.org",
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
        away.text = "See www.example.org/music.".into();
        let url = "https://example.org/music/long-album-title?track=1&repeat=true#chorus";
        app.post(&id, format!("Play {url} please."));
        let ctx = Context::default();
        crate::classic::theme(&ctx);
        let mut render = |events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(340., 370.))),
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
        let label = |name: &str| {
            frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == name => Some(text),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label {name}"))
        };
        let link = label(url);
        assert!(link.galley.rows.len() > 1);
        let mut click = |pos| {
            let pointer = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            assert!(urls(render(vec![Event::PointerMoved(pos), pointer(true)])).is_empty());
            urls(render(vec![pointer(false)]))
        };
        assert!(click(label("Play ").visual_bounding_rect().center()).is_empty());
        for row in link.galley.rows.iter().filter(|row| !row.glyphs.is_empty()) {
            let pos = link.pos + row.rect_without_leading_space().center().to_vec2();
            assert_eq!(click(pos), [url]);
        }
        assert_eq!(
            click(
                label("www.example.org/music")
                    .visual_bounding_rect()
                    .center()
            ),
            ["https://www.example.org/music"]
        );
        assert!(click(label(".").visual_bounding_rect().center()).is_empty());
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
                    Shape::Text(text) if text.galley.text() == name => {
                        Some(&text.galley.job.sections[0].format)
                    }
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
