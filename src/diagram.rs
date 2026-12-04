use std::collections::BTreeSet;

use ascii_graph_layout::{Issue, IssueKind, inspect};
use pulldown_cmark::HeadingLevel;

use crate::markdown::{CodeBlock, MarkdownDocument};
use crate::model::{Profile, Violation};

pub(crate) fn check_diagrams(
    profiles: &[Profile],
    document: &MarkdownDocument,
    diagrams: &[Diagram],
    violations: &mut Vec<Violation>,
) {
    // Inspect each candidate, including extra diagrams in a satisfied section.
    for (block, diagram) in document.code_blocks.iter().zip(diagrams) {
        if let Diagram::Misaligned(issues) = diagram {
            violations.extend(issues.iter().map(|issue| {
                violation(
                    "NMEM022",
                    &issue.message,
                    Some(block.line + 1 + issue.row),
                    block.section.clone(),
                )
            }));
        }
    }
    for profile in profiles
        .iter()
        .copied()
        .filter(|profile| *profile != Profile::General)
    {
        let section_blocks = document
            .code_blocks
            .iter()
            .zip(diagrams)
            .filter(|(block, _)| {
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
            .any(|(_, diagram)| matches!(diagram, Diagram::Valid | Diagram::Misaligned(_)))
        {
            continue;
        }
        if let Some((block, _)) = section_blocks
            .iter()
            .find(|(_, diagram)| matches!(diagram, Diagram::Unicode))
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
            .find(|(block, _)| block.is_text_fence)
            .unwrap_or(&section_blocks[0])
            .0;
        violations.push(violation(
            "NMEM006",
            "diagram must be a fenced `text` block with at least two nodes and two connectors",
            Some(block.line),
            block.section.clone(),
        ));
    }
}

pub(crate) enum Diagram {
    Other,
    Unicode,
    Misaligned(Vec<Issue>),
    Valid,
}

pub(crate) fn inspect_diagram(block: &CodeBlock) -> Diagram {
    if !block.is_text_fence {
        return Diagram::Other;
    }
    if uses_unicode_graph_glyph(&block.content) {
        return Diagram::Unicode;
    }

    let rows: Vec<_> = block.content.lines().collect();
    let connectors: usize = rows.iter().map(|row| count_connectors(row.trim())).sum();
    if connectors < 2 {
        return Diagram::Other;
    }

    let layout = inspect(&rows);
    let bracket_nodes: usize = rows.iter().map(|row| count_bracket_nodes(row)).sum();
    let enough_nodes = bracket_nodes >= 2 || layout.complete_boxes >= 2;
    if !layout.issues.is_empty()
        && (enough_nodes
            || layout
                .issues
                .iter()
                .any(|issue| issue.kind == IssueKind::Box))
    {
        Diagram::Misaligned(layout.issues)
    } else if enough_nodes {
        Diagram::Valid
    } else {
        Diagram::Other
    }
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
