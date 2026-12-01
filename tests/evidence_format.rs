use std::process::Command;

use nmem_lint::{CheckRequest, Profile, UnitType, check_memory};

fn draft(body: &str) -> String {
    format!(
        "# 证据格式：可复核约束\n\n## 一句话结论\n\n说明要可复核。\n\n\
         ## 证据\n\n| 项 | 内容 |\n| --- | --- |\n| 样本 | 实际观察 |\n\n\
         {body}\n\n## 来源身份\n\n\
         | source | repository | path | commit | snapshot |\n\
         | --- | --- | --- | --- | --- |\n\
         | src/cache.rs | github.com/acme/reader | src/cache.rs | 0123456789abcdef0123456789abcdef01234567 | file:///srv/project/src/cache.rs |\n\
         | cache.cc | github.com/acme/reader | src/cache.cc | 0123456789abcdef0123456789abcdef01234567 | |\n\
         | cache.cpp | github.com/acme/reader | src/cache.cpp | 0123456789abcdef0123456789abcdef01234567 | |\n\
         | cache.py | github.com/acme/reader | src/cache.py | 0123456789abcdef0123456789abcdef01234567 | |\n\
         | cache.sh | github.com/acme/reader | src/cache.sh | 0123456789abcdef0123456789abcdef01234567 | |\n\
         | cache.sql | github.com/acme/reader | src/cache.sql | 0123456789abcdef0123456789abcdef01234567 | |\n\
         | queries/query.sql | github.com/acme/reader | queries/query.sql | 0123456789abcdef0123456789abcdef01234567 | |\n\
         | x.rs | github.com/acme/reader | x.rs | 0123456789abcdef0123456789abcdef01234567 | |\n\n\
         ## 后续动作\n\n检查原件。\n"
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

#[test]
fn latex_math_is_rendered_not_inline_code_or_plain_equations() {
    for body in [
        "比例为 $r=\\frac{m}{d}$。",
        "$$\nr=100\\frac{m}{d}\n$$",
        "| 公式 | 值 |\n| --- | --- |\n| $r=m/d$ | 比例 |",
    ] {
        assert!(codes(body).is_empty(), "{body}");
    }
    for body in [
        "公式 r = m / d。",
        "公式为 `r=m/d`。",
        "公式为 `$r=m/d$`。",
        "| 公式 | 值 |\n| --- | --- |\n| `r=m/d` | 比例 |",
        "**r** = **m** / d。",
        "\\$r=m/d\\$",
        "```latex\nr=\\frac{m}{d}\n```",
    ] {
        assert!(codes(body).contains(&"NMEM013"), "{body}");
    }
}

#[test]
fn literal_code_currency_paths_and_urls_are_not_formula_claims() {
    let body = r#"成本 \$5；version=11；`sql_latency` 是字段。

`https://example.test/x/y?a=1`；`src/cache.rs` 是文件引用。

```rust
let r = m / d;
let price = "$5";
```

~~~sql
SELECT '$x$', '$$' FROM events;
~~~
"#;
    assert!(!codes(body).contains(&"NMEM013"));
}

#[test]
fn literal_versions_do_not_borrow_arithmetic_from_unrelated_paths() {
    for body in [
        "version=11; log file /var/log/app.log.",
        "`version=11`; log file `/var/log/app.log`.",
        "version=11; log file\n/var/log/app.log.",
        "version=11; log file https://example.test/x/y?a=1.",
        "version=11; `sql_latency` and /m/d are literals.",
    ] {
        assert_eq!(codes(body), Vec::<&str>::new(), "{body}");
    }
}

#[test]
fn numbered_references_are_not_bare_fractions() {
    for body in [
        "P55/P56 are panel references, not a ratio.",
        "`P55/P56` are panel references.",
        "| panels | meaning |\n| --- | --- |\n| P55/P56 | independent MAX |",
        "A12/B34 and v1/v2 are identifiers.",
        "I/O and i/o describe input/output.",
    ] {
        assert_eq!(codes(body), Vec::<&str>::new(), "{body}");
    }
}

#[test]
fn bare_fractions_require_math_with_or_without_spaces() {
    for body in [
        "ratio: m/d.",
        "ratio: m / d.",
        "ratio: `m/d`.",
        "ratio: `m / d`.",
        "ratio: m/ d.",
        "ratio: m /d.",
        "ratio: 2 / 3.",
        "ratio: M_i / D_i.",
        "ratio: SUM(metadata)/SUM(reader).",
        "ratio: SUM(metadata) / SUM(reader).",
        "version=11; actual formula r=m/d.",
    ] {
        assert_eq!(codes(body), ["NMEM013"], "{body}");
    }
    for body in ["ratio: $m / d$.", "ratio: $M_i / D_i$."] {
        assert_eq!(codes(body), Vec::<&str>::new(), "{body}");
    }
}

#[test]
fn review_correction_na_variables_are_not_reason_bearing_placeholders() {
    for body in [
        "ratio: n / a.",
        "ratio: n/a.",
        "ratio: `n / a`.",
        "ratio: `n/a`.",
        "ratio: N/A.",
        "ratio: n / a: not a ratio.",
        "N/A: not collected; ratio: n/a.",
    ] {
        assert_eq!(codes(body), ["NMEM013"], "{body}");
    }
    for body in [
        "ratio: $n/a$.",
        "| denominator | meaning |\n| --- | --- |\n| N/A: not a ratio | no denominator |",
        "| denominator | meaning |\n| --- | --- |\n| n/a: not a ratio | no denominator |",
        "N/A: CPU was not collected.",
        "N/A - not a ratio.",
        "N/A (not a ratio).",
        "I/O and i/o describe input/output.",
    ] {
        assert!(codes(body).is_empty(), "{body}");
    }
}

#[test]
fn wrapped_math_is_one_logical_paragraph() {
    for body in [
        "formula r =\nm / d.",
        "formula r =  \nm / d.",
        "formula r =\\\nm / d.",
        "- formula r =\n  m / d.",
        "> formula r =\n> m / d.",
    ] {
        assert_eq!(codes(body), ["NMEM013"], "{body}");
    }
    for body in [
        "formula $r =\nm / d$.",
        "literal version=11.\n\nA different paragraph names /var/log/app.log.",
        "literal version=11.\n\nA different paragraph names a path.",
    ] {
        assert_eq!(codes(body), Vec::<&str>::new(), "{body}");
    }
}

#[test]
fn wrapped_sql_analysis_requires_its_section_fence() {
    for body in [
        "SQL\nanalysis: predicate is wrong.",
        "SQL  \nanalysis: predicate is wrong.",
        "- SQL\n  analysis: predicate is wrong.",
        "> SQL\n> analysis: predicate is wrong.",
    ] {
        assert_eq!(codes(body), ["NMEM015"], "{body}");
        let repaired = format!("{body}\n\n```sql\nSELECT id FROM events;\n```");
        assert_eq!(codes(&repaired), Vec::<&str>::new(), "{repaired}");
    }
    assert_eq!(
        codes("Supports SQL.\n\nAn unrelated analysis discusses storage."),
        Vec::<&str>::new()
    );
}

#[test]
fn source_citations_keep_cells_and_inline_formatting_separate() {
    for citation in [
        "cache.rs",
        "`cache.rs`",
        "src/**cache**.rs:42",
        "[source](src/cache.rs:42)",
    ] {
        let body = format!("| citation | meaning |\n| --- | --- |\n| {citation} | metadata |");
        assert_eq!(codes(&body), ["NMEM014"], "{body}");
        let repaired = format!("{body}\n\n```rust\nlet owner = value;\n```");
        assert_eq!(codes(&repaired), Vec::<&str>::new(), "{repaired}");
    }
    assert_eq!(
        codes("| stem | extension |\n| --- | --- |\n| cache | .rs |"),
        Vec::<&str>::new()
    );
}

#[test]
fn sql_analysis_joins_table_cells_with_separators() {
    for body in [
        "| subject | judgment |\n| --- | --- |\n| SQL | analysis: predicate is wrong |",
        "| SQL | analysis: predicate is wrong |\n| --- | --- |\n| events | observed |",
        "| subject | judgment |\n| --- | --- |\n| **SQL** | analysis: predicate is wrong |",
    ] {
        assert_eq!(codes(body), ["NMEM015"], "{body}");
        let repaired = format!("{body}\n\n```sql\nSELECT id FROM events;\n```");
        assert_eq!(codes(&repaired), Vec::<&str>::new(), "{repaired}");
    }
    assert_eq!(
        codes("| subject | judgment |\n| --- | --- |\n| SQL | supported |\n| storage | analysis |"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("| subject | judgment |\n| --- | --- |\n| m | / d |"),
        Vec::<&str>::new()
    );
}

#[test]
fn multiline_h2_citations_belong_to_the_completed_heading() {
    for heading in [
        "Implementation\n[src/cache.rs](src/cache.rs)\n---",
        "Implementation\n`src/cache.rs:42`\n---",
        "Implementation\nsrc/**cache**.rs:42\n---",
        "## Implementation [src/cache.rs](src/cache.rs)",
    ] {
        let repaired = format!("{heading}\n\n```rust\nlet owner = value;\n```");
        assert_eq!(codes(&repaired), Vec::<&str>::new(), "{repaired}");
        let unrelated =
            format!("{heading}\n\n## Other section\n\n```rust\nlet owner = value;\n```");
        assert_eq!(codes(&unrelated), ["NMEM014"], "{unrelated}");
    }
    let previous = "```rust\nlet owner = value;\n```\n\nImplementation\n\
                    [src/cache.rs](src/cache.rs)\n---";
    assert_eq!(codes(previous), ["NMEM014"]);
}

#[test]
fn nested_rust_comment_only_fences_are_not_source_evidence() {
    for language in ["rust", "rs"] {
        for comment in [
            "/* outer /* inner */ tail */",
            "/* outer\n/* inner */\ntail */",
            "/* outer /* middle /* inner */ tail */ end */",
            "/* unterminated /* inner */",
        ] {
            let body = format!("Source `cache.rs:42`.\n\n```{language}\n{comment}\n```");
            assert_eq!(codes(&body), ["NMEM014"], "{body}");
        }
        for code in [
            "/* outer /* inner */ tail */ let owner = value;",
            "/* outer\n/* inner */\ntail */\nlet owner = value;",
        ] {
            let body = format!("Source `cache.rs:42`.\n\n```{language}\n{code}\n```");
            assert_eq!(codes(&body), Vec::<&str>::new(), "{body}");
        }
    }
}

#[test]
fn source_comment_markers_follow_the_fence_language() {
    for language in ["cpp", "c++", "cxx", "c"] {
        let code = format!("Source `cache.cpp:42`.\n\n```{language}\n--remaining;\n```");
        assert_eq!(codes(&code), Vec::<&str>::new(), "{code}");
        let comments =
            format!("Source `cache.cpp:42`.\n\n```{language}\n// comment\n/* note */\n```");
        assert_eq!(codes(&comments), ["NMEM014"], "{comments}");
    }
    for (file, language, code) in [
        ("cache.rs", "rust", "#[derive(Debug)]\nstruct Cache;"),
        ("cache.py", "python", "//remaining"),
        ("cache.sql", "sql", "#temporary_table"),
    ] {
        let body = format!("Source `{file}:42`.\n\n```{language}\n{code}\n```");
        assert_eq!(codes(&body), Vec::<&str>::new(), "{body}");
    }
    for (file, language, comment) in [
        ("cache.py", "python", "# comment"),
        ("cache.sh", "bash", "# comment"),
        ("cache.sql", "sql", "-- comment\n/* note */"),
    ] {
        let body = format!("Source `{file}:42`.\n\n```{language}\n{comment}\n```");
        assert_eq!(codes(&body), ["NMEM014"], "{body}");
    }
}

#[test]
fn repeated_extension_input_returns_bounded_receipts_at_default_prose_limit() {
    let token = format!("x{}1", ".rs:".repeat(512));
    assert_eq!(codes(&format!("Source `{token}`.")), ["NMEM007", "NMEM014"]);
    assert_eq!(
        codes(&format!(
            "Source `{token}`.\n\n```rust\nlet owner = value;\n```"
        )),
        ["NMEM007"]
    );
}

#[test]
fn source_reference_requires_matching_substantive_fenced_code() {
    for body in [
        "源码 `src/cache.rs:42`。\n\n```rust\nlet owner = value;\n```",
        "[实现](file:///srv/project/src/cache.rs#L42-L48)\n\n~~~Rust\nlet owner = value;\n~~~",
        "| 引用 | 含义 |\n| --- | --- |\n| `cache.cc:10` | loader |\n\n```cpp\nauto value = load();\n```",
    ] {
        assert!(!codes(body).contains(&"NMEM014"), "{body}");
    }
    for body in [
        "源码 `src/cache.rs:42`。",
        "源码 [实现](file:///srv/project/src/cache.rs#L42)。",
        "源码 `src/cache.rs:42`。\n\n```\nlet owner = value;\n```",
        "源码 `src/cache.rs:42`。\n\n```text\nlet owner = value;\n```",
        "源码 `src/cache.rs:42`。\n\n```sql\nSELECT 1;\n```",
        "源码 `src/cache.rs:42`。\n\n```rust\n// comment only\n/* comment */\n```",
        "源码 `src/cache.rs:42`。\n\n```rust\n...\n```",
        "源码 `src/cache.rs:42`。\n\n## 无关补充\n\n```rust\nlet owner = value;\n```",
    ] {
        assert!(codes(body).contains(&"NMEM014"), "{body}");
    }
}

#[test]
fn literal_source_paths_inside_code_do_not_declare_citations() {
    for body in [
        "```json\n{\"path\":\"src/cache.rs:42\"}\n```",
        r#"记录 `{"path":"src/cache.rs:42"}` 是JSON值。"#,
        "引用 `README.md`、`data.csv`、`localhost:5432`。",
    ] {
        assert!(!codes(body).contains(&"NMEM014"), "{body}");
    }
}

#[test]
fn sql_analysis_requires_sql_in_its_own_section() {
    for body in [
        "SQL 问题是 filter 缺失。\n\n```sql\nSELECT id FROM events WHERE id=1;\n```",
        "## SQL 分析\n\n### Predicate\n\n~~~SQL\nSELECT id FROM events;\n~~~",
    ] {
        assert!(!codes(body).contains(&"NMEM015"), "{body}");
    }
    for body in [
        "SQL 问题是 filter 缺失。",
        "SQL 分析只有 `SELECT id FROM events`。",
        "SQL analysis: predicate is wrong.\n\n```text\nSELECT id FROM events;\n```",
        "SQL 分析。\n\n```sql\n-- comment\n/* note */\n```",
        "## SQL 分析\n\n检查predicate。\n\n## 无关补充\n\n```sql\nSELECT id FROM events;\n```",
    ] {
        assert!(codes(body).contains(&"NMEM015"), "{body}");
    }
}

#[test]
fn incidental_sql_mentions_do_not_require_analysis_snippets() {
    for body in [
        "系统支持 SQL。",
        "`sql_latency` 是指标名。",
        "```json\n{\"language\":\"SQL\"}\n```",
        "引用 [SQL文件](queries/query.sql)。",
    ] {
        assert!(!codes(body).contains(&"NMEM015"), "{body}");
    }
}

#[test]
fn format_violations_accumulate_with_precise_locations() {
    let body = "公式 r = m / d。\n\n源码 `src/cache.rs:42`。\n\nSQL 问题是过滤缺失。";
    let content = draft(body);
    let report = check_memory(&CheckRequest {
        content: &content,
        unit_type: UnitType::Fact,
        profiles: &[Profile::General],
        max_prose_chars: 320,
    });
    for code in ["NMEM013", "NMEM014", "NMEM015"] {
        let v = report
            .violations
            .iter()
            .find(|v| v.code == code)
            .expect(code);
        assert_eq!(v.section.as_deref(), Some("证据"));
        assert!(
            v.line
                .is_some_and(
                    |line| content.lines().nth(line - 1).unwrap().contains(match code {
                        "NMEM013" => "公式",
                        "NMEM014" => "cache.rs",
                        _ => "SQL",
                    })
                )
        );
    }
}

#[test]
fn cli_enforces_all_three_without_new_flags() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("draft.md");
    std::fs::write(
        &input,
        draft(
            "formula r =\nm / d.\n\n\
             | citation | subject | judgment |\n| --- | --- | --- |\n\
             | x.rs:1 | SQL | analysis: predicate is wrong |",
        ),
    )
    .unwrap();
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
    assert_eq!(output.status.code(), Some(2));
    let receipt: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(receipt["schema_version"], 1);
    assert_eq!(receipt["valid"], false);
    let mut violations = receipt["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["code"].as_str().unwrap())
        .collect::<Vec<_>>();
    violations.sort_unstable();
    assert_eq!(violations, ["NMEM013", "NMEM014", "NMEM015"]);

    std::fs::write(
        &input,
        draft(
            "formula $r = m / d$.\n\n\
             | citation | subject | judgment |\n| --- | --- | --- |\n\
             | x.rs:1 | SQL | analysis: predicate is wrong |\n\n\
             ```rust\nlet owner = value;\n```\n\n\
             ```sql\nSELECT id FROM events;\n```\n\n\
             P55/P56 are panels; version=11; log file /var/log/app.log.",
        ),
    )
    .unwrap();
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
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let receipt: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(receipt["schema_version"], 1);
    assert_eq!(receipt["valid"], true);
    assert_eq!(receipt["violations"], serde_json::json!([]));
}

#[test]
fn formatted_citations_and_literal_code_ranges_keep_ast_ownership() {
    assert!(codes("源码 src/**cache**.rs:42。").contains(&"NMEM014"));
    for body in [
        "## 关联\n\n    replaces only as quoted code\n",
        "## 关联\n\n~~~text\nreplaces only as quoted code\n~~~\n",
    ] {
        for content in [draft(body), draft(body).replace('\n', "\r\n")] {
            let report = check_memory(&CheckRequest {
                content: &content,
                unit_type: UnitType::Fact,
                profiles: &[Profile::General],
                max_prose_chars: 320,
            });
            assert!(report.valid, "{:?}", report.violations);
        }
    }
}
