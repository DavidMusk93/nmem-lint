//! Bounded lexical metric discovery over AST-owned blocks and table rows.
use std::collections::{BTreeMap, BTreeSet};

use crate::evidence::{VisibleRun, report};
use crate::markdown::MarkdownDocument;
use crate::model::Violation;
use crate::source_binding::{cell_value, diagnostic_name};

const COLUMNS: [&str; 9] = [
    "metric",
    "definition",
    "unit/clock",
    "numerator",
    "denominator",
    "aggregation",
    "population/window",
    "missing/dedup",
    "boundary",
];
const MAX_DECLARED_METRICS: usize = 16;
const MAX_METRIC_NAME_CHARS: usize = 96;

pub(crate) fn check_metrics(
    doc: &MarkdownDocument,
    runs: &[VisibleRun<'_>],
    rows: &BTreeMap<usize, VisibleRun<'_>>,
    out: &mut Vec<Violation>,
) {
    let mut covered = BTreeSet::new();
    let mut operands = BTreeSet::new();
    for table in doc
        .tables
        .iter()
        .filter(|table| metric_section(table.section.as_deref()))
    {
        let headers = table
            .headers
            .iter()
            .map(|cell| cell.text.trim().to_ascii_lowercase())
            .collect::<Vec<_>>();
        let columns = COLUMNS.map(|column| headers.iter().position(|h| h == column));
        let complete = columns.iter().all(Option::is_some)
            && COLUMNS
                .iter()
                .all(|column| headers.iter().filter(|h| h == column).count() == 1);
        if !complete || table.rows.is_empty() {
            report(
                out,
                "NMEM017",
                "key-metric table needs nonempty rows and all nine calculation columns",
                table.line,
                &table.section,
            );
        }
        for row in &table.rows {
            let valid = complete
                && columns.iter().all(|column| {
                    column.is_some_and(|column| substantive_value(cell_value(&row.cells, column)))
                });
            if !valid {
                report(
                    out,
                    "NMEM017",
                    "every metric row needs substantive calculation dimensions; unknown/N/A needs a reason",
                    row.line,
                    &table.section,
                );
                continue;
            }
            if let Some(column) = columns[0] {
                covered.insert(metric_name(cell_value(&row.cells, column)));
            }
            for column in [columns[3], columns[4]].into_iter().flatten() {
                operands.insert(metric_name(cell_value(&row.cells, column)));
            }
        }
    }

    // Calculation cells declare names independently; neighboring dimensions
    // cannot become part of a declaration's name.
    let mut cell_declarations = BTreeMap::<usize, Vec<&str>>::new();
    for run in runs
        .iter()
        .filter(|run| metric_section(run.section.as_deref()))
    {
        if let Some(row) = run.table_row {
            let names = cell_declarations.entry(row).or_default();
            for name in declared_metrics(&run.metric_text) {
                if names.len() <= MAX_DECLARED_METRICS && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    let mut claimed = BTreeMap::new();
    let claim_runs = || {
        runs.iter()
            .filter(|run| run.table_row.is_none())
            .chain(rows.values())
    };
    for run in claim_runs() {
        if metric_section(Some(&run.metric_text)) {
            continue;
        }
        let names = run
            .table_row
            .and_then(|row| cell_declarations.remove(&row))
            .unwrap_or_else(|| declared_metrics(&run.metric_text));
        if names.len() > MAX_DECLARED_METRICS
            || names
                .iter()
                .any(|name| name.chars().count() > MAX_METRIC_NAME_CHARS)
        {
            report(
                out,
                "NMEM017",
                "split key-metric declarations into at most 16 names of at most 96 characters per block/row",
                run.line,
                run.section,
            );
        }
        for name in names
            .into_iter()
            .take(MAX_DECLARED_METRICS)
            .filter(|name| name.chars().count() <= MAX_METRIC_NAME_CHARS)
        {
            claimed
                .entry(metric_name(name))
                .or_insert((run.line, run.section));
        }
    }
    let declared = claimed.keys().map(String::as_str).collect::<Vec<_>>();
    let mut measured = BTreeMap::new();
    for run in claim_runs() {
        if run.table_row.is_some() && metric_section(run.section.as_deref())
            || metric_section(Some(&run.metric_text))
        {
            continue;
        }
        for name in quantitative_metrics(&run.metric_text, &declared) {
            // Only actual numerator/denominator aliases of complete rows
            // authorize operand explanation within the calculation section.
            if metric_section(run.section.as_deref()) && operands.contains(name.as_str()) {
                continue;
            }
            measured.entry(name).or_insert((run.line, run.section));
        }
    }
    for (name, location) in measured {
        claimed.entry(name).or_insert(location);
    }
    for (name, (line, section)) in claimed {
        if !covered.contains(&name) {
            report(
                out,
                "NMEM017",
                &format!(
                    "key metric `{}` needs its own complete row in level-two `关键指标口径` (Key Metric Calculations)",
                    diagnostic_name(&name)
                ),
                line,
                section,
            );
        }
    }
}

fn metric_section(section: Option<&str>) -> bool {
    section.is_some_and(|section| {
        matches!(
            section.trim().to_ascii_lowercase().as_str(),
            "关键指标口径" | "key metric calculations"
        )
    })
}

fn substantive_value(value: &str) -> bool {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "" | "-" | "--" | "..." | "…" | "todo" | "tbd" | "unknown" | "n/a" | "未知" | "不适用"
    ) {
        return false;
    }
    for prefix in ["unknown", "n/a", "未知", "不适用"] {
        if let Some(reason) = lower.strip_prefix(prefix) {
            let reason = reason
                .trim_start_matches([' ', ':', '：', '-', '(', '（'])
                .trim_end_matches([')', '）']);
            return reason.chars().any(char::is_alphanumeric)
                && !["unknown", "n/a", "todo", "tbd", "未知", "不适用"]
                    .iter()
                    .any(|word| reason.starts_with(word));
        }
    }
    value.chars().any(char::is_alphanumeric)
}

fn policy_instruction(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let instruction = [
        "prefer ",
        "must ",
        "should ",
        "please ",
        "require ",
        "requires ",
        "必须",
        "应该",
        "要求",
        "请注明",
        "需要注明",
    ]
    .iter()
    .filter_map(|word| lower.find(word))
    .min();
    let Some(instruction) = instruction else {
        return false;
    };
    if ["was ", "were ", "measured ", "observed "]
        .iter()
        .any(|word| lower.contains(word))
    {
        return false;
    }
    let assertion = [
        "was ",
        "were ",
        "is ",
        "are ",
        "measured ",
        "observed ",
        "定义为",
        "占比为",
    ]
    .iter()
    .filter_map(|word| lower.find(word))
    .min();
    !assertion.is_some_and(|assertion| assertion < instruction)
        && !lower[..instruction].contains(" and ")
}

fn declared_metrics(text: &str) -> Vec<&str> {
    let mut names = Vec::new();
    for clause in claim_clauses(text).filter(|clause| !policy_instruction(clause)) {
        let lower = clause.to_ascii_lowercase();
        for marker in ["key metrics", "key metric", "关键指标"] {
            for (offset, _) in lower.match_indices(marker) {
                if offset > 0
                    && lower[..offset]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_ascii_alphanumeric())
                {
                    continue;
                }
                let tail = &clause[offset + marker.len()..];
                if tail.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                    continue;
                }
                let tail = tail.trim_start();
                let tail = if tail.starts_with([':', '：', '是', '为']) {
                    &tail[tail.chars().next().map_or(0, char::len_utf8)..]
                } else if tail
                    .get(..3)
                    .is_some_and(|word| word.eq_ignore_ascii_case("is "))
                {
                    &tail[3..]
                } else if tail
                    .get(..4)
                    .is_some_and(|word| word.eq_ignore_ascii_case("are "))
                {
                    &tail[4..]
                } else {
                    continue;
                };
                let tail = tail
                    .split_once(" and ")
                    .filter(|(_, action)| policy_instruction(action))
                    .map_or(tail, |(name, _)| name);
                for name in tail.split([',', '、', '，']).take(MAX_DECLARED_METRICS + 1) {
                    let name = name.trim();
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                    if names.len() > MAX_DECLARED_METRICS {
                        return names;
                    }
                }
            }
        }
    }
    names
}

// These aliases describe recognition, not equivalence of measured quantities.
const METRICS: [(&str, &str); 23] = [
    ("metadata share", "metadata share"),
    ("metadata ratio", "metadata share"),
    ("metadata percentage", "metadata share"),
    ("元数据占比", "metadata share"),
    ("元数据比例", "metadata share"),
    ("metadata占比", "metadata share"),
    ("latency", "latency"),
    ("延迟", "latency"),
    ("耗时", "latency"),
    ("throughput", "throughput"),
    ("吞吐", "throughput"),
    ("cpu usage", "cpu usage"),
    ("cpu utilization", "cpu usage"),
    ("cpu占比", "cpu usage"),
    ("cpu", "cpu usage"),
    ("reader wall", "reader wall"),
    ("critical path", "critical path"),
    ("memory usage", "memory usage"),
    ("rss", "rss"),
    ("qps", "qps"),
    ("error rate", "error rate"),
    ("cache hit rate", "cache hit rate"),
    ("写放大", "write amplification"),
];

fn metric_name(text: &str) -> String {
    let lower = text
        .trim()
        .trim_end_matches(['.', '。'])
        .to_ascii_lowercase();
    let normalized = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    METRICS
        .iter()
        .find(|(alias, _)| *alias == normalized)
        .map_or_else(|| normalized, |(_, name)| (*name).to_owned())
}

fn quantitative_metrics(text: &str, declared: &[&str]) -> BTreeSet<String> {
    let lower = text.to_ascii_lowercase();
    let mut names = BTreeSet::new();
    for clause in claim_clauses(&lower).filter(|clause| !policy_instruction(clause)) {
        // Names and quantities must share a logical claim, not a whole draft.
        let definition = [
            "defined as",
            "定义为",
            "口径为",
            "divided by",
            "占比为",
            "ratio is",
        ]
        .iter()
        .any(|word| clause.contains(word));
        let measured = clause.contains("$math$") || value_with_unit(clause);
        if !definition && !measured {
            continue;
        }
        let operand = ["defined as", "定义为", "divided by", "口径为"]
            .iter()
            .filter_map(|word| clause.find(word))
            .min();
        // Resolve declared occurrences once, not by rescanning the clause for
        // each alias occurrence. Overlapping declarations use the fuller name.
        let mut qualified = BTreeMap::<usize, &str>::new();
        for metric in declared {
            for start in alias_offsets(clause, metric) {
                for (alias, _) in METRICS {
                    for relative in alias_offsets(metric, alias) {
                        let name = qualified.entry(start + relative).or_insert(metric);
                        if metric.len() > name.len() {
                            *name = metric;
                        }
                    }
                }
            }
        }
        for (alias, name) in METRICS {
            for offset in alias_offsets(clause, alias) {
                if operand.is_some_and(|operand| offset > operand) {
                    continue;
                }
                names.insert(qualified.get(&offset).copied().unwrap_or(name).to_owned());
            }
        }
    }
    names
}

fn alias_offsets<'a>(text: &'a str, alias: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.match_indices(alias).filter_map(move |(offset, _)| {
        let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
        (!alias.is_ascii()
            || boundary(text[..offset].chars().next_back())
                && boundary(text[offset + alias.len()..].chars().next()))
        .then_some(offset)
    })
}

fn value_with_unit(text: &str) -> bool {
    text.char_indices().any(|(start, c)| {
        if !c.is_ascii_digit()
            || text[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
        {
            return false;
        }
        let tail = &text[start..];
        let end = tail
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(tail.len());
        let value = tail[..end].trim_end_matches('.');
        if value.parse::<f64>().is_err() {
            return false;
        }
        let unit = tail[end..].trim_start();
        [
            "%", "ms", "秒", "毫秒", "rows/sec", "qps", "gb", "mb", "ratio", "比例",
        ]
        .iter()
        .any(|suffix| {
            unit.strip_prefix(suffix).is_some_and(|after| {
                !suffix.is_ascii()
                    || *suffix == "%"
                    || after
                        .chars()
                        .next()
                        .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
            })
        })
    })
}

fn claim_clauses(text: &str) -> impl Iterator<Item = &str> {
    let mut chars = text.char_indices();
    let mut start = 0;
    let mut finished = false;
    std::iter::from_fn(move || {
        for (offset, c) in chars.by_ref() {
            let identifier_char =
                |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            let internal_dot = c == '.'
                && identifier_char(text[..offset].chars().next_back())
                && identifier_char(text[offset + 1..].chars().next());
            if matches!(c, '.' | '。' | ';' | '；' | '\n' | '!' | '?') && !internal_dot {
                let clause = &text[start..offset];
                start = offset + c.len_utf8();
                return Some(clause);
            }
        }
        if finished {
            None
        } else {
            finished = true;
            Some(&text[start..])
        }
    })
}
