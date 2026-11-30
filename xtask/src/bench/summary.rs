use std::collections::BTreeMap;

use crate::report::{ResultRow, SummaryRow};

use super::ratio;

pub(super) fn summarize(rows: &[ResultRow]) -> Vec<SummaryRow> {
    let mut groups: BTreeMap<(&str, &str), Vec<&ResultRow>> = BTreeMap::new();
    for row in rows {
        groups
            .entry((row.corpus.as_str(), row.tool.as_str()))
            .or_default()
            .push(row);
    }

    groups
        .into_iter()
        .filter_map(|((corpus, tool), rows)| summarize_group(corpus, tool, &rows))
        .collect()
}

fn summarize_group(corpus: &str, tool: &str, rows: &[&ResultRow]) -> Option<SummaryRow> {
    let worst = rows.iter().min_by(|left, right| {
        left.ratio
            .total_cmp(&right.ratio)
            .then_with(|| left.file.cmp(&right.file))
    })?;
    let input_bytes = rows.iter().map(|row| row.input_bytes).sum();
    let compressed_bytes = rows.iter().map(|row| row.compressed_bytes).sum();

    Some(SummaryRow {
        corpus: corpus.to_owned(),
        tool: tool.to_owned(),
        files: rows.len(),
        input_bytes,
        compressed_bytes,
        aggregate_ratio: ratio(input_bytes, compressed_bytes),
        geometric_mean: geometric_mean(rows.iter().map(|row| row.ratio)),
        worst_file: worst.file.clone(),
        worst_ratio: worst.ratio,
    })
}

fn geometric_mean(ratios: impl Iterator<Item = f64>) -> f64 {
    let mut count = 0u64;
    let mut sum = 0.0;
    for ratio in ratios {
        sum += ratio.ln();
        count += 1;
    }

    if count == 0 {
        1.0
    } else {
        (sum / count as f64).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(corpus: &str, file: &str, tool: &str, input: u64, compressed: u64) -> ResultRow {
        ResultRow {
            corpus: corpus.to_owned(),
            file: file.to_owned(),
            tool: tool.to_owned(),
            input_bytes: input,
            compressed_bytes: compressed,
            ratio: ratio(input, compressed),
            compress_mbps: 0.0,
            decompress_mbps: 0.0,
        }
    }

    #[test]
    fn aggregate_ratio_weights_large_files() {
        let rows = vec![
            row("c", "small", "t", 100, 50),
            row("c", "large", "t", 1000, 100),
        ];
        let summary = summarize(&rows).remove(0);
        assert!((summary.aggregate_ratio - 1100.0 / 150.0).abs() < 1e-9);
    }

    #[test]
    fn geometric_mean_treats_files_equally() {
        let rows = vec![row("c", "a", "t", 2, 1), row("c", "b", "t", 8, 1)];
        let summary = summarize(&rows).remove(0);
        assert!((summary.geometric_mean - 4.0).abs() < 1e-9);
    }

    #[test]
    fn worst_file_has_the_lowest_ratio() {
        let rows = vec![row("c", "a", "t", 4, 1), row("c", "b", "t", 2, 1)];
        let summary = summarize(&rows).remove(0);
        assert_eq!(summary.worst_file, "b");
        assert_eq!(summary.worst_ratio, 2.0);
    }

    #[test]
    fn worst_file_ties_break_by_name() {
        let rows = vec![row("c", "b", "t", 2, 1), row("c", "a", "t", 2, 1)];
        let summary = summarize(&rows).remove(0);
        assert_eq!(summary.worst_file, "a");
    }

    #[test]
    fn summaries_are_grouped_by_corpus_and_tool() {
        let rows = vec![
            row("b", "x", "zstd", 10, 5),
            row("a", "x", "pdh", 10, 5),
            row("a", "y", "pdh", 20, 5),
        ];
        let summaries = summarize(&rows);
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].corpus, "a");
        assert_eq!(summaries[0].files, 2);
        assert_eq!(summaries[1].corpus, "b");
    }

    #[test]
    fn empty_results_have_no_summaries() {
        assert!(summarize(&[]).is_empty());
    }

    #[test]
    fn geometric_mean_of_no_ratios_is_one() {
        assert_eq!(geometric_mean(std::iter::empty()), 1.0);
    }
}
