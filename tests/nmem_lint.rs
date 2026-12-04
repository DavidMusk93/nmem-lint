use std::process::Command;

use nmem_lint::{
    CheckRequest, DEFAULT_MAX_PROSE_CHARS, LintReport, Profile, UnitType, check_memory,
};

const VALID_ATTRIBUTION: &str = r#"# 6510 重启归因：日志闭环优先于缺失指标

## 一句话结论

6510 的重启归因必须从同机对照和日志状态迁移闭环，而不是从缺失指标推测。

## 背景与范围

| 字段 | 值 |
| --- | --- |
| target | `[2001:db8::54]:6510` |
| baseline | `[2001:db8::54]:7510` |

## 证据

| 证据 | 观察 | 结论 |
| --- | --- | --- |
| restart log | 进程重复重建 | 故障窗口可由日志绑定 |
| 同机对照 | 7510 稳定 | 排除机器级统一故障 |

## 归因图

```text
[6510 restart]
      |
      v
[metrics gap] -> [compare 7510]
                      |
                      v
                 [read logs]
                      |
                      v
                [causal chain]
```

## 不变量与边界

| 类型 | 内容 |
| --- | --- |
| invariant | 归因必须绑定日志状态迁移 |
| boundary | 无日志闭环时保持 hypothesis |

## 替代方案

| 方案 | 结论 |
| --- | --- |
| 仅依赖缺失指标 | 拒绝，无法解释重启状态迁移 |

## 影响与风险

| 影响面 | 约束 |
| --- | --- |
| 根因判断 | 无日志闭环时保持 hypothesis |

## 验证与复核

| 检查 | 结果 |
| --- | --- |
| ASCII 图 | 与日志状态迁移一致 |

## 剩余未知与演进条件

| 类型 | 内容 |
| --- | --- |
| unknown | 仍需绑定精确 restart 时间窗 |
| successor | 新日志推翻当前因果链时创建 successor |

## 后续动作

| 优先级 | 动作 |
| --- | --- |
| P0 | 保留日志时间窗和完整 IPv6 |
"#;

fn request<'a>(content: &'a str, unit_type: UnitType, profiles: &'a [Profile]) -> CheckRequest<'a> {
    CheckRequest {
        content,
        unit_type,
        profiles,
        max_prose_chars: DEFAULT_MAX_PROSE_CHARS,
    }
}

fn violation_codes(report: &LintReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn attribution_contract_accepts_structured_memory() {
    let report = check_memory(&request(
        VALID_ATTRIBUTION,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
    assert_eq!(report.stats.ascii_diagrams, 1);
    assert!(report.stats.tables >= 4);
    assert!(report.violations.is_empty());
}

#[test]
fn reports_missing_sections_tables_and_profile_diagram_together() {
    let report = check_memory(&request(
        "# 标题\n\n## 一句话结论\n\n只有结论。\n\n## 证据\n\n没有表格。\n",
        UnitType::Learning,
        &[Profile::Attribution],
    ));
    let codes = violation_codes(&report);

    assert!(!report.valid);
    assert!(codes.contains(&"NMEM002"), "{codes:?}");
    assert!(codes.contains(&"NMEM003"), "{codes:?}");
    assert!(codes.contains(&"NMEM004"), "{codes:?}");
}

#[test]
fn nested_headings_cannot_satisfy_top_level_sections() {
    let nested = VALID_ATTRIBUTION
        .lines()
        .map(|line| {
            if line.starts_with("## ") {
                format!("> {line}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let report = check_memory(&request(
        &nested,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM002"));
}

#[test]
fn requires_reuse_invariants_alternatives_and_successor_conditions() {
    let content = VALID_ATTRIBUTION
        .replace(
            "## 不变量与边界\n\n| 类型 | 内容 |\n| --- | --- |\n| invariant | 归因必须绑定日志状态迁移 |\n| boundary | 无日志闭环时保持 hypothesis |\n\n",
            "",
        )
        .replace(
            "## 替代方案\n\n| 方案 | 结论 |\n| --- | --- |\n| 仅依赖缺失指标 | 拒绝，无法解释重启状态迁移 |\n\n",
            "",
        )
        .replace(
            "## 剩余未知与演进条件\n\n| 类型 | 内容 |\n| --- | --- |\n| unknown | 仍需绑定精确 restart 时间窗 |\n| successor | 新日志推翻当前因果链时创建 successor |\n\n",
            "",
        );
    let report = check_memory(&request(
        &content,
        UnitType::Learning,
        &[Profile::Attribution],
    ));
    let missing_sections = report
        .violations
        .iter()
        .filter(|violation| violation.code == "NMEM002")
        .count();

    assert!(!report.valid);
    assert_eq!(missing_sections, 3, "{:#?}", report.violations);
}

#[test]
fn rejects_unicode_box_drawing_as_non_ascii_diagram() {
    let unicode = VALID_ATTRIBUTION.replace(
        "[6510 restart]\n      |\n      v",
        "┌────────────┐\n│  restart   │\n└────────────┘",
    );
    let report = check_memory(&request(
        &unicode,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM005"));
}

#[test]
fn rejects_unpaired_ascii_box_borders_as_nodes() {
    let malformed = VALID_ATTRIBUTION.replace(
        "[6510 restart]\n      |\n      v\n[metrics gap] -> [compare 7510]\n                      |\n                      v\n                 [read logs]\n                      |\n                      v\n                [causal chain]",
        "+-----+\n+-----+\n+-----+\n+-----+\n   |\n   v",
    );
    let report = check_memory(&request(
        &malformed,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM006"));
}

#[test]
fn rejects_ascii_boxes_with_mismatched_display_widths() {
    let malformed = VALID_ATTRIBUTION.replace(
        "[6510 restart]\n      |\n      v\n[metrics gap] -> [compare 7510]\n                      |\n                      v\n                 [read logs]\n                      |\n                      v\n                [causal chain]",
        "+-----+\n| 过宽节点 |\n+-----+\n   |\n   v\n+-----+\n| 另一个过宽节点 |\n+-----+",
    );
    let report = check_memory(&request(
        &malformed,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM022"));
}

#[test]
fn allows_complete_ascii_boxes_as_nodes() {
    let boxed = VALID_ATTRIBUTION.replace(
        "[6510 restart]\n      |\n      v\n[metrics gap] -> [compare 7510]\n                      |\n                      v\n                 [read logs]\n                      |\n                      v\n                [causal chain]",
        "+-----------+\n| 6510 重启 |\n+-----------+\n      |\n      v\n+----------+\n| 日志闭环 |\n+----------+",
    );
    let report = check_memory(&request(
        &boxed,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
    assert_eq!(report.stats.ascii_diagrams, 1);
}

#[test]
fn rejects_a_shifted_box_even_when_the_graph_has_two_good_boxes() {
    let aligned = "+------+\n| 开始 |\n+------+\n   |\n   v\n\
                   +------+\n| 中间 |\n+------+\n   |\n   v\n\
                   +------+\n| 结束 |\n+------+";
    // An otherwise valid diagram in the same section must not hide this one.
    let input = VALID_ATTRIBUTION.replace(
        "## 不变量与边界",
        &format!("```text\n{aligned}\n```\n\n## 不变量与边界"),
    );
    let check = |input| check_memory(&request(input, UnitType::Learning, &[Profile::Attribution]));
    assert!(check(&input).valid);

    let drifted = input.replace("| 中间 |", "| 中间|");
    let line = drifted.lines().position(|row| row == "| 中间|").unwrap() + 1;
    let report = check(&drifted);
    assert!(!report.valid);
    assert_eq!(report.stats.ascii_diagrams, 1);
    assert!(
        report.violations.iter().any(|violation| {
            violation.code == "NMEM022"
                && violation.section.as_deref() == Some("归因图")
                && violation.line == Some(line)
        }),
        "{:?}",
        report.violations
    );
}

#[test]
fn rejects_vertical_connectors_that_shift_between_rows() {
    let drifted = VALID_ATTRIBUTION.replacen("      v", "       v", 1);
    let report = check_memory(&request(
        &drifted,
        UnitType::Learning,
        &[Profile::Attribution],
    ));
    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM022"));
}

#[test]
fn allows_compact_graphs_with_multiple_nodes_and_edges_per_line() {
    let compact = VALID_ATTRIBUTION.replace(
        "[6510 restart]\n      |\n      v\n[metrics gap] -> [compare 7510]\n                      |\n                      v\n                 [read logs]\n                      |\n                      v\n                [causal chain]",
        "[start] -> [compare] -> [root cause]",
    );
    let report = check_memory(&request(
        &compact,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
}

#[test]
fn allows_chinese_labels_with_ascii_graph_connectors() {
    let chinese = VALID_ATTRIBUTION
        .replace("[6510 restart]", "[6510 重启]")
        .replace("[metrics gap]", "[指标缺口]")
        .replace("[compare 7510]", "[对照 7510]")
        .replace("[read logs]", "[读取日志]")
        .replace("[causal chain]", "[因果闭环]");
    let report = check_memory(&request(
        &chinese,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
    assert_eq!(report.stats.ascii_diagrams, 1);
}

#[test]
fn rejects_raw_html_that_bypasses_markdown_paragraphs() {
    let html = VALID_ATTRIBUTION.replace(
        "## 背景与范围",
        "<div>这是一段不属于结构化 Markdown 的长文本内容。</div>\n\n## 背景与范围",
    );
    let report = check_memory(&request(&html, UnitType::Learning, &[Profile::Attribution]));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM011"));
}

#[test]
fn ignores_non_text_code_blocks_after_a_valid_diagram() {
    let with_command = VALID_ATTRIBUTION.replace(
        "## 不变量与边界",
        "```bash\njournalctl --since '10 minutes ago'\n```\n\n## 不变量与边界",
    );
    let report = check_memory(&request(
        &with_command,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
}

#[test]
fn ignores_additional_plain_text_block_after_a_valid_diagram() {
    let with_note = VALID_ATTRIBUTION.replace(
        "## 不变量与边界",
        "```text\nThis block is supporting evidence, not a graph.\n```\n\n## 不变量与边界",
    );
    let report = check_memory(&request(
        &with_note,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
}

#[test]
fn rejects_connector_tokens_inside_node_labels() {
    let fake_edges = VALID_ATTRIBUTION.replace(
        "[6510 restart]\n      |\n      v\n[metrics gap] -> [compare 7510]\n                      |\n                      v\n                 [read logs]\n                      |\n                      v\n                [causal chain]",
        "[not -> an -> edge]\n[orphan]",
    );
    let report = check_memory(&request(
        &fake_edges,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM006"));
}

#[test]
fn wrong_diagram_fence_reports_nmem006_with_its_section() {
    let wrong_fence = VALID_ATTRIBUTION.replacen("```text", "```ascii", 1);
    let report = check_memory(&request(
        &wrong_fence,
        UnitType::Learning,
        &[Profile::Attribution],
    ));
    let violation = report
        .violations
        .iter()
        .find(|violation| violation.code == "NMEM006")
        .expect("fence violation");

    assert!(!report.valid);
    assert_eq!(violation.section.as_deref(), Some("归因图"));
    assert!(violation.line.is_some());
}

#[test]
fn rejects_prose_piles_above_the_configured_limit() {
    let long_paragraph = "因果说明".repeat(100);
    let content = VALID_ATTRIBUTION.replace(
        "6510 的重启归因必须从同机对照和日志状态迁移闭环，而不是从缺失指标推测。",
        &long_paragraph,
    );
    let report = check_memory(&request(
        &content,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM007"));
}

#[test]
fn rejects_general_combined_with_a_semantic_profile() {
    let report = check_memory(&request(
        VALID_ATTRIBUTION,
        UnitType::Learning,
        &[Profile::General, Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM012"));
}

#[test]
fn rejects_general_when_the_document_declares_a_semantic_section() {
    let report = check_memory(&request(
        VALID_ATTRIBUTION,
        UnitType::Learning,
        &[Profile::General],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM012"));
}

#[test]
fn rejects_general_when_any_section_contains_a_graph() {
    let hidden_graph = VALID_ATTRIBUTION.replace("## 归因图", "## 证据补充图");
    let report = check_memory(&request(
        &hidden_graph,
        UnitType::Learning,
        &[Profile::General],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM012"));
}

#[test]
fn each_semantic_profile_requires_its_own_diagram_section() {
    let report = check_memory(&request(
        VALID_ATTRIBUTION,
        UnitType::Learning,
        &[Profile::Attribution, Profile::Solution],
    ));
    let missing = report
        .violations
        .iter()
        .find(|violation| violation.code == "NMEM004")
        .expect("solution diagram violation");

    assert!(!report.valid);
    assert!(missing.message.contains("solution"));
}

#[test]
fn decision_memories_cannot_bypass_the_design_profile() {
    let report = check_memory(&request(
        VALID_ATTRIBUTION,
        UnitType::Decision,
        &[Profile::General],
    ));

    assert!(!report.valid);
    assert!(report.profiles.contains(&Profile::Design));
    assert!(violation_codes(&report).contains(&"NMEM004"));
}

#[test]
fn rejects_mixed_node_kinds_that_do_not_reach_either_minimum() {
    let mixed = VALID_ATTRIBUTION.replace(
        "[6510 restart]\n      |\n      v\n[metrics gap] -> [compare 7510]\n                      |\n                      v\n                 [read logs]\n                      |\n                      v\n                [causal chain]",
        "[one]\n  |\n  v\n+-----+\n| two |\n+-----+",
    );
    let report = check_memory(&request(
        &mixed,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM006"));
}

#[test]
fn rejects_english_template_headings_at_any_level() {
    let content = VALID_ATTRIBUTION.replace(
        "## 背景与范围",
        "### Context\n\n补充文字。\n\n## 背景与范围",
    );
    let report = check_memory(&request(
        &content,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM008"));
}

#[test]
fn cli_returns_json_and_exit_two_for_contract_violations() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = directory.path().join("draft.md");
    std::fs::write(&input, "# 不完整记忆\n").expect("write fixture");

    let output = Command::new(env!("CARGO_BIN_EXE_nmem-lint"))
        .args([
            "check",
            "--input",
            input.to_str().expect("utf-8 path"),
            "--unit-type",
            "learning",
            "--profile",
            "attribution",
        ])
        .output()
        .expect("run nmem-lint");

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("JSON lint report");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["valid"], false);
    assert!(
        report["violations"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    );
}

const SUCCESSOR_ID: &str = "54ee1aa5-2b9a-4625-80c3-62197fce9117";

fn successor_draft(relation_row: &str, action_rows: &str) -> String {
    VALID_ATTRIBUTION
        .replace(
            "## 后续动作",
            &format!("## 关联\n\n| 项 | id |\n| --- | --- |\n{relation_row}\n\n## 后续动作"),
        )
        .replace(
            "| P0 | 保留日志时间窗和完整 IPv6 |",
            &format!("| P0 | 保留日志时间窗和完整 IPv6 |\n{action_rows}"),
        )
}

#[test]
fn successor_relation_row_without_memory_id_reports_nmem020() {
    let report = check_memory(&request(
        &successor_draft(
            "| replaces | 前一条同主题记忆 |",
            "| P1 | nmem memories supersede OLD NEW |\n| P2 | nmem memories archive OLD |",
        ),
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(
        violation_codes(&report).contains(&"NMEM020"),
        "{:#?}",
        report.violations
    );
    assert!(!violation_codes(&report).contains(&"NMEM021"));
}

#[test]
fn successor_mention_without_relation_table_reports_nmem020() {
    let content = VALID_ATTRIBUTION.replace(
        "6510 的重启归因必须从同机对照和日志状态迁移闭环，而不是从缺失指标推测。",
        "本条 replaces 更早的推测版结论。",
    );
    let report = check_memory(&request(
        &content,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM020"));
}

#[test]
fn successor_without_supersede_step_reports_nmem021() {
    let report = check_memory(&request(
        &successor_draft(
            &format!("| replaces | {SUCCESSOR_ID} |"),
            "| P1 | nmem memories archive OLD |",
        ),
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(
        violation_codes(&report).contains(&"NMEM021"),
        "{:#?}",
        report.violations
    );
}

#[test]
fn successor_without_disposal_step_reports_nmem021() {
    let report = check_memory(&request(
        &successor_draft(
            &format!("| replaces | {SUCCESSOR_ID} |"),
            "| P1 | nmem memories supersede OLD NEW |",
        ),
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(!report.valid);
    assert!(violation_codes(&report).contains(&"NMEM021"));
}

#[test]
fn complete_successor_chain_passes() {
    let report = check_memory(&request(
        &successor_draft(
            &format!("| replaces | {SUCCESSOR_ID} |"),
            "| P1 | nmem memories supersede OLD NEW |\n| P2 | nmem memories archive OLD |",
        ),
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
}

#[test]
fn non_successor_drafts_stay_unaffected() {
    let report = check_memory(&request(
        VALID_ATTRIBUTION,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
}

#[test]
fn quoted_relation_words_in_evidence_tables_do_not_trigger_successor_rules() {
    let content = VALID_ATTRIBUTION.replace(
        "| 同机对照 | 7510 稳定 | 排除机器级统一故障 |",
        "| 同机对照 | 7510 稳定 | 排除机器级统一故障 |\n| 演进链 | `a -> supersedes -> b` | 历史输出引用 |\n| 补充说明 | 旧方案被新设计取代 | 非声明语境 |",
    );
    let report = check_memory(&request(
        &content,
        UnitType::Learning,
        &[Profile::Attribution],
    ));

    assert!(report.valid, "{:#?}", report.violations);
}

#[test]
fn cli_usage_errors_exit_one_without_a_lint_receipt() {
    let output = Command::new(env!("CARGO_BIN_EXE_nmem-lint"))
        .args([
            "check",
            "--input",
            "unused.md",
            "--unit-type",
            "learning",
            "--profile",
            "not-a-profile",
        ])
        .output()
        .expect("run nmem-lint");

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}
