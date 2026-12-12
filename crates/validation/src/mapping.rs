//! The decision mapping table for the dispatch case:
//! business ID → source variable(s) → row → entity → rule (PLAN §6).
//! A name match is not a mapping; each entry names the locations it was
//! read from.

use studio_project::{MappingEntry, SourceSpan};

/// Mapping for `docs/studio/case/load.lp` and the contract behind it.
pub fn dispatch_mapping() -> Vec<MappingEntry> {
    vec![
        MappingEntry {
            business_id: "C-100".into(),
            source_variables: vec!["a2".into(), "a3".into()],
            domain_assignment: Some("binary: a2 + a3 = 1 (dispatch100)".into()),
            entity: Some("crate C-100 → vehicle".into()),
            evaluator_rule: Some("count crates per van, compare to capacity".into()),
            spans: vec![
                SourceSpan {
                    file: "docs/studio/case/load.lp".into(),
                    line_start: 2,
                    line_end: 2,
                    col_start: None,
                    col_end: None,
                },
                SourceSpan {
                    file: "docs/studio/case/load.lp".into(),
                    line_start: 4,
                    line_end: 4,
                    col_start: None,
                    col_end: None,
                },
            ],
        },
        MappingEntry {
            business_id: "C-101".into(),
            source_variables: vec!["b2".into(), "b3".into()],
            domain_assignment: Some("binary: b2 + b3 = 1 (dispatch101)".into()),
            entity: Some("crate C-101 → vehicle".into()),
            evaluator_rule: Some("count crates per van, compare to capacity".into()),
            spans: vec![
                SourceSpan {
                    file: "docs/studio/case/load.lp".into(),
                    line_start: 2,
                    line_end: 2,
                    col_start: None,
                    col_end: None,
                },
                SourceSpan {
                    file: "docs/studio/case/load.lp".into(),
                    line_start: 5,
                    line_end: 5,
                    col_start: None,
                    col_end: None,
                },
            ],
        },
        MappingEntry {
            business_id: "Van 2 capacity".into(),
            source_variables: vec!["van2".into()],
            domain_assignment: Some("row: a2 + b2 <= 2".into()),
            entity: Some("vehicle van-2".into()),
            evaluator_rule: Some("start load 98 + assigned crates <= 100".into()),
            spans: vec![SourceSpan {
                file: "docs/studio/case/load.lp".into(),
                line_start: 6,
                line_end: 6,
                col_start: None,
                col_end: None,
            }],
        },
        MappingEntry {
            business_id: "Van 3 capacity".into(),
            source_variables: vec!["van3".into()],
            domain_assignment: Some("row: a3 + b3 <= 1".into()),
            entity: Some("vehicle van-3".into()),
            evaluator_rule: Some("start load 99 + assigned crates <= 100".into()),
            spans: vec![SourceSpan {
                file: "docs/studio/case/load.lp".into(),
                line_start: 7,
                line_end: 7,
                col_start: None,
                col_end: None,
            }],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_decision_and_row_is_mapped() {
        let mapping = dispatch_mapping();
        let ids: Vec<&str> = mapping.iter().map(|m| m.business_id.as_str()).collect();
        assert_eq!(ids, ["C-100", "C-101", "Van 2 capacity", "Van 3 capacity"]);
        assert!(mapping.iter().all(|m| !m.spans.is_empty()));
        // The objective and both dispatch rows appear in the spans.
        let lines: Vec<u32> = mapping
            .iter()
            .flat_map(|m| m.spans.iter().map(|s| s.line_start))
            .collect();
        assert!(lines.contains(&2) && lines.contains(&4) && lines.contains(&7));
    }
}
