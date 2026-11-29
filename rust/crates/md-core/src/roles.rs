//! Roles instead of colors.
//!
//! mdcat chooses a color for every element. This crate gives it placeholder
//! colors instead, one per role, such as "heading 2" or "string in code". The
//! Lua side turns each role into a color of the user's colorscheme.

use anstyle::{Color as Paint, RgbColor, Style};
use pulldown_cmark_mdcat::Theme;
use syntect::highlighting::{
    Color as SynColor, ScopeSelectors, StyleModifier, Theme as SyntaxTheme, ThemeItem, ThemeSettings,
};

/// The role names. A role is stored as the placeholder color `(0xDE, 0xAD, index)`.
pub const NAMES: &[&str] = &[
    "h1", "h1_text", "h2", "h3", "h4", "h5", "h6", "code", "html", "link", "image_link", "rule", "quote",
    "footnote", "math", "mermaid", "note", "tip", "important", "warning", "caution",
    // Colors inside fenced code blocks.
    "plain", "comment", "string", "number", "constant", "keyword", "type", "function", "variable",
    "parameter", "operator", "punctuation",
];

const MARK: (u8, u8) = (0xDE, 0xAD);

fn index(name: &str) -> u8 {
    NAMES.iter().position(|n| *n == name).unwrap_or_else(|| panic!("unknown role {name}")) as u8
}

/// The role that a placeholder color stands for.
pub fn name_of(r: u8, g: u8, b: u8) -> Option<&'static str> {
    if (r, g) == MARK { NAMES.get(b as usize).copied() } else { None }
}

fn paint(name: &str) -> Paint {
    Paint::Rgb(RgbColor(MARK.0, MARK.1, index(name)))
}

fn fg(name: &str) -> Style {
    Style::new().fg_color(Some(paint(name)))
}

/// mdcat's theme with every color replaced by a role.
pub fn theme() -> Theme {
    let mut theme = Theme::dark();
    let banner = paint("h1");
    theme.h1_prefix_style = Style::new().bg_color(Some(banner)).fg_color(Some(banner));
    theme.h1_text_style = Style::new().bg_color(Some(banner)).fg_color(Some(paint("h1_text"))).bold();
    theme.h2_style = fg("h2").bold();
    theme.h3_style = fg("h3").bold();
    theme.h4_style = fg("h4").bold();
    theme.h5_style = fg("h5").bold();
    theme.h6_style = fg("h6").bold();
    theme.code_style = fg("code");
    theme.html_block_style = fg("html");
    theme.inline_html_style = fg("html");
    theme.link_style = fg("link");
    theme.image_link_style = fg("image_link");
    theme.rule_color = paint("rule");
    theme.quote_border_style = fg("quote");
    theme.footnote_style = fg("footnote");
    theme.math_style = fg("math");
    theme.mermaid_style = fg("mermaid");
    theme.alert_note_style = fg("note").bold();
    theme.alert_tip_style = fg("tip").bold();
    theme.alert_important_style = fg("important").bold();
    theme.alert_warning_style = fg("warning").bold();
    theme.alert_caution_style = fg("caution").bold();
    theme
}

fn color(name: &str) -> SynColor {
    SynColor { r: MARK.0, g: MARK.1, b: index(name), a: 0xFF }
}

/// A syntect theme that colors code by role. Scopes that no rule names get "plain".
pub fn syntax_theme() -> SyntaxTheme {
    let rules = [
        ("comment", "comment"),
        ("string", "string"),
        ("constant.numeric", "number"),
        ("constant", "constant"),
        ("keyword, storage", "keyword"),
        ("keyword.operator", "operator"),
        ("entity.name.function, support.function, meta.function-call", "function"),
        ("entity.name.type, entity.name.class, entity.other.inherited-class, support.type, support.class", "type"),
        ("variable.parameter", "parameter"),
        ("variable.language", "keyword"),
        ("variable", "variable"),
        // Quotes and comment markers are left to their string or comment.
        ("punctuation.separator, punctuation.terminator, punctuation.section, punctuation.accessor", "punctuation"),
        ("entity.name.tag", "keyword"),
        ("entity.other.attribute-name", "type"),
        ("string.regexp, constant.character.escape", "constant"),
        ("entity.name.section", "function"),
    ];
    let scopes = rules
        .iter()
        .map(|(selector, role)| ThemeItem {
            scope: selector.parse::<ScopeSelectors>().expect("valid scope selector"),
            style: StyleModifier { foreground: Some(color(role)), ..StyleModifier::default() },
        })
        .collect();
    SyntaxTheme {
        name: Some("nvim".into()),
        settings: ThemeSettings { foreground: Some(color("plain")), ..ThemeSettings::default() },
        scopes,
        ..SyntaxTheme::default()
    }
}
