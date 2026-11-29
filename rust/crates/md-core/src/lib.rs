//! Markdown rendering for the mdview buffer: no Neovim or Lua dependency.
//!
//! The text layout comes from mdcat's renderer. This crate turns its styled
//! output into plain lines and style spans that a Neovim buffer can show.

use std::path::Path;

mod roles;

use pulldown_cmark_mdcat::Environment;
use pulldown_cmark_mdcat::ratatui::{RenderOptions, Renderer};
use ratatui::style::{Color, Modifier, Style};
use serde::Serialize;

/// A color. A role is the name of an element, such as `h2` or `string`, and the
/// Lua side picks its color from the colorscheme. Terminal palette entries stay
/// as indexes. Every other color is a `#rrggbb` string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(untagged)]
pub enum Hue {
    Ansi(u8),
    Role(&'static str),
    Hex(String),
}

/// How a run of text looks. Flags that are off are left out of the output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize)]
pub struct Look {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fg: Option<Hue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<Hue>,
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub dim: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub reverse: bool,
}

fn is_false(flag: &bool) -> bool {
    !*flag
}

/// `[row, col, end_col, look]`. Rows and columns start at 0 and the columns
/// are byte offsets in the line. `look` is an index into `Rendered::looks`.
pub type Span = (usize, usize, usize, usize);

#[derive(Debug, Clone, Default, Serialize)]
pub struct Rendered {
    pub lines: Vec<String>,
    pub looks: Vec<Look>,
    pub spans: Vec<Span>,
}

fn hue(color: Color) -> Option<Hue> {
    let ansi = |n| Some(Hue::Ansi(n));
    match color {
        Color::Reset => None,
        Color::Black => ansi(0),
        Color::Red => ansi(1),
        Color::Green => ansi(2),
        Color::Yellow => ansi(3),
        Color::Blue => ansi(4),
        Color::Magenta => ansi(5),
        Color::Cyan => ansi(6),
        Color::Gray => ansi(7),
        Color::DarkGray => ansi(8),
        Color::LightRed => ansi(9),
        Color::LightGreen => ansi(10),
        Color::LightYellow => ansi(11),
        Color::LightBlue => ansi(12),
        Color::LightMagenta => ansi(13),
        Color::LightCyan => ansi(14),
        Color::White => ansi(15),
        Color::Indexed(n) if n < 16 => ansi(n),
        Color::Indexed(n) => {
            let (r, g, b) = xterm_rgb(n);
            Some(Hue::Hex(format!("#{r:02x}{g:02x}{b:02x}")))
        }
        Color::Rgb(r, g, b) if roles::name_of(r, g, b).is_some() => roles::name_of(r, g, b).map(Hue::Role),
        Color::Rgb(r, g, b) => Some(Hue::Hex(format!("#{r:02x}{g:02x}{b:02x}"))),
    }
}

/// The color of entries 16 to 255 of the xterm palette.
fn xterm_rgb(n: u8) -> (u8, u8, u8) {
    if n >= 232 {
        let level = 8 + 10 * (n - 232);
        return (level, level, level);
    }
    let step = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
    let n = n - 16;
    (step(n / 36), step(n / 6 % 6), step(n % 6))
}

fn look(style: Style) -> Look {
    let has = |m: Modifier| style.add_modifier.contains(m) && !style.sub_modifier.contains(m);
    Look {
        fg: style.fg.and_then(hue),
        bg: style.bg.and_then(hue),
        bold: has(Modifier::BOLD),
        italic: has(Modifier::ITALIC),
        underline: has(Modifier::UNDERLINED),
        strike: has(Modifier::CROSSED_OUT),
        dim: has(Modifier::DIM),
        reverse: has(Modifier::REVERSED),
    }
}

/// The part of the run that needs the style. Spaces at either end only need
/// it when the style is visible on a space.
fn trimmed(look: &Look, content: &str, start: usize) -> (usize, usize) {
    if look.bg.is_some() || look.underline || look.strike || look.reverse {
        return (start, content.len());
    }
    let run = &content[start..];
    let text = run.trim_matches(' ');
    let from = start + (run.len() - run.trim_start_matches(' ').len());
    (from, from + text.len())
}

/// Renders `markdown` for a window that is `width` columns wide. Relative
/// links and images resolve against `base_dir`, which must be absolute.
pub fn render(markdown: &str, width: u16, base_dir: Option<&Path>) -> Result<Rendered, String> {
    let mut options = RenderOptions::default()
        .width(width)
        .theme(roles::theme())
        .syntax_theme(Some(roles::syntax_theme()));
    if let Some(dir) = base_dir {
        let environment = Environment::for_local_directory(&dir).map_err(|e| e.to_string())?;
        options = options.environment(environment);
    }
    let text = Renderer::new(options).text_from_str(markdown).map_err(|e| e.to_string())?;

    let mut out = Rendered::default();
    let mut index: std::collections::HashMap<Look, usize> = std::collections::HashMap::new();
    for (row, line) in text.lines.iter().enumerate() {
        let mut content = String::new();
        for span in &line.spans {
            let found = look(line.style.patch(span.style));
            let start = content.len();
            content.push_str(&span.content);
            if start == content.len() || found == Look::default() {
                continue;
            }
            let (start, end) = trimmed(&found, &content, start);
            if start == end {
                continue;
            }
            let id = *index.entry(found.clone()).or_insert_with(|| {
                out.looks.push(found);
                out.looks.len() - 1
            });
            out.spans.push((row, start, end, id));
        }
        out.lines.push(content);
    }
    Ok(out)
}
