use std::process::Command;

use nmem_lint::{CheckRequest, Profile, UnitType, check_memory};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_SHA: &str = "fedcba9876543210fedcba9876543210fedcba98";
const METRIC_HEADERS: [&str; 9] = [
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
const METRIC_VALUES: [&str; 9] = [
    "metadata share",
    "metadata wall divided by reader wall",
    "percent; monotonic wall",
    "metadata wall",
    "reader wall",
    "ratio of sums",
    "all readers; same ten minutes",
    "exclude missing; dedup request id",
    "not CPU or critical path",
];

fn draft(body: &str) -> String {
    format!(
        "# 契约：绑定可复核证据\n\n## 一句话结论\n\n说明边界。\n\n\
         ## 证据\n\n| item | observation |\n| --- | --- |\n| sample | observed |\n\n\
         {body}\n\n## 后续动作\n\n复核原件。\n"
    )
}

fn codes(body: &str) -> Vec<&'static str> {
    check_memory(&CheckRequest {
        content: &draft(body),
        unit_type: UnitType::Fact,
        profiles: &[Profile::General],
        max_prose_chars: 320,
    })
    .violations
    .into_iter()
    .map(|v| v.code)
    .collect()
}

fn binding(source: &str, path: &str, sha: &str, snapshot: &str) -> String {
    let snapshot = if snapshot.is_empty() {
        String::new()
    } else {
        format!("`{snapshot}`")
    };
    let sha = if sha.is_empty() {
        String::new()
    } else {
        format!("`{sha}`")
    };
    format!(
        "| source | repository | path | commit | snapshot |\n\
         | --- | --- | --- | --- | --- |\n\
         | `{source}` | github.com/acme/reader | `{path}` | {sha} | {snapshot} |"
    )
}

fn source_body(citation: &str, bindings: &str) -> String {
    format!("Source {citation}.\n\n```rust\nlet owner = value;\n```\n\n{bindings}")
}

fn metric_table(headers: &[&str], values: &[&str]) -> String {
    format!(
        "## 关键指标口径\n\n| {} |\n| {} |\n| {} |",
        headers.join(" | "),
        vec!["---"; headers.len()].join(" | "),
        values.join(" | ")
    )
}

#[test]
fn every_distinct_same_language_source_needs_its_own_binding() {
    let first = binding("src/one.rs", "src/one.rs", SHA, "");
    let body = source_body("`src/one.rs:1` and `src/two.rs:2`", &first);
    assert_eq!(codes(&body), ["NMEM016"]);
    let both = format!(
        "{first}\n\n{}",
        binding("src/two.rs", "src/two.rs", SHA, "")
    );
    assert!(codes(&source_body("`src/one.rs:1` and `src/two.rs:2`", &both)).is_empty());
}

#[test]
fn bindings_are_draft_wide_with_explicit_snapshot_aliases() {
    let body = source_body(
        "[snapshot](file:///srv/snap/reader/src/cache.rs#L42)",
        &format!(
            "## 来源身份\n\n{}",
            binding(
                "cache-source",
                "src/cache.rs",
                SHA,
                "file:///srv/snap/reader/src/cache.rs"
            )
        ),
    );
    assert!(codes(&body).is_empty(), "{body}");
    let inferred = source_body(
        "`snap/reader/src/cache.rs:42`",
        &binding("cache-source", "src/cache.rs", SHA, ""),
    );
    assert_eq!(codes(&inferred), ["NMEM016"]);
}

#[test]
fn absolute_snapshot_aliases_match_local_file_uri_citations_without_prefix_guessing() {
    let body = source_body(
        "[source](file:///srv/snap/reader/src/cache.rs#L42)",
        &binding(
            "cache",
            "src/cache.rs",
            SHA,
            "/srv/snap/reader/src/cache.rs",
        ),
    );
    assert!(codes(&body).is_empty(), "{body}");
    assert_eq!(
        codes(&source_body(
            "[source](file:///other/snap/reader/src/cache.rs#L42)",
            &binding(
                "cache",
                "src/cache.rs",
                SHA,
                "/srv/snap/reader/src/cache.rs"
            )
        )),
        ["NMEM016"]
    );
}

#[test]
fn basename_fallback_is_unique_and_never_matches_qualified_paths() {
    let single = binding("first", "src/cache.rs", SHA, "");
    assert!(codes(&source_body("`cache.rs:1`", &single)).is_empty());
    let ambiguous = format!(
        "{single}\n\n{}",
        binding("second", "other/cache.rs", SHA, "")
    );
    assert_eq!(codes(&source_body("`cache.rs:1`", &ambiguous)), ["NMEM016"]);
    assert!(codes(&source_body("`src/cache.rs:1`", &ambiguous)).is_empty());
    assert_eq!(
        codes(&source_body(
            "`src/cache.rs:1`",
            &binding("cache.rs", "cache.rs", SHA, "")
        )),
        ["NMEM016"]
    );
}

#[test]
fn identical_bindings_collapse_but_conflicting_aliases_fail() {
    let row = binding("src/cache.rs", "src/cache.rs", SHA, "snapshot/cache.rs");
    assert!(codes(&source_body("`src/cache.rs:1`", &format!("{row}\n\n{row}"))).is_empty());
    for conflict in [
        binding(
            "src/cache.rs",
            "src/cache.rs",
            OTHER_SHA,
            "snapshot/cache.rs",
        ),
        binding("second", "other/cache.rs", SHA, "src/cache.rs"),
        row.replace("acme/reader", "acme/other"),
    ] {
        let body = source_body("`src/cache.rs:1`", &format!("{row}\n\n{conflict}"));
        assert!(codes(&body).contains(&"NMEM016"), "{body}");
    }
}

#[test]
fn only_full_ascii_commit_in_a_self_contained_row_counts() {
    for commit in [
        "0123456",
        "main",
        "v1.0",
        "HEAD",
        "",
        "0123456789abcdef0123456789abcdef0123456z",
        "ａ123456789abcdef0123456789abcdef01234567",
    ] {
        let body = source_body(
            "`src/cache.rs:1`",
            &binding("cache", "src/cache.rs", commit, ""),
        );
        assert!(codes(&body).contains(&"NMEM016"), "{body}");
        assert!(!codes(&body).contains(&"NMEM014"), "{body}");
    }
    for commit in [SHA.to_ascii_uppercase(), "a".repeat(64)] {
        assert!(
            codes(&source_body(
                "`src/cache.rs:1`",
                &binding("cache", "src/cache.rs", &commit, "")
            ))
            .is_empty()
        );
    }
    for elsewhere in [
        format!("Revision `{SHA}`."),
        format!("```text\ncommit {SHA}\n```"),
        format!("```rust\nlet commit = \"{SHA}\";\n```"),
        format!("| commit |\n| --- |\n| {SHA} |"),
    ] {
        assert_eq!(
            codes(&source_body("`src/cache.rs:1`", &elsewhere)),
            ["NMEM016"]
        );
    }
}

#[test]
fn repository_and_relative_path_must_be_concrete() {
    for repo in [
        "github.com",
        "https://github.com",
        "TODO",
        "unknown",
        "org/repo",
        "example/repo",
    ] {
        let body =
            binding("cache", "src/cache.rs", SHA, "").replace("github.com/acme/reader", repo);
        assert!(
            codes(&source_body("`src/cache.rs:1`", &body)).contains(&"NMEM016"),
            "{repo}"
        );
    }
    for path in [
        "/src/cache.rs",
        "../cache.rs",
        "src/../cache.rs",
        "./cache.rs",
        "src/",
        "TODO",
    ] {
        assert!(
            codes(&source_body(
                "`cache.rs:1`",
                &binding("cache.rs", path, SHA, "")
            ))
            .contains(&"NMEM016"),
            "{path}"
        );
    }
}

#[test]
fn immutable_github_and_gitlab_links_bind_source_without_a_table() {
    for url in [
        format!("https://github.com/acme-tools/reader/blob/{SHA}/src/cache.rs#L1"),
        format!("http://github.com/acme-tools/reader/blob/{SHA}/src/cache.rs"),
        format!("https://gitlab.com/acme-tools/reader/-/blob/{SHA}/src/cache.rs"),
        format!("https://gitlab.example.test/group/acme-tools/reader/-/blob/{SHA}/src/cache.rs"),
    ] {
        assert!(
            codes(&source_body(&format!("[source]({url})"), "")).is_empty(),
            "{url}"
        );
    }
    for url in [
        "https://github.com/acme-tools/reader/blob/main/src/cache.rs",
        "https://github.com/acme-tools/reader/blob/0123456/src/cache.rs",
        "https://gitlab.com/acme-tools/reader/-/blob/HEAD/src/cache.rs",
    ] {
        assert_eq!(
            codes(&source_body(&format!("[source]({url})"), "")),
            ["NMEM016"],
            "{url}"
        );
    }
}

#[test]
fn immutable_links_cannot_silently_conflict_with_registry_path_identities() {
    let url = format!("https://github.com/acme-tools/reader/blob/{OTHER_SHA}/src/cache.rs");
    let registry = binding("cache", "src/cache.rs", SHA, "");
    let same_repository =
        registry.replace("github.com/acme/reader", "github.com/acme-tools/reader");
    for registry in [&registry, &same_repository] {
        let body = source_body(&format!("[source]({url})"), registry);
        let report = check_memory(&CheckRequest {
            content: &draft(&body),
            unit_type: UnitType::Fact,
            profiles: &[Profile::General],
            max_prose_chars: 320,
        });
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.code == "NMEM016" && v.message.contains("conflict")),
            "{:?}",
            report.violations
        );
    }
    assert!(
        codes(&source_body(
            &format!("[source]({})", url.replace(OTHER_SHA, SHA)),
            &same_repository
        ))
        .is_empty()
    );
}

#[test]
fn only_registry_cells_are_exempt_from_snippet_requirements() {
    let registry = binding("src/cache.rs", "src/cache.rs", SHA, "snap/cache.rs");
    assert!(codes(&registry).is_empty());
    assert_eq!(
        codes(&binding("src/cache.rs", "src/cache.rs", "", "")),
        ["NMEM016"]
    );
    let extra = registry
        .replace("| snapshot |", "| snapshot | analysis |")
        .replace(
            "| --- | --- | --- | --- | --- |",
            "| --- | --- | --- | --- | --- | --- |",
        )
        .replace(
            "| `snap/cache.rs` |",
            "| `snap/cache.rs` | `src/cache.rs:42` |",
        );
    assert_eq!(codes(&extra), ["NMEM014"]);
    assert_eq!(
        codes(&format!("{registry}\n\nAnalysis cites `src/cache.rs:42`.")),
        ["NMEM014"]
    );
    assert_eq!(
        codes("| source | meaning |\n| --- | --- |\n| src/cache.rs | analysis |"),
        ["NMEM014", "NMEM016"]
    );
}

#[test]
fn source_literal_and_formatting_controls_keep_ast_boundaries() {
    for body in [
        "```json\n{\"path\":\"src/cache.rs\",\"commit\":\"HEAD\"}\n```",
        "`{\"path\":\"src/cache.rs\"}`",
        "```rust\nlet path = \"src/cache.rs\";\n```",
        "| stem | suffix |\n| --- | --- |\n| cache | .rs |",
    ] {
        assert!(codes(body).is_empty(), "{body}");
    }
    for citation in [
        "src/**cache**.rs:1",
        "- `src/cache.rs:1`",
        "> src/cache.rs:1",
    ] {
        let body = source_body(citation, &binding("cache", "src/cache.rs", SHA, ""));
        assert!(codes(&body).is_empty(), "{body}");
        assert!(codes(&body.replace('\n', "\r\n")).is_empty());
    }
}

#[test]
fn diagnostics_bind_claim_and_source_to_their_own_lines_and_sections() {
    let body =
        "Source `src/cache.rs:42`.\n\n```rust\nlet owner = value;\n```\n\nmetadata share is 25%.";
    let content = draft(body).replace('\n', "\r\n");
    let report = check_memory(&CheckRequest {
        content: &content,
        unit_type: UnitType::Fact,
        profiles: &[Profile::General],
        max_prose_chars: 320,
    });
    for code in ["NMEM016", "NMEM017"] {
        let violation = report.violations.iter().find(|v| v.code == code).unwrap();
        assert_eq!(violation.section.as_deref(), Some("证据"));
        let text = content.lines().nth(violation.line.unwrap() - 1).unwrap();
        assert!(text.contains(if code == "NMEM016" { "cache.rs" } else { "25%" }));
    }
}

#[test]
fn key_metric_claim_requires_a_nonempty_dedicated_h2_table() {
    for tail in [
        "",
        "## 关键指标口径\n\nExplained in prose.",
        "### 关键指标口径\n\n| metric | definition |\n| --- | --- |\n| metadata share | ratio |",
        "## 关键指标口径\n\n| metric | definition |\n| --- | --- |",
        "## 其他口径\n\n| metric | definition |\n| --- | --- |\n| metadata share | ratio |",
        "> ## 关键指标口径\n>\n> | metric | definition |\n> | --- | --- |\n> | metadata share | ratio |",
    ] {
        assert!(
            codes(&format!("Key metric: metadata share.\n\n{tail}")).contains(&"NMEM017"),
            "{tail}"
        );
    }
    let body = format!(
        "Key metric: metadata share.\n\n{}",
        metric_table(&METRIC_HEADERS, &METRIC_VALUES)
    );
    assert!(codes(&body).is_empty(), "{body}");
    assert!(codes(&body.replace("## 关键指标口径", "## Key Metric Calculations")).is_empty());
}

#[test]
fn complete_metric_contracts_cannot_borrow_h3_other_section_or_quote_ownership() {
    let table = metric_table(&METRIC_HEADERS, &METRIC_VALUES);
    let quoted = table
        .lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    for misplaced in [
        table.replace("## 关键指标口径", "### 关键指标口径"),
        table.replace("## 关键指标口径", "## 其他口径"),
        quoted,
    ] {
        assert!(
            codes(&format!("Key metric: metadata share.\n\n{misplaced}")).contains(&"NMEM017"),
            "{misplaced}"
        );
        assert!(codes(&format!("Key metric: metadata share.\n\n{table}")).is_empty());
    }
}

#[test]
fn each_metric_dimension_is_required_and_substantive() {
    for missing in 0..METRIC_HEADERS.len() {
        let headers = METRIC_HEADERS
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != missing)
            .map(|(_, value)| *value)
            .collect::<Vec<_>>();
        let values = METRIC_VALUES
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != missing)
            .map(|(_, value)| *value)
            .collect::<Vec<_>>();
        let body = format!(
            "Key metric: metadata share.\n\n{}",
            metric_table(&headers, &values)
        );
        assert!(
            codes(&body).contains(&"NMEM017"),
            "missing {}",
            METRIC_HEADERS[missing]
        );
        for placeholder in ["", "-", "...", "TODO", "unknown", "N/A"] {
            let mut values = METRIC_VALUES;
            values[missing] = placeholder;
            let body = format!(
                "Key metric: metadata share.\n\n{}",
                metric_table(&METRIC_HEADERS, &values)
            );
            assert!(
                codes(&body).contains(&"NMEM017"),
                "{}: {placeholder}",
                METRIC_HEADERS[missing]
            );
        }
    }
}

#[test]
fn unknown_dimensions_with_reasons_do_not_demand_invented_measurements() {
    let mut values = METRIC_VALUES;
    values[3] = "unknown: CPU was not collected";
    values[4] = "N/A: wall durations are not a critical path";
    assert!(
        codes(&format!(
            "Key metric: metadata share.\n\n{}",
            metric_table(&METRIC_HEADERS, &values)
        ))
        .is_empty()
    );
    for bad in ["unknown: unknown", "N/A: -", "unknown: TODO"] {
        values[3] = bad;
        assert!(
            codes(&metric_table(&METRIC_HEADERS, &values)).contains(&"NMEM017"),
            "{bad}"
        );
    }
}

#[test]
fn every_explicitly_declared_metric_needs_its_own_row() {
    let table = metric_table(&METRIC_HEADERS, &METRIC_VALUES);
    let body = format!("Key metrics: metadata share, throughput.\n\n{table}");
    assert_eq!(codes(&body), ["NMEM017"]);
    let repaired = format!(
        "{body}\n| throughput | completed per second | rows/sec | completed | seconds | sum | all readers; ten minutes | dedup id | not ingest bytes |"
    );
    assert!(codes(&repaired).is_empty(), "{repaired}");
    let unrelated = table.replace("| metadata share |", "| unrelated |");
    assert_eq!(
        codes(&format!("Key metric: metadata share.\n\n{unrelated}")),
        ["NMEM017"]
    );
}

#[test]
fn quantitative_metric_claims_trigger_without_a_key_marker() {
    for claim in [
        "metadata share is 25%.",
        "元数据占比为 25%。",
        "metadata ratio is $\\frac{m}{d}$.",
        "metadata share is defined as metadata wall divided by reader wall.",
        "Latency was 25 ms.",
        "**metadata** share is\n25%.",
        "- metadata share is\n  25%.",
        "> metadata share is\n> 25%.",
        "| metric | observation |\n| --- | --- |\n| metadata share | 25% |",
    ] {
        assert!(codes(claim).contains(&"NMEM017"), "{claim}");
        let values = if claim.contains("Latency") {
            let mut values = METRIC_VALUES;
            values[0] = "latency";
            values
        } else {
            METRIC_VALUES
        };
        let repaired = format!("{claim}\n\n{}", metric_table(&METRIC_HEADERS, &values));
        assert!(codes(&repaired).is_empty(), "{repaired}");
        assert!(codes(&repaired.replace('\n', "\r\n")).is_empty());
    }
}

#[test]
fn incidental_algebra_policy_and_literals_do_not_declare_metrics() {
    for body in [
        "Metadata and latency are metric names.",
        "`sql_latency` is a metric identifier.",
        "Generic ratio: $r=\\frac{m}{d}$.",
        "ratio: m/d.",
        "Prefer tables for key metrics and explain the denominator.",
        "关键指标必须注明分子、分母和窗口。",
        "Metadata should be explained; prefer percentages.",
        "metadata share.\n\nThe unrelated sample is 25%.",
        "| subject | meaning |\n| --- | --- |\n| metadata share | name |\n| unrelated | 25% |",
        "```sql\nSELECT 'metadata share is 25%';\n```",
        "`SELECT 'metadata share is 25%'`",
        "```json\n{\"key metric\":\"metadata share\",\"value\":\"25%\"}\n```",
        "`{\"key metric\":\"metadata share\",\"value\":\"25%\"}`",
        "`latency=25ms` is a code literal.",
        "```text\nKey metric: metadata share.\n```",
    ] {
        assert!(!codes(body).contains(&"NMEM017"), "{body}");
    }
}

#[test]
fn descriptive_metric_policy_rows_and_titles_are_not_named_declarations() {
    for body in [
        "明确关键指标计算，而不是只列数值。",
        "对每个关键指标定义八维口径，不用散落keywords或无关表格代替。",
        "| gate | evidence | boundary |\n| --- | --- | --- |\n| new default lint gates | source绑定与关键指标合同单独验收 | 结构和关联gate，不是数据真值oracle |",
        "| action | condition |\n| --- | --- |\n| new key metric | definition/unit-clock/numerator/denominator/aggregation/population-window/missing-dedup/boundary完整 |",
    ] {
        assert!(!codes(body).contains(&"NMEM017"), "{body}");
    }
}

#[test]
fn explanatory_operands_in_metric_section_use_its_validated_calculation_contract() {
    let table = metric_table(&METRIC_HEADERS, &METRIC_VALUES)
        .replace("| metadata share |", "| Metadata reader ratio |");
    let body =
        format!("{table}\n\n一个仅有 $47.163566$ ms reader wall 的shard具有 $40.65\\%$ ratio。");
    assert!(codes(&body).is_empty(), "{body}");
    let additional = format!("{body}\n\nKey metric: reader wall.");
    assert_eq!(codes(&additional), ["NMEM017"]);
}

#[test]
fn declarations_survive_emphasis_wrapping_lists_quotes_and_named_rows() {
    for claim in [
        "**Key metric**: `metadata share`.",
        "Key metric:\nmetadata share.",
        "- Key metric:\n  metadata share.",
        "> Key metric:\n> metadata share.",
        "关键指标：metadata share。",
        "| declaration | name |\n| --- | --- |\n| Key metric | metadata share |",
    ] {
        assert!(codes(claim).contains(&"NMEM017"), "{claim}");
        let repaired = format!(
            "{claim}\n\n{}",
            metric_table(&METRIC_HEADERS, &METRIC_VALUES)
        );
        assert!(codes(&repaired).is_empty(), "{repaired}");
    }
}

#[test]
fn declarations_with_is_and_chinese_copulas_name_the_metric_not_the_verb() {
    for claim in [
        "The key metric is metadata share.",
        "关键指标是 metadata share。",
        "关键指标为 metadata share。",
    ] {
        assert!(codes(claim).contains(&"NMEM017"), "{claim}");
        let repaired = format!(
            "{claim}\n\n{}",
            metric_table(&METRIC_HEADERS, &METRIC_VALUES)
        );
        assert!(codes(&repaired).is_empty(), "{repaired}");
    }
}

#[test]
fn quantitative_claims_do_not_borrow_numbers_from_another_sentence() {
    for body in [
        "Metadata share is a field name. The unrelated sample is 25%.",
        "**Metadata share** is a field name. The unrelated sample is 25%.",
        "Metadata share is a field name。The unrelated sample is 25%.",
    ] {
        assert!(!codes(body).contains(&"NMEM017"), "{body}");
    }
    assert!(codes("metadata share is 25.5%.").contains(&"NMEM017"));
    assert!(codes("CPU was 70%.").contains(&"NMEM017"));
    assert!(codes("metadata percentage was 25%.").contains(&"NMEM017"));
}

#[test]
fn declared_metric_limits_fail_closed_with_bounded_diagnostics() {
    for declaration in [
        format!(
            "Key metrics: {}.",
            (0..17)
                .map(|i| format!("metric{i}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!("Key metric: {}.", "x".repeat(4096)),
    ] {
        let content = draft(&declaration);
        let report = check_memory(&CheckRequest {
            content: &content,
            unit_type: UnitType::Fact,
            profiles: &[Profile::General],
            max_prose_chars: 10000,
        });
        let violations = report
            .violations
            .iter()
            .filter(|v| v.code == "NMEM017")
            .collect::<Vec<_>>();
        assert!(!violations.is_empty());
        assert!(violations.len() <= 17, "{violations:?}");
        assert!(violations.iter().all(|v| v.message.len() < 400));
    }
}

#[test]
fn complete_rows_isolate_the_seventeen_name_limit_and_sixteen_name_boundary() {
    let names = (0..17).map(|i| format!("metric{i}")).collect::<Vec<_>>();
    let rows = names
        .iter()
        .map(|name| {
            let mut values = METRIC_VALUES;
            values[0] = name;
            format!("| {} |", values.join(" | "))
        })
        .collect::<Vec<_>>();
    let table = format!(
        "## 关键指标口径\n\n| {} |\n| {} |\n{}",
        METRIC_HEADERS.join(" | "),
        vec!["---"; METRIC_HEADERS.len()].join(" | "),
        rows.join("\n")
    );
    let body = format!("Key metrics: {}.\n\n{table}", names.join(", "));
    let report = check_memory(&CheckRequest {
        content: &draft(&body),
        unit_type: UnitType::Fact,
        profiles: &[Profile::General],
        max_prose_chars: 320,
    });
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    assert_eq!(report.violations[0].code, "NMEM017");
    assert!(
        report.violations[0]
            .message
            .contains("split key-metric declarations")
    );
    let split = format!(
        "Key metrics: {}.\n\nKey metric: {}.\n\n{table}",
        names[..16].join(", "),
        names[16]
    );
    assert!(codes(&split).is_empty(), "{split}");
    let boundary = format!(
        "Key metrics: {}.\n\n{}",
        names[..16].join(", "),
        table.strip_suffix(rows[16].as_str()).unwrap()
    );
    assert!(codes(&boundary).is_empty(), "{boundary}");
}

#[test]
fn registry_headers_and_metric_cells_use_parser_values_not_raw_pipes() {
    let source = binding("cache", "src/cache.rs", SHA, "")
        .replace("| source | repository |", "| **source** | `repository` |")
        .replace("github.com/acme/reader", "github.com/acme-tools/reader");
    assert!(codes(&source_body("`src/cache.rs:1`", &source)).is_empty());
    assert_eq!(
        codes(&source_body(
            "`src/cache.rs:1`",
            &source.replace(SHA, "HEAD")
        )),
        ["NMEM016"]
    );
    assert!(
        codes(&source_body(
            "`src/cache.rs:1`",
            &source.replace(SHA, "HEAD").replace("HEAD", SHA)
        ))
        .is_empty()
    );
    let mut values = METRIC_VALUES;
    values[1] = "metadata wall \\| reader wall";
    values[2] = "percent; monotonic clock";
    let body = format!(
        "Key metric: metadata share.\n\n{}",
        metric_table(&METRIC_HEADERS, &values)
    );
    assert!(codes(&body).is_empty(), "{body}");
}

#[test]
fn review_correction_independent_calculation_section_claim_needs_its_own_row() {
    let table = metric_table(&METRIC_HEADERS, &METRIC_VALUES);
    let body = format!("{table}\n\nLatency was 25 ms.");
    assert_eq!(codes(&body), ["NMEM017"]);
    let mut values = METRIC_VALUES;
    values[0] = "latency";
    let repaired = format!("{table}\n| {} |\n\nLatency was 25 ms.", values.join(" | "));
    assert!(codes(&repaired).is_empty(), "{repaired}");
    let unrelated = table.replace("| reader wall |", "| completed work |");
    assert!(codes(&format!("{unrelated}\n\nReader wall was 25 ms.")).contains(&"NMEM017"));
    let unknown = table.replace("| metadata wall |", "| unknown: CPU was not collected |");
    assert_eq!(codes(&format!("{unknown}\n\nCPU was 70%.")), ["NMEM017"]);
}

#[test]
fn review_correction_dotted_declarations_match_exact_names() {
    for name in ["latency.p99", "request.latency"] {
        let claim = format!("Key metric: `{name}`.");
        assert_eq!(codes(&claim), ["NMEM017"], "{claim}");
        let mut values = METRIC_VALUES;
        values[0] = name;
        let repaired = format!("{claim}\n\n{}", metric_table(&METRIC_HEADERS, &values));
        assert!(codes(&repaired).is_empty(), "{repaired}");
        values[0] = "latency";
        assert!(
            codes(&format!(
                "{claim}\n\n{}",
                metric_table(&METRIC_HEADERS, &values)
            ))
            .contains(&"NMEM017")
        );
    }
    assert!(!codes("`request.latency` is a field identifier.").contains(&"NMEM017"));
}

#[test]
fn review_correction_policy_words_cannot_erase_observations_or_declarations() {
    for (claim, name) in [
        ("Latency was 25 ms and requires investigation.", "latency"),
        ("CPU was 70% and requires investigation.", "cpu usage"),
        (
            "Requires investigation because latency was 25 ms.",
            "latency",
        ),
        (
            "Key metric: throughput; please investigate it.",
            "throughput",
        ),
        (
            "Key metric: throughput and requires investigation.",
            "throughput",
        ),
    ] {
        assert_eq!(codes(claim), ["NMEM017"], "{claim}");
        let mut values = METRIC_VALUES;
        values[0] = name;
        let repaired = format!("{claim}\n\n{}", metric_table(&METRIC_HEADERS, &values));
        assert!(codes(&repaired).is_empty(), "{repaired}");
    }
    for instruction in [
        "Latency should be below 25 ms.",
        "Please report CPU usage above 70%.",
        "Key metric: throughput should be documented.",
    ] {
        assert!(!codes(instruction).contains(&"NMEM017"), "{instruction}");
    }
}

#[test]
fn review_correction_calculation_cells_cannot_hide_explicit_declarations() {
    let table = metric_table(&METRIC_HEADERS, &METRIC_VALUES);
    for body in [
        table.replace("not CPU or critical path", "Key metric: throughput"),
        table
            .replace("| boundary |", "| boundary | note |")
            .replace(
                "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
                "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
            )
            .replace(
                "| not CPU or critical path |",
                "| not CPU or critical path | Key metric: throughput |",
            ),
    ] {
        assert_eq!(codes(&body), ["NMEM017"], "{body}");
        let mut values = METRIC_VALUES;
        values[0] = "throughput";
        let repaired = format!("{body}\n| {} | ordinary note |", values.join(" | "));
        assert!(codes(&repaired).is_empty(), "{repaired}");
    }
    assert!(codes(&table).is_empty());
}

#[test]
fn review_correction_qualified_latency_measurements_keep_distinct_identities() {
    let mut p99 = METRIC_VALUES;
    p99[0] = "p99 latency";
    let table = metric_table(&METRIC_HEADERS, &p99);
    let one = format!("Key metric: p99 latency.\n\np99 latency was 25 ms.\n\n{table}");
    assert!(codes(&one).is_empty(), "{one}");
    let mut p50 = METRIC_VALUES;
    p50[0] = "p50 latency";
    let both = format!(
        "Key metrics: p50 latency, p99 latency.\n\np50 latency was 10 ms; p99 latency was 25 ms.\n\n{table}\n| {} |",
        p50.join(" | ")
    );
    assert!(codes(&both).is_empty(), "{both}");
    let missing = both.replace(&format!("\n| {} |", p50.join(" | ")), "");
    let report = check_memory(&CheckRequest {
        content: &draft(&missing),
        unit_type: UnitType::Fact,
        profiles: &[Profile::General],
        max_prose_chars: 320,
    });
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    assert!(report.violations[0].message.contains("`p50 latency`"));
    assert!(codes("Latency was 25 ms.").contains(&"NMEM017"));
}

#[test]
fn review_correction_panel_and_counter_identifiers_are_not_measured_quantities() {
    for body in [
        "P10读取operator级`run_cpu_ms`，没有独立metadata CPU numerator；gateway的该列还是elapsed-like，不能不核验就并入真实CPU population。",
        "P10 reads `run_cpu_ms`, not an independent metadata CPU numerator.",
        "CPU counter run_cpu_ms belongs to panel P10.",
        "Latency panel P99 describes the latency_ms field.",
        "CPU version 11 describes a clock in ms.",
    ] {
        assert!(!codes(body).contains(&"NMEM017"), "{body}");
    }
    for body in [
        "CPU was 70%.",
        "CPU time was 25 ms.",
        "CPU time was 25ms.",
        "Latency was 25.5 ms.",
        "Latency was $25$ ms.",
        "metadata share was 25%.",
    ] {
        assert!(codes(body).contains(&"NMEM017"), "{body}");
    }
}

#[test]
fn review_correction_cli_qualified_latency_fails_then_repairs() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("draft.md");
    let mut values = METRIC_VALUES;
    values[0] = "p99 latency";
    let claim = "Key metric: p99 latency.\n\np99 latency was 25 ms.";
    for (body, exit, valid) in [
        (claim.to_owned(), 2, false),
        (
            format!("{claim}\n\n{}", metric_table(&METRIC_HEADERS, &values)),
            0,
            true,
        ),
    ] {
        std::fs::write(&input, draft(&body)).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_nmem-lint"))
            .args([
                "check",
                "--input",
                input.to_str().unwrap(),
                "--unit-type",
                "fact",
                "--profile",
                "general",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(exit), "{output:?}");
        let receipt: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(receipt["schema_version"], 1);
        assert_eq!(receipt["valid"], valid);
        if !valid {
            let violations = receipt["violations"].as_array().unwrap();
            assert_eq!(violations.len(), 1, "{violations:?}");
            assert_eq!(violations[0]["code"], "NMEM017");
            assert!(
                violations[0]["message"]
                    .as_str()
                    .unwrap()
                    .contains("`p99 latency`")
            );
        }
    }
}

#[test]
fn cli_fails_then_repairs_both_default_gates_without_schema_changes() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("draft.md");
    let body =
        "Source `src/cache.rs:1`.\n\n```rust\nlet owner = value;\n```\n\nmetadata share is 25%.";
    for (content, exit, valid) in [
        (draft(body), 2, false),
        (
            draft(&format!(
                "{body}\n\n{}\n\n{}",
                binding("cache", "src/cache.rs", SHA, ""),
                metric_table(&METRIC_HEADERS, &METRIC_VALUES)
            )),
            0,
            true,
        ),
    ] {
        std::fs::write(&input, content).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_nmem-lint"))
            .args([
                "check",
                "--input",
                input.to_str().unwrap(),
                "--unit-type",
                "fact",
                "--profile",
                "general",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(exit), "{output:?}");
        let receipt: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(receipt["schema_version"], 1);
        assert_eq!(receipt["valid"], valid);
        let codes = receipt["violations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["code"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            codes,
            if valid {
                vec![]
            } else {
                vec!["NMEM016", "NMEM017"]
            }
        );
    }
}
