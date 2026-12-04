use std::collections::{BTreeMap, BTreeSet};

use pulldown_cmark::HeadingLevel;

use crate::diagram::{Diagram, check_diagrams, declared_semantic_profiles, inspect_diagram};
use crate::markdown::{MarkdownDocument, parse_markdown};
use crate::model::{
    CheckRequest, DocumentStats, LintReport, Profile, REPORT_SCHEMA_VERSION, UnitType, Violation,
};

const REQUIRED_BASE_SECTIONS: [&str; 3] = ["一句话结论", "证据", "后续动作"];
const REQUIRED_FULL_SECTIONS: [&str; 6] = [
    "背景与范围",
    "不变量与边界",
    "替代方案",
    "影响与风险",
    "验证与复核",
    "剩余未知与演进条件",
];
const FORBIDDEN_HEADINGS: [&str; 5] = ["context", "evidence", "flow", "lessons", "next action"];

pub fn check_memory(request: &CheckRequest<'_>) -> LintReport {
    let document = parse_markdown(request.content);
    let profiles = effective_profiles(request.unit_type, request.profiles);
    let diagrams: Vec<_> = document.code_blocks.iter().map(inspect_diagram).collect();
    let ascii_diagrams = diagrams
        .iter()
        .filter(|diagram| matches!(diagram, Diagram::Valid))
        .count();
    let mut violations = Vec::new();

    check_profile_set(&profiles, &document, ascii_diagrams, &mut violations);
    check_title(&document, &mut violations);
    check_headings(&document, &mut violations);
    check_required_sections(request.unit_type, &document, &mut violations);
    check_required_tables(request.unit_type, &document, &mut violations);
    check_prose(request, &document, &mut violations);
    check_raw_html(&document, &mut violations);
    crate::evidence::check_evidence_format(&document, &mut violations);
    check_successor_chain(&document, &mut violations);
    check_diagrams(&profiles, &document, &diagrams, &mut violations);

    let stats = DocumentStats {
        headings: document.headings.len(),
        tables: document.tables.len(),
        paragraphs: document.paragraphs.len(),
        ascii_diagrams,
    };
    LintReport {
        schema_version: REPORT_SCHEMA_VERSION,
        valid: violations.is_empty(),
        unit_type: request.unit_type,
        profiles,
        stats,
        violations,
    }
}

fn effective_profiles(unit_type: UnitType, requested: &[Profile]) -> Vec<Profile> {
    let mut profiles = requested.iter().copied().collect::<BTreeSet<_>>();
    if profiles.is_empty() {
        profiles.insert(Profile::General);
    }
    match unit_type {
        UnitType::Decision => {
            profiles.insert(Profile::Design);
        }
        UnitType::Procedure => {
            profiles.insert(Profile::Procedure);
        }
        _ => {}
    }
    profiles.into_iter().collect()
}

fn check_profile_set(
    profiles: &[Profile],
    document: &MarkdownDocument,
    ascii_diagrams: usize,
    violations: &mut Vec<Violation>,
) {
    if profiles.len() > 1 && profiles.contains(&Profile::General) {
        violations.push(violation(
            "NMEM012",
            "`general` cannot be combined with a semantic diagram profile",
            None,
            None,
        ));
    }
    if profiles.contains(&Profile::General) && ascii_diagrams > 0 {
        violations.push(violation(
            "NMEM012",
            "`general` cannot be used when the document contains an ASCII graph",
            None,
            None,
        ));
    }
    let selected = profiles.iter().copied().collect::<BTreeSet<_>>();
    let undeclared = declared_semantic_profiles(document)
        .difference(&selected)
        .copied()
        .collect::<Vec<_>>();
    if !undeclared.is_empty() {
        violations.push(violation(
            "NMEM012",
            format!(
                "document declares semantic sections without matching profiles: {}",
                undeclared
                    .iter()
                    .map(|profile| format!("{profile:?}").to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None,
            None,
        ));
    }
}

fn check_title(document: &MarkdownDocument, violations: &mut Vec<Violation>) {
    let titles = document
        .headings
        .iter()
        .filter(|heading| heading.level == HeadingLevel::H1)
        .collect::<Vec<_>>();
    if titles.len() != 1 || !document.first_block_is_h1 {
        violations.push(violation(
            "NMEM001",
            "memory must start with exactly one level-one title",
            titles.first().map(|heading| heading.line),
            None,
        ));
        return;
    }
    let title = titles[0];
    if !title.text.chars().any(is_cjk) {
        violations.push(violation(
            "NMEM010",
            "memory title must contain a Chinese subject and conclusion",
            Some(title.line),
            None,
        ));
    }
}

fn check_headings(document: &MarkdownDocument, violations: &mut Vec<Violation>) {
    let mut seen = BTreeMap::new();
    for heading in &document.headings {
        let normalized = heading.text.trim().to_ascii_lowercase();
        if FORBIDDEN_HEADINGS.contains(&normalized.as_str()) {
            violations.push(violation(
                "NMEM008",
                format!("English template heading is forbidden: {}", heading.text),
                Some(heading.line),
                Some(heading.text.clone()),
            ));
        }
        if heading.level == HeadingLevel::H2 {
            if let Some(first_line) = seen.insert(heading.text.clone(), heading.line) {
                violations.push(violation(
                    "NMEM009",
                    format!(
                        "duplicate level-two section `{}`; first declared on line {first_line}",
                        heading.text
                    ),
                    Some(heading.line),
                    Some(heading.text.clone()),
                ));
            }
        }
    }
}

fn check_required_sections(
    unit_type: UnitType,
    document: &MarkdownDocument,
    violations: &mut Vec<Violation>,
) {
    for section in required_sections(unit_type) {
        if !has_section(document, section) {
            violations.push(violation(
                "NMEM002",
                format!("missing required level-two section `{section}`"),
                None,
                Some(section.to_owned()),
            ));
        }
    }
}

fn check_required_tables(
    unit_type: UnitType,
    document: &MarkdownDocument,
    violations: &mut Vec<Violation>,
) {
    let mut table_sections = vec!["证据"];
    if !matches!(unit_type, UnitType::Preference | UnitType::Fact) {
        table_sections.extend([
            "背景与范围",
            "不变量与边界",
            "替代方案",
            "影响与风险",
            "验证与复核",
            "剩余未知与演进条件",
        ]);
    }
    for section in table_sections {
        if has_section(document, section)
            && !document
                .tables
                .iter()
                .any(|table| table.section.as_deref() == Some(section))
        {
            violations.push(violation(
                "NMEM003",
                format!("section `{section}` must contain a Markdown table"),
                section_line(document, section),
                Some(section.to_owned()),
            ));
        }
    }
}

fn check_prose(
    request: &CheckRequest<'_>,
    document: &MarkdownDocument,
    violations: &mut Vec<Violation>,
) {
    if request.max_prose_chars == 0 {
        violations.push(violation(
            "NMEM009",
            "max prose characters must be positive",
            None,
            None,
        ));
        return;
    }
    for paragraph in &document.paragraphs {
        let length = paragraph.text.chars().count();
        if length > request.max_prose_chars {
            violations.push(violation(
                "NMEM007",
                format!(
                    "prose paragraph has {length} characters; limit is {}",
                    request.max_prose_chars
                ),
                Some(paragraph.line),
                paragraph.section.clone(),
            ));
        }
    }
}

fn check_raw_html(document: &MarkdownDocument, violations: &mut Vec<Violation>) {
    if let Some(line) = document.raw_html_lines.first() {
        violations.push(violation(
            "NMEM011",
            "raw HTML is forbidden; use structured Markdown blocks",
            Some(*line),
            None,
        ));
    }
}

/// A draft that declares an evolution relation (successor semantics) must make
/// that relation machine-actionable: the superseded memory id must be declared
/// in the `关联` table, and `后续动作` must both link the chain through the nmem
/// CLI and dispose of the replaced entry. Inspired by the 2026-11-18 incident
/// where a successor named `replaces` in prose but never linked or archived
/// the replaced memory. Successor semantics are only read from prose
/// paragraphs or the `关联` section, so quoted chain output inside evidence
/// tables cannot trigger the rule.
fn check_successor_chain(document: &MarkdownDocument, violations: &mut Vec<Violation>) {
    if !has_successor_semantics(document) {
        return;
    }
    let Some(relation) = section_lines(document, "关联") else {
        violations.push(violation(
            "NMEM020",
            "successor draft must declare the replaced memory in a `关联` table",
            None,
            Some("关联".to_owned()),
        ));
        return;
    };
    let linked_rows = relation
        .iter()
        .filter(|line| line.contains('|') && line.trim_start().starts_with('|'))
        .filter(|line| successor_relation_word(line).is_some())
        .collect::<Vec<_>>();
    if linked_rows.is_empty() {
        violations.push(violation(
            "NMEM020",
            "successor draft must name the relation (replaces/supersedes/challenges) \
             and the replaced memory id in a `关联` table row",
            None,
            Some("关联".to_owned()),
        ));
    }
    for row in &linked_rows {
        if !contains_memory_id(row) {
            violations.push(violation(
                "NMEM020",
                "successor relation row must carry the replaced memory id (UUID)",
                None,
                Some("关联".to_owned()),
            ));
        }
    }
    let Some(actions) = section_lines(document, "后续动作") else {
        violations.push(violation(
            "NMEM021",
            "successor draft must state the supersede and disposal steps in `后续动作`",
            None,
            Some("后续动作".to_owned()),
        ));
        return;
    };
    let action_text = actions.join("\n");
    if !SUPERSEDE_COMMAND_WORDS
        .iter()
        .any(|word| action_text.contains(word))
    {
        violations.push(violation(
            "NMEM021",
            "successor draft must mark the chain via `nmem memories supersede OLD NEW` \
             or `nmem memories link add` in `后续动作`",
            None,
            Some("后续动作".to_owned()),
        ));
    }
    if !DISPOSAL_WORDS.iter().any(|word| action_text.contains(word)) {
        violations.push(violation(
            "NMEM021",
            "successor draft must dispose of the replaced memory (archive/delete/deprecate) \
             in `后续动作`; superseded garbage must not stay in everyday recall",
            None,
            Some("后续动作".to_owned()),
        ));
    }
}

const SUCCESSOR_RELATION_WORDS: [&str; 3] = ["replaces", "supersedes", "challenges"];
const SUPERSEDE_COMMAND_WORDS: [&str; 2] = ["memories supersede", "link add"];
const DISPOSAL_WORDS: [&str; 6] = ["archive", "deprecate", "delete", "归档", "删除", "废弃"];

fn has_successor_semantics(document: &MarkdownDocument) -> bool {
    let declared_in_prose = document
        .paragraphs
        .iter()
        .any(|paragraph| successor_relation_word(&paragraph.text).is_some());
    let declared_in_relations = section_lines(document, "关联")
        .unwrap_or_default()
        .iter()
        .any(|line| successor_relation_word(line).is_some());
    declared_in_prose || declared_in_relations
}

fn successor_relation_word(line: &str) -> Option<&'static str> {
    SUCCESSOR_RELATION_WORDS
        .iter()
        .find(|word| line.to_ascii_lowercase().contains(*word))
        .copied()
}

/// Raw lines of a level-two section body, code fences excluded.
fn section_lines(document: &MarkdownDocument, section: &str) -> Option<Vec<String>> {
    let range = section_range(document, section)?;
    Some(
        non_fence_lines(document)
            .into_iter()
            .filter(|(number, _)| *number >= range.0 && *number <= range.1)
            .map(|(_, line)| line)
            .collect(),
    )
}

/// Inclusive (start, end) line numbers of a level-two section body.
fn section_range(document: &MarkdownDocument, section: &str) -> Option<(usize, usize)> {
    let headings = &document.headings;
    let index = headings
        .iter()
        .position(|heading| heading.level == HeadingLevel::H2 && heading.text == section)?;
    let start = headings[index].line;
    let end = headings
        .get(index + 1)
        .map(|heading| heading.line - 1)
        .unwrap_or(document.raw.lines().count());
    Some((start, end))
}

/// (1-based line number, text) for lines outside fenced code blocks.
fn non_fence_lines(document: &MarkdownDocument) -> Vec<(usize, String)> {
    let mut lines = Vec::new();
    let mut offset = 0;
    for (index, raw_line) in document.raw.split_inclusive('\n').enumerate() {
        let end = offset + raw_line.len();
        let line = raw_line.trim_end_matches(['\r', '\n']);
        if !document
            .code_blocks
            .iter()
            .any(|block| block.range.start < end && block.range.end > offset)
        {
            lines.push((index + 1, line.to_owned()));
        }
        offset = end;
    }
    lines
}

fn contains_memory_id(line: &str) -> bool {
    let chars = line.chars().collect::<Vec<_>>();
    let hex = |character: char| character.is_ascii_hexdigit();
    for start in 0..chars.len() {
        if !hex(chars[start]) {
            continue;
        }
        let mut cursor = start;
        let mut groups = [0_usize; 5];
        for group in groups.iter_mut() {
            let begin = cursor;
            while cursor < chars.len() && hex(chars[cursor]) {
                cursor += 1;
            }
            *group = cursor - begin;
            if cursor < chars.len() && chars[cursor] == '-' {
                cursor += 1;
            }
        }
        if groups == [8, 4, 4, 4, 12] && (cursor == chars.len() || !hex(chars[cursor])) {
            return true;
        }
    }
    false
}

fn required_sections(unit_type: UnitType) -> Vec<&'static str> {
    let mut sections = REQUIRED_BASE_SECTIONS.to_vec();
    if !matches!(unit_type, UnitType::Preference | UnitType::Fact) {
        sections.extend(REQUIRED_FULL_SECTIONS);
    }
    sections
}

fn has_section(document: &MarkdownDocument, section: &str) -> bool {
    document
        .headings
        .iter()
        .any(|heading| heading.level == HeadingLevel::H2 && heading.text == section)
}

fn section_line(document: &MarkdownDocument, section: &str) -> Option<usize> {
    document
        .headings
        .iter()
        .find(|heading| heading.level == HeadingLevel::H2 && heading.text == section)
        .map(|heading| heading.line)
}

fn is_cjk(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{f900}'..='\u{faff}'
    )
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
