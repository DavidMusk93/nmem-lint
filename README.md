# nmem-lint

[![ci](https://github.com/DavidMusk93/nmem-lint/actions/workflows/ci.yml/badge.svg)](https://github.com/DavidMusk93/nmem-lint/actions/workflows/ci.yml)

`nmem-lint` validates an nmem Markdown draft before `memory_add`. It parses
Markdown into an AST, checks the durable-memory structure, and emits a
versioned JSON receipt. It does not call nmem or infer whether the claims are
true.

## Contract

```text
[Markdown draft + unit_type + profiles]
                   |
                   v
          [pulldown-cmark AST]
                   |
                   v
       [sections / tables / prose]
                   |
                   v
         [profile ASCII diagrams]
                   |
                   v
             [JSON receipt]
              |         |
          valid=true  valid=false
              |         |
          exit 0      exit 2
```

The base schema requires `一句话结论`, `证据`, and `后续动作`. All unit
types except `preference` and `fact` also require `背景与范围`, `不变量与边界`,
`替代方案`, `影响与风险`, `验证与复核`, and `剩余未知与演进条件`. Evidence
and every full-schema structured section use Markdown tables. Raw HTML is
rejected.

One or more profiles declare which mechanisms need diagrams:

| Profile | Required representation |
| --- | --- |
| `general` | No diagram-bearing mechanism. |
| `design` | Design or architecture diagram. |
| `attribution` | Attribution or failure-chain diagram. |
| `solution` | Solution or repair diagram. |
| `procedure` | Procedure or control-flow diagram. |

`decision` automatically adds `design`; `procedure` automatically adds
`procedure`. Diagram structure uses ASCII brackets and connectors. Chinese
labels are allowed; Unicode box-drawing and arrow glyphs are not. Semantic
section headings must match the selected profiles, so `general` cannot hide an
attribution, design, solution, or procedure section.

Each recognizable `text` diagram must keep box sides, closing borders and
consecutive vertical connectors in their display columns. `NMEM022` points to
the offending source line and section, even if another diagram in the same
section is valid.

The governing behavior is in
[`docs/designs/nmem-lint.md`](../../docs/designs/nmem-lint.md). Authoring and
write/readback procedure is in
[`docs/runbooks/nmem-knowledge-format.md`](../../docs/runbooks/nmem-knowledge-format.md).

## Run

The default gate also checks executable evidence and formula representation:

| Code | Contract |
| --- | --- |
| `NMEM013` | Recognizable formulas use rendered LaTeX `$...$` or `$$...$$`, not prose, inline code or a math code fence. |
| `NMEM014` | Executable-source citations have a substantive matching-language fence in the same level-two section. |
| `NMEM015` | SQL analysis has a substantive `sql` fence in its owning section; incidental mentions do not trigger it. |
| `NMEM016` | Every distinct executable-source citation has one repository/path/full-commit identity. |
| `NMEM017` | Declared key metrics and recognized quantitative metric claims have their own complete calculation-table rows. |

Languages are case-insensitive and common fence aliases are accepted.
Empty, comment-only and placeholder-only blocks do not count as excerpts.
Prose, tables, inline formatting and source links share the AST-based checks;
literal executable code is not reinterpreted as a formula.

These checks do not validate LaTeX/SQL syntax or establish evidence truth.
Formula recognition is a bounded heuristic. Authors still verify every quoted
source and explain the actual or proposed SQL. JSON schema version and CLI
arguments remain unchanged.

```bash
cargo run \
  --manifest-path src/nmem_lint/Cargo.toml \
  --offline \
  -- check \
  --input .tmp/nmem-draft.md \
  --unit-type learning \
  --profile attribution \
  --profile solution
```

Operational errors use exit `1`. A structurally invalid draft still produces
the JSON receipt and uses exit `2`.

## Source Identities

Bindings can appear anywhere in the same draft. Use canonical headers;
`snapshot` is optional. Each row is self-contained:

```markdown
| source | repository | path | commit | snapshot |
| --- | --- | --- | --- | --- |
| cache-source | github.com/acme/reader | src/cache.rs | 0123456789abcdef0123456789abcdef01234567 | file:///srv/snapshot/src/cache.rs |
```

`source`, `path`, and `snapshot` are explicit citation aliases. Repository
values identify a host and concrete repository namespace/name, not a naked
host or placeholder. Paths are concrete relative files without traversal.
Commits are exactly 40 or 64 ASCII hexadecimal characters. Short hashes,
branches, tags, `HEAD`, hashes elsewhere in prose, and fenced-code hashes do
not bind a citation.

HTTP(S) GitHub `/owner/repo/blob/<full-commit>/<path>` and GitLab
`/<namespace>/<repo>/-/blob/<full-commit>/<path>` links also carry identities.
Self-hosted GitLab hosts starting with `gitlab.` or `gitlab-` are recognized.
Identical bindings collapse; conflicting identities or aliases fail. A bare
basename can fall back only to one identity. Qualified paths cannot fall back
to a basename, and arbitrary snapshot-directory prefixes are never removed.
An explicit absolute snapshot path also matches its local `file:///` URI
spelling; this is syntactic normalization, not filesystem resolution.

Only registry-field cells in recognized binding tables are exempt from
`NMEM014`; extra columns, analysis tables, and prose still need excerpts.
Incomplete binding rows report `NMEM016`. This is a structural contract:
the validator does not access Git, files, or the network or prove source
equality. Source replay remains a separate gate.

Citation scanning uses the existing ASCII executable-extension vocabulary.
Each token has a constant extension fan-out and retains only its first valid
prefix per language, including pathological repeated-extension tokens.
Distinct files in separate tokens are all retained, including same-language
files. Lookup state is proportional to distinct citations and aliases;
diagnostics quote at most 160 bytes of a citation.

## Metric Calculations

Use a dedicated root-level `## 关键指标口径` section, or
`## Key Metric Calculations`, with nonempty rows and these nine columns:

```markdown
Key metric: metadata share.

## 关键指标口径

| metric | definition | unit/clock | numerator | denominator | aggregation | population/window | missing/dedup | boundary |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| metadata share | metadata wall divided by reader wall | percent; monotonic wall | metadata wall | reader wall | ratio of sums | all readers; same ten minutes | exclude missing; dedup request id | not CPU or critical path |
```

Optional result/status columns are allowed. Every declared row needs
substantive values in every required dimension. `unknown` or `N/A` must carry
a reason, such as `unknown: CPU was not collected`; do not invent CPU or
critical-path measurements. Headers alone, empty rows, unrelated metric rows,
and tables owned by another section never satisfy a declaration.

Explicit declarations accept `Key metric(s): name`, `Key metric is name`,
and `关键指标：/是/为 name`, including inline formatting, wrapping, lists,
quotes, and named table rows. Separate names with commas or `、`. Discovery
allows at most 16 names of at most 96 characters per logical block/table row;
exceeding that limit fails with an instruction to split the declaration.
Inline-code identifiers retain internal dots, such as `latency.p99`, and
must match the exact named row. Declared `p50 latency` and `p99 latency`
measurements remain separate identities and do not also require `latency`.
Named declaration cells are exactly `Key metric(s)` or `关键指标`; descriptive
policy rows such as `new key metric` are not declarations.

Quantitative discovery is lexical, not NLP. It recognizes metadata
share/ratio/percentage (including `元数据占比/比例`), latency, throughput, CPU,
reader wall, critical path, memory usage/RSS, QPS, error rate, cache hit rate,
and `写放大` (write amplification). Names and quantities/definitions must share a claim
clause within one AST block or table row. Generic algebra, incidental metric
names, preference/policy instructions, SQL/code literals, and JSON literals
do not trigger it. Explicit declarations are the reliable way to cover other
metric names. No arithmetic or domain-specific data-truth oracle is implied.
Numbers must form genuine value/unit expressions; panel `P10` and counter
`run_cpu_ms` cannot supply a CPU measurement. An action or policy phrase
appended to a factual observation does not suppress the observation.
Inside the calculation section, operand explanations use only exact
numerator/denominator names from complete rows, not unrelated row coverage.
Independent observations and explicit declarations, including declarations
inside calculation cells, still require their own named rows.

Leading reason-bearing `N/A` placeholders remain valid calculation values.
Bare variable fractions such as `ratio: n/a` or `ratio: n / a` still require
rendered LaTeX under `NMEM013`.

## Quality Gates

```bash
cargo fmt --manifest-path src/nmem_lint/Cargo.toml -- --check
CARGO_TARGET_DIR=.tmp/cargo-target/nmem-lint \
  cargo test --manifest-path src/nmem_lint/Cargo.toml --offline
CARGO_TARGET_DIR=.tmp/cargo-target/nmem-lint \
  cargo clippy \
  --manifest-path src/nmem_lint/Cargo.toml \
  --offline \
  --all-targets \
  -- -D warnings
```

## License

Released under the MIT License; see `LICENSE`.
