mod diagram;
mod evidence;
mod markdown;
mod metric_contract;
mod model;
mod rules;
mod source_binding;

pub use model::{
    CheckRequest, DEFAULT_MAX_PROSE_CHARS, DocumentStats, LintReport, Profile,
    REPORT_SCHEMA_VERSION, UnitType, Violation,
};

pub use rules::check_memory;
