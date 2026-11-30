use std::fmt;

use serde::Serialize;

use crate::format::format_bytes;

#[derive(Debug, Serialize)]
pub struct SummaryRow {
    pub corpus: String,
    pub tool: String,
    pub files: usize,
    pub input_bytes: u64,
    pub compressed_bytes: u64,
    pub aggregate_ratio: f64,
    pub geometric_mean: f64,
    pub worst_file: String,
    pub worst_ratio: f64,
}

pub(super) fn write(summaries: &[SummaryRow], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if summaries.is_empty() {
        return Ok(());
    }

    writeln!(f, "## Corpus summary")?;
    writeln!(f)?;
    writeln!(
        f,
        "| Corpus | Tool | Files | Input | Compressed | Aggregate ratio | Geometric mean | Worst file | Worst ratio |"
    )?;
    writeln!(
        f,
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |"
    )?;
    for row in summaries {
        writeln!(
            f,
            "| {} | {} | {} | {} | {} | {:.2} | {:.2} | {} | {:.2} |",
            row.corpus,
            row.tool,
            row.files,
            format_bytes(row.input_bytes),
            format_bytes(row.compressed_bytes),
            row.aggregate_ratio,
            row.geometric_mean,
            row.worst_file,
            row.worst_ratio
        )?;
    }
    writeln!(f)
}
