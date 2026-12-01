use clap::ValueEnum;
use serde::Serialize;

pub const REPORT_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_MAX_PROSE_CHARS: usize = 320;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum UnitType {
    Preference,
    Procedure,
    Learning,
    Decision,
    Fact,
    Context,
    Event,
    Plan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    General,
    Design,
    Attribution,
    Solution,
    Procedure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRequest<'a> {
    pub content: &'a str,
    pub unit_type: UnitType,
    pub profiles: &'a [Profile],
    pub max_prose_chars: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Violation {
    pub code: &'static str,
    pub message: String,
    pub line: Option<usize>,
    pub section: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocumentStats {
    pub headings: usize,
    pub tables: usize,
    pub paragraphs: usize,
    pub ascii_diagrams: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LintReport {
    pub schema_version: u32,
    pub valid: bool,
    pub unit_type: UnitType,
    pub profiles: Vec<Profile>,
    pub stats: DocumentStats,
    pub violations: Vec<Violation>,
}
