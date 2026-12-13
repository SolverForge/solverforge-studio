//! Fuzzy search, ported from the Workbench plugin's `fuzzyMatch` and
//! `searchItems` (desktop/plugin.js at the pinned engine commit) so the
//! palette finds things exactly as Workbench does: every term must match,
//! matched letters are reported for highlighting, and an empty query keeps
//! the catalog's order.

use serde_json::{Value, json};

fn word_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, '-' | '_' | '/' | '·' | ':' | '(' | ',')
}

/// One term's match in one text: its score and the matched character
/// positions.
#[derive(Debug, PartialEq)]
pub struct Match {
    pub score: f64,
    pub hits: Vec<usize>,
}

/// A substring always matches. Otherwise the letters appear in order, the
/// first at a word start, and each later one either inside the word of the
/// one before it or at the start of a later word: "rst btwn" finds "Rest
/// between shifts", while letters scattered across word middles never match.
pub fn fuzzy_match(needle: &str, hay: &str) -> Option<Match> {
    let lower = |s: &str| -> Vec<char> {
        s.chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect()
    };
    let (q, t) = (lower(needle), lower(hay));
    if q.is_empty() {
        return Some(Match {
            score: 0.0,
            hits: Vec::new(),
        });
    }
    let starts: Vec<bool> = (0..t.len())
        .map(|j| j == 0 || word_separator(t[j - 1]))
        .collect();
    if let Some(at) = (0..t.len()).find(|&j| t[j..].starts_with(&q)) {
        let bonus = if starts[at] { 40.0 } else { 0.0 };
        return Some(Match {
            score: 100.0 + q.len() as f64 * 4.0 + bonus - at as f64 * 0.1,
            hits: (at..at + q.len()).collect(),
        });
    }
    // best[i][j]: the best score with q[i] at t[j]; from[i][j]: where q[i-1] sat.
    let none = f64::NEG_INFINITY;
    let mut best = vec![vec![none; t.len()]; q.len()];
    let mut from = vec![vec![usize::MAX; t.len()]; q.len()];
    for j in 0..t.len() {
        if t[j] == q[0] && starts[j] {
            best[0][j] = if j == 0 { 12.0 } else { 10.0 };
        }
    }
    for i in 1..q.len() {
        // The best place for q[i-1] anywhere before j, and earlier in j's word.
        let (mut lead, mut lead_at) = (none, usize::MAX);
        let (mut word, mut word_at) = (none, usize::MAX);
        for j in 0..t.len() {
            if starts[j] {
                (word, word_at) = (none, usize::MAX);
            }
            if t[j] == q[i] && !word_separator(t[j]) {
                let options = [
                    (
                        if j > 0 {
                            best[i - 1][j - 1] + 8.0
                        } else {
                            none
                        },
                        j.wrapping_sub(1),
                    ),
                    (if starts[j] { lead + 6.0 } else { none }, lead_at),
                    (word + 3.0, word_at),
                ];
                for (score, at) in options {
                    if score > best[i][j] {
                        best[i][j] = score;
                        from[i][j] = at;
                    }
                }
            }
            if best[i - 1][j] > lead {
                (lead, lead_at) = (best[i - 1][j], j);
            }
            if best[i - 1][j] > word {
                (word, word_at) = (best[i - 1][j], j);
            }
        }
    }
    let last = &best[q.len() - 1];
    let end =
        (0..t.len())
            .filter(|&j| last[j] > none)
            .fold(None, |end: Option<usize>, j| match end {
                Some(e) if last[e] >= last[j] => Some(e),
                _ => Some(j),
            })?;
    let mut hits = vec![0; q.len()];
    let mut j = end;
    for i in (0..q.len()).rev() {
        hits[i] = j;
        j = from[i][j];
    }
    Some(Match {
        score: last[end],
        hits,
    })
}

/// Ranks `items` (JSON objects) for `query`. Every whitespace-separated term
/// must match one of `fields` (key, weight); the first field is the one
/// highlighted. An empty query keeps the input order; otherwise the best
/// come first. Each result is `{item, score, hits}`.
pub fn search(items: &[Value], query: &str, fields: &[(&str, f64)]) -> Vec<Value> {
    let terms: Vec<&str> = query.split_whitespace().collect();
    if terms.is_empty() {
        return items
            .iter()
            .map(|item| json!({"item": item, "score": 0, "hits": []}))
            .collect();
    }
    let main = fields[0].0;
    let mut found: Vec<(f64, Value)> = Vec::new();
    'items: for item in items {
        let mut total = 0.0;
        let mut hits: Vec<usize> = Vec::new();
        // The last main-field position the term before matched: terms read
        // in order score higher.
        let mut previous: Option<usize> = None;
        for term in &terms {
            let mut best: Option<(f64, &str, Vec<usize>)> = None;
            for &(field, weight) in fields {
                let text = item[field].as_str().unwrap_or_default();
                if let Some(m) = fuzzy_match(term, text) {
                    let score = m.score * weight;
                    if best.as_ref().is_none_or(|(b, _, _)| score > *b) {
                        best = Some((score, field, m.hits));
                    }
                }
            }
            let Some((score, field, term_hits)) = best else {
                continue 'items;
            };
            total += score;
            if field == main {
                if previous.is_some_and(|p| term_hits[0] > p) {
                    total += 8.0;
                }
                previous = term_hits.last().copied();
                hits.extend(term_hits);
            }
        }
        hits.sort_unstable();
        hits.dedup();
        found.push((total, json!({"item": item, "score": total, "hits": hits})));
    }
    // Stable, as JavaScript's sort is: equal scores keep catalog order.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|(_, v)| v).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The Workbench plugin's own search tests, against the employee
    // scheduling model's real catalog (tests/desktop/search.test.mjs).
    const FIELDS: &[(&str, f64)] = &[
        ("name", 1.0),
        ("group", 0.6),
        ("level", 0.6),
        ("description", 0.4),
    ];

    fn catalog() -> Vec<Value> {
        let text = include_str!("../tests/fixtures/ess-catalog.json");
        serde_json::from_str(text).unwrap()
    }

    fn names(query: &str) -> Vec<String> {
        search(&catalog(), query, FIELDS)
            .iter()
            .map(|r| r["item"]["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn an_empty_query_keeps_every_constraint_in_catalog_order() {
        let order: Vec<String> = catalog()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(order.len(), 127);
        assert_eq!(names(""), order);
        assert_eq!(names("   "), order);
    }

    #[test]
    fn a_word_finds_its_constraint_and_nothing_that_merely_shares_letters() {
        assert_eq!(names("overlap"), ["Overlapping shifts"]);
        assert!(names("night").is_empty());
        assert!(names("zzzq").is_empty());
    }

    #[test]
    fn abbreviations_find_the_constraint_they_shorten_best_first() {
        assert_eq!(
            names("rst btwn")[..2],
            [
                "Rest between shifts outside required range",
                "Rest between shifts outside preferred range"
            ]
        );
        assert_eq!(
            names("shft cnt")[0],
            "Shift count per period outside required range"
        );
        assert_eq!(
            names("consec days off")[..2],
            [
                "Consecutive days off per period below required minimum",
                "Consecutive days off per period below preferred minimum"
            ]
        );
    }

    #[test]
    fn every_term_must_match_by_group_by_level_or_by_name() {
        let travel = search(&catalog(), "hard travel", FIELDS);
        assert!(!travel.is_empty());
        assert!(
            travel
                .iter()
                .all(|r| r["item"]["level"] == "hard"
                    && r["item"]["group"] == "Travel and locations")
        );
        assert_eq!(
            names("fair")[..2],
            ["Uneven shift counts", "Uneven time worked"]
        );
        assert!(names("weekend preferred").iter().all(|n| {
            let n = n.to_lowercase();
            n.contains("weekend") && n.contains("preferred")
        }));
    }

    #[test]
    fn matches_in_the_name_are_highlighted_at_the_letters_that_matched() {
        let picked = |r: &Value| -> String {
            let name: Vec<char> = r["item"]["name"].as_str().unwrap().chars().collect();
            r["hits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| name[h.as_u64().unwrap() as usize])
                .collect()
        };
        assert_eq!(
            search(&catalog(), "overlap", FIELDS)[0]["hits"],
            json!([0, 1, 2, 3, 4, 5, 6])
        );
        assert_eq!(
            picked(&search(&catalog(), "rst btwn", FIELDS)[0]),
            "Rstbtwn"
        );
        let cdo = fuzzy_match("cdo", "Consecutive days off").unwrap();
        let text: Vec<char> = "Consecutive days off".chars().collect();
        assert_eq!(cdo.hits.iter().map(|&h| text[h]).collect::<String>(), "Cdo");
        assert_eq!(fuzzy_match("ab", "xaxb"), None);
    }

    /// Upstream's assignments-filter cases (test_views.py): every term
    /// must match, so a board filter agrees with the desktop search.
    #[test]
    fn the_assignments_filter_matches_like_the_desktop_search() {
        let matches = |query: &str, hay: &str| {
            !search(&[json!({ "name": hay })], query, &[("name", 1.0)]).is_empty()
        };
        let cases = [
            ("rst btwn", "Rest between shifts", true),
            ("cdo", "Consecutive days off", true),
            ("fair", "Rest between shifts", false),
            ("elc jb", "electrical job 4", true),
            ("ecl", "electrical", true),
            ("ti", "Rest between", false),
            ("xyz", "electrical job", false),
        ];
        for (query, hay, want) in cases {
            assert_eq!(matches(query, hay), want, "{query:?} in {hay:?}");
        }
    }
}
