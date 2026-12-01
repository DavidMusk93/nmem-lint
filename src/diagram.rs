use std::collections::BTreeSet;

use pulldown_cmark::HeadingLevel;
use unicode_width::UnicodeWidthStr;

use crate::markdown::{CodeBlock, MarkdownDocument};
use crate::model::{Profile, Violation};

pub(crate) fn check_diagrams(
    profiles: &[Profile],
    document: &MarkdownDocument,
    violations: &mut Vec<Violation>,
) {
    for profile in profiles
        .iter()
        .copied()
        .filter(|profile| *profile != Profile::General)
    {
        let section_blocks = document
            .code_blocks
            .iter()
            .filter(|block| {
                block
                    .section
                    .as_deref()
                    .is_some_and(|section| diagram_sections(profile).contains(&section))
            })
            .collect::<Vec<_>>();
        if section_blocks.is_empty() {
            violations.push(violation(
                "NMEM004",
                format!(
                    "{} profile requires an ASCII diagram under one of: {}",
                    profile_name(profile),
                    diagram_sections(profile).join(", ")
                ),
                None,
                None,
            ));
            continue;
        }

        if section_blocks
            .iter()
            .any(|block| valid_ascii_diagram(block))
        {
            continue;
        }
        if let Some(block) = section_blocks
            .iter()
            .find(|block| block.is_text_fence && uses_unicode_graph_glyph(&block.content))
        {
            violations.push(violation(
                "NMEM005",
                "diagram structure must use ASCII brackets and connectors; Unicode graph glyphs are forbidden",
                Some(block.line),
                block.section.clone(),
            ));
            continue;
        }
        let block = section_blocks
            .iter()
            .find(|block| block.is_text_fence)
            .copied()
            .unwrap_or(section_blocks[0]);
        violations.push(violation(
            "NMEM006",
            "diagram must be a fenced `text` block with at least two nodes and two connectors",
            Some(block.line),
            block.section.clone(),
        ));
    }
}

pub(crate) fn valid_ascii_diagram(block: &CodeBlock) -> bool {
    block.is_text_fence
        && !uses_unicode_graph_glyph(&block.content)
        && looks_like_graph(&block.content)
}

pub(crate) fn declared_semantic_profiles(document: &MarkdownDocument) -> BTreeSet<Profile> {
    document
        .headings
        .iter()
        .filter(|heading| heading.level == HeadingLevel::H2)
        .flat_map(|heading| {
            [
                Profile::Design,
                Profile::Attribution,
                Profile::Solution,
                Profile::Procedure,
            ]
            .into_iter()
            .filter(|profile| diagram_sections(*profile).contains(&heading.text.as_str()))
        })
        .collect()
}

fn diagram_sections(profile: Profile) -> &'static [&'static str] {
    match profile {
        Profile::General => &[],
        Profile::Design => &["设计图", "设计", "架构图", "架构"],
        Profile::Attribution => &["归因图", "归因", "故障链"],
        Profile::Solution => &["方案图", "方案", "修复方案"],
        Profile::Procedure => &["流程图", "流程", "路径与机制"],
    }
}

fn profile_name(profile: Profile) -> &'static str {
    match profile {
        Profile::General => "general",
        Profile::Design => "design",
        Profile::Attribution => "attribution",
        Profile::Solution => "solution",
        Profile::Procedure => "procedure",
    }
}

fn looks_like_graph(content: &str) -> bool {
    let lines = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    let bracket_nodes = lines
        .iter()
        .map(|line| count_bracket_nodes(line))
        .sum::<usize>();
    let complete_boxes = count_complete_boxes(&lines);
    let connectors = lines
        .iter()
        .map(|line| count_connectors(line))
        .sum::<usize>();
    (bracket_nodes >= 2 || complete_boxes >= 2) && connectors >= 2
}

fn count_connectors(line: &str) -> usize {
    if line.len() > 1 && line.starts_with('|') && line.ends_with('|') {
        return 0;
    }
    let exposed = remove_bracket_labels(line);
    exposed.matches("->").count()
        + exposed.matches("<-").count()
        + usize::from(matches!(exposed.trim(), "|" | "v" | "^"))
}

fn remove_bracket_labels(line: &str) -> String {
    let mut exposed = String::with_capacity(line.len());
    let mut inside_label = false;
    for character in line.chars() {
        match character {
            '[' => inside_label = true,
            ']' if inside_label => inside_label = false,
            _ if !inside_label => exposed.push(character),
            _ => {}
        }
    }
    exposed
}

fn count_bracket_nodes(line: &str) -> usize {
    let mut remaining = line;
    let mut count = 0;
    while let Some(open) = remaining.find('[') {
        let after_open = &remaining[open + 1..];
        let Some(close) = after_open.find(']') else {
            break;
        };
        if !after_open[..close].trim().is_empty() {
            count += 1;
        }
        remaining = &after_open[close + 1..];
    }
    count
}

fn count_complete_boxes(lines: &[&str]) -> usize {
    let mut count = 0;
    let mut index = 0;
    while index + 2 < lines.len() {
        let top = lines[index];
        if !is_box_border(top) {
            index += 1;
            continue;
        }

        let mut bottom = index + 1;
        let mut has_label = false;
        let width = UnicodeWidthStr::width(top);
        while bottom < lines.len() && is_box_side(lines[bottom], width) {
            has_label = true;
            bottom += 1;
        }
        if has_label && bottom < lines.len() && lines[bottom] == top {
            count += 1;
            index = bottom + 1;
        } else {
            index += 1;
        }
    }
    count
}

fn is_box_border(line: &str) -> bool {
    line.strip_prefix('+')
        .and_then(|value| value.strip_suffix('+'))
        .is_some_and(|middle| middle.len() >= 3 && middle.chars().all(|character| character == '-'))
}

fn is_box_side(line: &str, expected_width: usize) -> bool {
    line.strip_prefix('|')
        .and_then(|value| value.strip_suffix('|'))
        .is_some_and(|middle| {
            !middle.trim().is_empty() && UnicodeWidthStr::width(line) == expected_width
        })
}

fn uses_unicode_graph_glyph(content: &str) -> bool {
    content.chars().any(|character| {
        matches!(
            character,
            '\u{2190}'..='\u{21ff}'
                | '\u{2500}'..='\u{259f}'
                | '\u{25a0}'..='\u{25ff}'
                | '\u{27f0}'..='\u{27ff}'
                | '\u{2900}'..='\u{297f}'
        )
    })
}

fn violation(
    code: &'static str,
    message: impl Into<String>,
    line: Option<usize>,
    section: Option<String>,
) -> Violation {
    Violation {
        code,
        message: message.into(),
        line,
        section,
    }
}
