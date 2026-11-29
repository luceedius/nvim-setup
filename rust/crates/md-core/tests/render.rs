use md_core::{Hue, render};

const WIDTH: u16 = 60;

const TABLE: &str = "\
| Column | Type | Description |
|--------|:----:|-------------|
| `orders.customer_ref_id` | `uuid` | Identifier of the customer that placed the order. It points at the customers table, and it is copied here. |
| `orders.status` | `text` | One of `pending`, `paid`, `shipped`. |
";

fn lines(markdown: &str, width: u16) -> Vec<String> {
    render(markdown, width, None).unwrap().lines
}

#[test]
fn long_table_cells_wrap_inside_the_width() {
    let out = lines(TABLE, WIDTH);
    assert!(out.iter().any(|l| l.contains("Identifier of the customer")));
    for line in &out {
        assert!(line.chars().count() <= WIDTH as usize, "too wide: {line:?}");
    }
    // The long description needed more than one row.
    let rows = out.iter().filter(|l| l.contains("orders.") || l.trim_start().starts_with("that")).count();
    assert!(rows >= 2, "{out:#?}");
}

#[test]
fn br_in_a_cell_starts_a_new_row() {
    let out = lines("| a | b |\n|---|---|\n| 1 | x<br>y |\n", WIDTH);
    assert!(out.iter().all(|l| !l.contains("<br>")), "{out:#?}");
    let x = out.iter().position(|l| l.contains('x')).expect("row with x");
    assert!(out[x + 1].contains('y'), "{out:#?}");
}

#[test]
fn escaped_pipe_stays_in_its_cell() {
    let out = lines("| a | b |\n|---|---|\n| 1 | p \\| q |\n", WIDTH);
    assert!(out.iter().any(|l| l.contains("p | q")), "{out:#?}");
}

#[test]
fn spans_point_at_valid_byte_ranges() {
    let doc = "# Title\n\nSome **bold** and `code` text 日本語.\n\n```rust\nfn main() {}\n```\n\n".to_string() + TABLE;
    let out = render(&doc, WIDTH, None).unwrap();
    assert!(!out.spans.is_empty());
    for &(row, col, end, look) in &out.spans {
        let line = &out.lines[row];
        assert!(col < end && end <= line.len(), "bad range {col}..{end} in {line:?}");
        assert!(line.is_char_boundary(col) && line.is_char_boundary(end));
        assert!(look < out.looks.len());
    }
}

#[test]
fn bold_text_gets_a_bold_look() {
    let out = render("a **loud** b", WIDTH, None).unwrap();
    let hit = out
        .spans
        .iter()
        .find(|&&(row, col, end, _)| &out.lines[row][col..end] == "loud")
        .expect("a span over the bold word");
    assert!(out.looks[hit.3].bold);
}

#[test]
fn looks_are_shared_between_spans() {
    let out = render("**a** and **b** and **c**", WIDTH, None).unwrap();
    let bold = out.looks.iter().filter(|l| l.bold && l.fg.is_none() && l.bg.is_none()).count();
    assert!(bold <= 1, "{:#?}", out.looks);
}

fn roles(markdown: &str) -> Vec<&'static str> {
    let out = render(markdown, WIDTH, None).unwrap();
    let mut found: Vec<&'static str> = out
        .looks
        .iter()
        .flat_map(|l| [l.fg.clone(), l.bg.clone()])
        .filter_map(|h| if let Some(Hue::Role(name)) = h { Some(name) } else { None })
        .collect();
    found.sort();
    found.dedup();
    found
}

#[test]
fn code_is_colored_by_role() {
    let found = roles("```rust\n// note\nfn main() { let x = \"s\"; }\n```\n");
    for role in ["comment", "keyword", "string"] {
        assert!(found.contains(&role), "{role} missing from {found:?}");
    }
}

#[test]
fn headings_links_and_inline_code_use_roles() {
    let found = roles("# One\n\n## Two\n\n[a](http://x.y) and `c`\n");
    for role in ["h1", "h1_text", "h2", "link", "code"] {
        assert!(found.contains(&role), "{role} missing from {found:?}");
    }
}

#[test]
fn no_palette_colors_are_left_in_a_typical_document() {
    let out = render("# T\n\n> q\n\n- a\n\n---\n\n| a | b |\n|--|--|\n| 1 | 2 |\n", WIDTH, None).unwrap();
    let ansi = out.looks.iter().any(|l| matches!(l.fg, Some(Hue::Ansi(_))) || matches!(l.bg, Some(Hue::Ansi(_))));
    assert!(!ansi, "{:?}", out.looks);
}

#[test]
fn empty_input_is_fine() {
    assert!(render("", WIDTH, None).unwrap().spans.is_empty());
}

#[test]
fn relative_base_dir_must_be_absolute() {
    assert!(render("x", WIDTH, Some(std::path::Path::new("relative"))).is_err());
    assert!(render("x", WIDTH, Some(std::path::Path::new("/tmp"))).is_ok());
}
