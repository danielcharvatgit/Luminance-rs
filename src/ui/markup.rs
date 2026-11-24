//! The few Pango-style tags the help texts use (`<b>`, `<i>`, `<tt>` and
//! the `&amp;`-style entities), turned into an egui [`LayoutJob`].

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{FontId, Style, TextStyle};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
}

/// A tag at the start of `s`: (closing, name, length in bytes).
fn tag(s: &str) -> Option<(bool, &str, usize)> {
    let end = s.find('>')?;
    let inner = &s[1..end];
    let (closing, name) = match inner.strip_prefix('/') {
        Some(name) => (true, name),
        None => (false, inner),
    };
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric())).then_some((closing, name, end + 1))
}

/// Splits markup into runs of plain text with their format. Unknown tags
/// are dropped, unknown entities kept as written.
pub fn parse(markup: &str) -> Vec<(String, Format)> {
    let mut runs: Vec<(String, Format)> = Vec::new();
    let mut format = Format::default();
    let mut text = String::new();
    let mut rest = markup;

    let flush = |text: &mut String, runs: &mut Vec<(String, Format)>, format: Format| {
        if !text.is_empty() {
            runs.push((std::mem::take(text), format));
        }
    };

    while let Some(c) = rest.chars().next() {
        match c {
            '<' if tag(rest).is_some() => {
                let (closing, name, len) = tag(rest).unwrap_or_default();
                let mut next = format;
                match name {
                    "b" => next.bold = !closing,
                    "i" => next.italic = !closing,
                    "tt" => next.mono = !closing,
                    _ => {}
                }
                if next != format {
                    flush(&mut text, &mut runs, format);
                    format = next;
                }
                rest = &rest[len..];
            }
            '&' => {
                let entity = rest.find(';').map(|end| (&rest[..=end], end));
                let decoded = entity.and_then(|(e, end)| {
                    let ch = match e {
                        "&amp;" => '&',
                        "&lt;" => '<',
                        "&gt;" => '>',
                        "&quot;" => '"',
                        "&apos;" | "&#39;" => '\'',
                        _ => return None,
                    };
                    Some((ch, end))
                });
                match decoded {
                    Some((ch, end)) => {
                        text.push(ch);
                        rest = &rest[end + 1..];
                    }
                    None => {
                        text.push('&');
                        rest = &rest[1..];
                    }
                }
            }
            _ => {
                text.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    flush(&mut text, &mut runs, format);
    runs
}

/// Escapes text for use in markup.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

pub fn layout(markup: &str, style: &Style) -> LayoutJob {
    let body = TextStyle::Body.resolve(style);
    let mono = FontId::new(body.size * 0.95, TextStyle::Monospace.resolve(style).family);
    let visuals = &style.visuals;
    let mut job = LayoutJob::default();
    for (text, f) in parse(markup) {
        let format = TextFormat {
            font_id: if f.mono { mono.clone() } else { body.clone() },
            color: if f.bold { visuals.strong_text_color() } else { visuals.text_color() },
            italics: f.italic,
            background: if f.mono { visuals.code.bg_color } else { Default::default() },
            ..Default::default()
        };
        job.append(&text, 0.0, format);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Format = Format { bold: true, italic: false, mono: false };
    const TT: Format = Format { bold: false, italic: false, mono: true };
    const PLAIN: Format = Format { bold: false, italic: false, mono: false };

    fn run(s: &str, f: Format) -> (String, Format) {
        (s.to_string(), f)
    }

    #[test]
    fn tags_and_entities() {
        assert_eq!(parse("<b>Title</b>\nbody"), vec![run("Title", B), run("\nbody", PLAIN)]);
        assert_eq!(
            parse("run <tt>a &amp;&amp; b</tt> &lt;x&gt;"),
            vec![run("run ", PLAIN), run("a && b", TT), run(" <x>", PLAIN)]
        );
        assert_eq!(parse("<i>x</i>"), vec![run("x", Format { italic: true, ..PLAIN })]);
        // Unknown tags vanish, stray characters stay.
        assert_eq!(parse("a<u>b</u> & c < d"), vec![run("ab & c < d", PLAIN)]);
        assert_eq!(parse("&bogus; ok"), vec![run("&bogus; ok", PLAIN)]);
        assert_eq!(parse(""), vec![]);
    }

    #[test]
    fn escape_round_trips() {
        let text = "GNOME <Mutter> & \"gamma\" 'x'";
        assert_eq!(escape(text), "GNOME &lt;Mutter&gt; &amp; &quot;gamma&quot; &#39;x&#39;");
        assert_eq!(parse(&escape(text)), vec![run(text, PLAIN)]);
    }
}
