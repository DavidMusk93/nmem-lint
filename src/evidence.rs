//! Representation gates, not a source-authenticity or SQL/LaTeX correctness engine.
use std::collections::{BTreeMap, BTreeSet};

use crate::markdown::{CodeBlock, MarkdownDocument, Span, SpanKind};
use crate::model::Violation;
use crate::source_binding::{SourceRegistry, diagnostic_name};

pub(crate) fn check_evidence_format(doc: &MarkdownDocument, out: &mut Vec<Violation>) {
    let runs = visible_runs(doc);
    let mut excerpts = BTreeSet::new();
    for block in doc.code_blocks.iter().filter(|block| substantive(block)) {
        for language in [
            "rust",
            "cpp",
            "c",
            "python",
            "go",
            "java",
            "javascript",
            "typescript",
            "bash",
            "sql",
            "scala",
            "csharp",
        ] {
            if language_matches(block.language.as_deref(), language) {
                excerpts.insert((&block.section, language));
            }
        }
    }
    for run in &runs {
        if formula_like(&run.text) {
            report(
                out,
                "NMEM013",
                "formulas must use rendered LaTeX ($...$ or $$...$$), not prose or inline code",
                run.line,
                run.section,
            );
        }
    }
    for block in &doc.code_blocks {
        if matches!(block.language.as_deref(), Some("latex" | "tex" | "math"))
            && !block.content.trim().is_empty()
        {
            report(
                out,
                "NMEM013",
                "a code fence does not render LaTeX; use $...$ or $$...$$",
                block.line,
                &block.section,
            );
        }
    }
    let mut registry = SourceRegistry::from_document(doc, out);
    let mut cited = BTreeSet::new();
    let mut identities = BTreeMap::new();
    let references = runs
        .iter()
        .filter(|run| !registry.exempt_blocks.contains(&run.block))
        .map(|run| (run.line, run.section, run.text.as_str()))
        .chain(
            doc.spans
                .iter()
                .filter(|span| {
                    span.kind == SpanKind::LinkTarget
                        && !registry.exempt_blocks.contains(&span.block)
                })
                .map(|span| (span.line, &span.section, span.text.as_str())),
        );
    for (line, section, text) in references {
        for (file, language) in source_references(text) {
            identities.entry(file).or_insert((line, section));
            if !cited.insert((section, language)) {
                continue;
            }
            if !excerpts.contains(&(section, language)) {
                report(
                    out,
                    "NMEM014",
                    &format!(
                        "source reference `{}` needs a substantive fenced `{language}` excerpt in the same level-two section",
                        diagnostic_name(file)
                    ),
                    line,
                    section,
                );
            }
        }
    }
    for (file, (line, section)) in &identities {
        if registry.add_immutable_link(file) {
            report(
                out,
                "NMEM016",
                "immutable source link conflicts with another repository/path/commit identity",
                *line,
                section,
            );
        }
    }
    for (file, (line, section)) in identities {
        registry.check_citation(file, line, section, out);
    }
    // Citations and formulas stay cell-local; SQL declarations can span a row.
    let mut rows = BTreeMap::<usize, VisibleRun<'_>>::new();
    for run in &runs {
        if let Some(row) = run.table_row {
            let joined = rows.entry(row).or_insert_with(|| VisibleRun {
                text: String::new(),
                line: run.line,
                section: run.section,
                table_row: Some(row),
                block: row,
                metric_text: String::new(),
            });
            if !joined.text.is_empty() {
                joined.text.push(' ');
            }
            joined.text.push_str(&run.text);
            joined.metric_text.push(' ');
            joined.metric_text.push_str(&run.metric_text);
            if matches!(
                run.metric_text.trim().to_ascii_lowercase().as_str(),
                "key metric" | "key metrics" | "关键指标"
            ) {
                joined.metric_text.push(':');
            }
        }
    }
    let mut analyzed = BTreeSet::new();
    for run in runs
        .iter()
        .filter(|run| run.table_row.is_none())
        .chain(rows.values())
    {
        if sql_analysis(&run.text)
            && analyzed.insert(run.section)
            && !excerpts.contains(&(run.section, "sql"))
        {
            report(
                out,
                "NMEM015",
                "SQL analysis needs a substantive fenced `sql` excerpt in the same level-two section",
                run.line,
                run.section,
            );
        }
    }
    crate::metric_contract::check_metrics(doc, &runs, &rows, out);
}

pub(crate) struct VisibleRun<'a> {
    pub text: String,
    pub metric_text: String,
    pub line: usize,
    pub section: &'a Option<String>,
    pub table_row: Option<usize>,
    pub block: usize,
}

fn visible_runs(doc: &MarkdownDocument) -> Vec<VisibleRun<'_>> {
    let mut runs = BTreeMap::new();
    for span in &doc.spans {
        if span.kind == SpanKind::LinkTarget {
            continue;
        }
        let text = if span.kind == SpanKind::Math || literal_json(span) {
            " "
        } else {
            &span.text
        };
        let run = runs.entry(span.block).or_insert_with(|| VisibleRun {
            text: String::new(),
            line: span.line,
            section: &span.section,
            table_row: span.table_row,
            block: span.block,
            metric_text: String::new(),
        });
        run.text.push_str(text);
        // Inline code contributes names, not executable expressions. Math can
        // define a named metric but never declares one on its own.
        let metric_text = match span.kind {
            SpanKind::Math => " $math$ ",
            SpanKind::InlineCode if literal_json(span) || !inline_metric_name(&span.text) => " ",
            _ => &span.text,
        };
        run.metric_text.push_str(metric_text);
    }
    runs.into_values().collect()
}

fn inline_metric_name(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' '))
        && !text.split_whitespace().next().is_some_and(|word| {
            ["select", "with", "insert", "update", "delete", "let", "fn"]
                .iter()
                .any(|sql| word.eq_ignore_ascii_case(sql))
        })
}

fn literal_json(span: &Span) -> bool {
    span.kind == SpanKind::InlineCode
        && matches!(
            serde_json::from_str::<serde_json::Value>(&span.text),
            Ok(serde_json::Value::Object(_) | serde_json::Value::Array(_))
        )
}

fn formula_like(text: &str) -> bool {
    if text
        .split_whitespace()
        .any(|word| !word.contains("://") && (word.contains("\\frac") || word.contains("\\sum")))
    {
        return true;
    }

    let tokens = formula_tokens(text);
    for (i, token) in tokens.iter().enumerate() {
        if *token == "="
            && i > 0
            && math_variable(tokens[i - 1])
            && math_operand_after(&tokens[i + 1..]).is_some()
        {
            return true;
        }
        if !matches!(*token, "/" | "*" | "+" | "-") {
            continue;
        }
        let (Some(left), Some(right)) = (
            math_operand_before(&tokens[..i]),
            math_operand_after(&tokens[i + 1..]),
        ) else {
            continue;
        };
        // Do not reinterpret a path segment or a chain of identifiers as a fraction.
        if i.checked_sub(left + 1)
            .and_then(|before| tokens.get(before))
            == Some(&"/")
            || tokens.get(i + 1 + right) == Some(&"/")
        {
            continue;
        }
        if *token == "/"
            && (tokens[i - 1].eq_ignore_ascii_case("i")
                && tokens[i + 1]
                    .trim_end_matches('.')
                    .eq_ignore_ascii_case("o")
                || i == 1 && reason_bearing_na(text))
        {
            continue;
        }
        if *token == "/" || left > 1 || right > 1 {
            return true;
        }
    }
    false
}

fn reason_bearing_na(text: &str) -> bool {
    let tail = text.trim_start();
    if !tail
        .get(..3)
        .is_some_and(|word| word.eq_ignore_ascii_case("n/a"))
    {
        return false;
    }
    let reason = &tail[3..];
    // Only a leading lexical placeholder is exempt, not later variable division.
    reason.starts_with([' ', ':', '：', '-', '(', '（'])
        && reason.chars().any(char::is_alphanumeric)
}

fn formula_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    for word in text.split_whitespace() {
        if word.contains("://") {
            tokens.push(word);
            continue;
        }
        let mut start = 0;
        for (offset, c) in word.char_indices() {
            if c.is_alphanumeric() || matches!(c, '_' | '.') {
                continue;
            }
            if start < offset {
                tokens.push(&word[start..offset]);
            }
            let end = offset + c.len_utf8();
            tokens.push(&word[offset..end]);
            start = end;
        }
        if start < word.len() {
            tokens.push(&word[start..]);
        }
    }
    tokens
}

fn math_variable(text: &str) -> bool {
    let text = text.trim_end_matches('.');
    let letters =
        |s: &str| (1..=2).contains(&s.chars().count()) && s.chars().all(char::is_alphabetic);
    if let Some((base, subscript)) = text.split_once('_') {
        text.len() <= 5
            && letters(base)
            && !subscript.is_empty()
            && subscript.chars().all(|c| c.is_alphanumeric())
    } else {
        letters(text)
    }
}

fn math_value(text: &str) -> bool {
    let text = text.trim_end_matches('.');
    math_variable(text)
        || text.starts_with(|c: char| c.is_ascii_digit()) && text.parse::<f64>().is_ok()
}

fn math_aggregate(tokens: &[&str]) -> bool {
    matches!(tokens, [function, "(", argument, ")"]
        if ["SUM", "AVG", "MAX", "MIN"].iter().any(|name| function.eq_ignore_ascii_case(name))
            && !argument.is_empty()
            && argument.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

fn math_operand_before(tokens: &[&str]) -> Option<usize> {
    if tokens.last().is_some_and(|text| math_value(text)) {
        Some(1)
    } else if tokens.len() >= 4 && math_aggregate(&tokens[tokens.len() - 4..]) {
        Some(4)
    } else {
        None
    }
}

fn math_operand_after(tokens: &[&str]) -> Option<usize> {
    if tokens.first().is_some_and(|text| math_value(text)) {
        Some(1)
    } else if tokens.len() >= 4 && math_aggregate(&tokens[..4]) {
        Some(4)
    } else {
        None
    }
}

fn sql_analysis(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let sql = lower.match_indices("sql").any(|(i, _)| {
        let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
        boundary(lower[..i].chars().next_back()) && boundary(lower[i + 3..].chars().next())
    });
    sql && [
        "分析",
        "问题",
        "错误",
        "误导",
        "优化",
        "过滤",
        "谓词",
        "analysis",
        "predicate",
        "incorrect",
        "wrong",
        "problem",
        "diagnos",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn source_references(text: &str) -> Vec<(&str, &'static str)> {
    const TYPES: [(&str, &str); 18] = [
        (".rs", "rust"),
        (".cpp", "cpp"),
        (".cc", "cpp"),
        (".cxx", "cpp"),
        (".hpp", "cpp"),
        (".h", "cpp"),
        (".c", "c"),
        (".py", "python"),
        (".go", "go"),
        (".java", "java"),
        (".js", "javascript"),
        (".ts", "typescript"),
        (".tsx", "typescript"),
        (".jsx", "javascript"),
        (".sh", "bash"),
        (".sql", "sql"),
        (".scala", "scala"),
        (".cs", "csharp"),
    ];
    let mut refs = Vec::new();
    let mut distinct = BTreeSet::new();
    for token in text.split(|c: char| {
        !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '#'))
    }) {
        let mut languages = BTreeSet::new();
        let mut stem_has_alnum = false;
        // One byte pass, constant extension fan-out, first prefix per language
        // per token. Never rescan growing stems on repeated-extension input.
        for (offset, byte) in token.bytes().enumerate() {
            if byte == b'/' {
                stem_has_alnum = false;
            } else if byte.is_ascii_alphanumeric() {
                stem_has_alnum = true;
            } else if byte == b'.' && stem_has_alnum {
                for (extension, language) in TYPES {
                    if languages.contains(language) || !token[offset..].starts_with(extension) {
                        continue;
                    }
                    let end = offset + extension.len();
                    let after = &token[end..];
                    if after.is_empty() || after.starts_with(':') || after.starts_with('#') {
                        languages.insert(language);
                        let reference = (&token[..end], language);
                        if distinct.insert(reference) {
                            refs.push(reference);
                        }
                    }
                }
            }
        }
    }
    refs
}

fn language_matches(actual: Option<&str>, expected: &str) -> bool {
    match expected {
        "cpp" => matches!(actual, Some("cpp" | "c++" | "cxx" | "c")),
        "rust" => matches!(actual, Some("rust" | "rs")),
        "python" => matches!(actual, Some("python" | "py")),
        "javascript" => matches!(actual, Some("javascript" | "js" | "jsx")),
        "typescript" => matches!(actual, Some("typescript" | "ts" | "tsx")),
        "bash" => matches!(actual, Some("bash" | "sh" | "shell")),
        _ => actual == Some(expected),
    }
}

fn substantive(block: &CodeBlock) -> bool {
    let Some(language) = block.language.as_deref() else {
        return false;
    };
    let nested_comments = matches!(language, "rust" | "rs");
    let slash_comments = matches!(
        language,
        "rust"
            | "rs"
            | "c"
            | "cpp"
            | "c++"
            | "cxx"
            | "go"
            | "java"
            | "javascript"
            | "js"
            | "jsx"
            | "typescript"
            | "ts"
            | "tsx"
            | "scala"
            | "csharp"
    );
    let block_comments = slash_comments || language == "sql";
    let mut comment_depth = 0_usize;
    for line in block.content.lines() {
        let mut text = line.trim();
        loop {
            if comment_depth > 0 {
                let Some(offset) = text
                    .as_bytes()
                    .windows(2)
                    .position(|pair| pair == b"*/" || nested_comments && pair == b"/*")
                else {
                    break;
                };
                if text[offset..].starts_with("/*") {
                    comment_depth += 1;
                } else {
                    comment_depth -= 1;
                }
                text = text[offset + 2..].trim_start();
                continue;
            }
            if block_comments && text.starts_with("/*") {
                text = &text[2..];
                comment_depth = 1;
                continue;
            }
            if text.is_empty()
                || slash_comments && text.starts_with("//")
                || language == "sql" && text.starts_with("--")
                || matches!(text, "..." | "…")
                || matches!(language, "python" | "py" | "bash" | "sh" | "shell")
                    && text.starts_with('#')
            {
                break;
            }
            return true;
        }
    }
    false
}

pub(crate) fn report(
    out: &mut Vec<Violation>,
    code: &'static str,
    message: &str,
    line: usize,
    section: &Option<String>,
) {
    out.push(Violation {
        code,
        message: message.to_owned(),
        line: Some(line),
        section: section.clone(),
    });
}

#[cfg(test)]
mod tests {
    use super::source_references;

    #[test]
    fn source_references_retain_first_prefix_per_token_but_all_distinct_files() {
        let token = format!("x{}1", ".rs:".repeat(512));
        let references = source_references(&token);
        assert_eq!(references.len(), 1);
        assert_eq!(references[0].0, "x.rs");
        assert_eq!(references[0].1, "rust");

        let references = source_references(
            "cache.cpp:1 cache.cc:2 cache.hpp:3 cache.cxx:4 other.rs:1 \
             next.rs:2 script.py:1 next.py:2 app.ts:1 app.tsx:2 app.js:1 app.jsx:2",
        );
        let references = references
            .iter()
            .map(|(file, language)| (*file, *language))
            .collect::<Vec<_>>();
        assert_eq!(
            references,
            [
                ("cache.cpp", "cpp"),
                ("cache.cc", "cpp"),
                ("cache.hpp", "cpp"),
                ("cache.cxx", "cpp"),
                ("other.rs", "rust"),
                ("next.rs", "rust"),
                ("script.py", "python"),
                ("next.py", "python"),
                ("app.ts", "typescript"),
                ("app.tsx", "typescript"),
                ("app.js", "javascript"),
                ("app.jsx", "javascript"),
            ]
        );
    }
}
