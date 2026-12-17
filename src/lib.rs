//! OIWER DP alignment core.
//!
//! Implements the compute half of `oiwer`: phrase-reference expansion, the
//! lattice-aware edit-distance DP and backtrace, and the span-merge
//! post-processing. Normalization is handled in Python.
//!
//! The Python side passes an already-normalized `hypothesis` (a list of words)
//! and `standardized_reference_lists` (a list of variation lists), and receives
//! everything `oiwer()` computes except `standardized_reference_lists` itself,
//! which the Python wrapper appends unchanged.
//!
//! Backtrace tie-breaking is substitution/match > insertion > deletion, the DP
//! selects the first minimal variation, and empty variation slots use the `INF`
//! sentinel.
//!
//! Phrase slots (a slot with any multi-word variation) are expanded to one
//! variation before the DP, chosen by a whole-sentence word-overlap heuristic.
//! That choice can miss the variation an optimal alignment would use, so
//! `optimal_alignment` computes the exact lattice edit distance; when the
//! heuristic falls short of it, the optimal path's variations are forced and
//! the alignment is rerun. Where the heuristic is already optimal the output
//! is unchanged.

use pyo3::prelude::*;

const INF: i64 = i64::MAX;

/// One backtrace cell: which moves are optimal + the winning variation index.
#[derive(Clone, Copy)]
struct Cell {
    del: bool,
    sub: bool,
    ins: bool,
    var_id: i64,
}

impl Default for Cell {
    fn default() -> Self {
        // Zero-initialized defaults for the backtrace matrix.
        Cell {
            del: false,
            sub: false,
            ins: false,
            var_id: 0,
        }
    }
}

/// Metadata triple `[ref_list_index, variation_index, word_index]`, or `None`
/// for insertion / ignored slots. Returned to Python as a list or `None`.
type Meta = Option<[i64; 3]>;

const SPACE: &str = " ";

fn is_sid(op: &str) -> bool {
    op == "s" || op == "i" || op == "d"
}

#[allow(clippy::type_complexity)]
struct CoreResult {
    score: f64,
    final_h: Vec<String>,
    final_r: Vec<String>,
    final_ops: Vec<String>,
    counts: (usize, usize, usize),
    total_reference_words: usize,
    final_metadata: Vec<Meta>,
}

fn is_phrase_slot(ref_variations: &[String]) -> bool {
    ref_variations
        .iter()
        .any(|v| v.split_whitespace().count() > 1)
}

/// Exact lattice edit distance. Every variation of a phrase slot is its own
/// path of words; single-word slots keep their per-cell choice. Returns the
/// minimal number of errors and, for each phrase slot, the variation used on
/// an optimal path (-1 for non-phrase slots). Ties prefer the first-listed
/// variation and, in the backtrace, substitution/match > insertion > deletion.
fn optimal_alignment(hypothesis: &[String], refs: &[Vec<String>]) -> (i64, Vec<i64>) {
    let m = hypothesis.len();
    let step = |prev: &[i64], word_options: &[&str]| -> Vec<i64> {
        let mut row = vec![0i64; m + 1];
        row[0] = prev[0] + 1;
        for j in 1..=m {
            let hit = word_options.iter().any(|w| *w == hypothesis[j - 1].as_str());
            let sub = prev[j - 1] + if hit { 0 } else { 1 };
            row[j] = sub.min(prev[j] + 1).min(row[j - 1] + 1);
        }
        row
    };

    // rows[s][v] = DP rows of variation v of slot s, entry row first.
    let mut rows: Vec<Vec<Vec<Vec<i64>>>> = Vec::with_capacity(refs.len());
    let mut entry: Vec<i64> = (0..=m as i64).collect();
    for variations in refs {
        let mut per_var: Vec<Vec<Vec<i64>>> = Vec::new();
        if is_phrase_slot(variations) {
            for var in variations {
                let mut chain = vec![entry.clone()];
                for w in var.split_whitespace() {
                    let next = step(chain.last().unwrap(), &[w]);
                    chain.push(next);
                }
                per_var.push(chain);
            }
        } else {
            let opts: Vec<&str> = variations.iter().map(|s| s.as_str()).collect();
            let next = step(&entry, &opts);
            per_var.push(vec![entry.clone(), next]);
        }
        let mut exit = vec![INF; m + 1];
        for chain in &per_var {
            let last = chain.last().unwrap();
            for j in 0..=m {
                exit[j] = exit[j].min(last[j]);
            }
        }
        rows.push(per_var);
        entry = exit;
    }
    let best = entry[m];

    // Backtrace: recover the variation of each phrase slot on an optimal path.
    let mut choice = vec![-1i64; refs.len()];
    let mut j = m;
    for s in (0..refs.len()).rev() {
        let per_var = &rows[s];
        let target = per_var.iter().map(|c| c.last().unwrap()[j]).min().unwrap();
        let v = per_var.iter().position(|c| c.last().unwrap()[j] == target).unwrap();
        if is_phrase_slot(&refs[s]) {
            choice[s] = v as i64;
        }
        let chain = &per_var[v];
        let words: Vec<Vec<&str>> = if is_phrase_slot(&refs[s]) {
            refs[s][v].split_whitespace().map(|w| vec![w]).collect()
        } else {
            vec![refs[s].iter().map(|x| x.as_str()).collect()]
        };
        let mut k = chain.len() - 1;
        while k > 0 {
            let (cur, prev) = (&chain[k], &chain[k - 1]);
            let opts = &words[k - 1];
            if j > 0 {
                let hit = opts.iter().any(|w| *w == hypothesis[j - 1].as_str());
                if cur[j] == prev[j - 1] + if hit { 0 } else { 1 } {
                    j -= 1;
                    k -= 1;
                    continue;
                }
                if cur[j] == cur[j - 1] + 1 {
                    j -= 1;
                    continue;
                }
            }
            k -= 1; // deletion: cur[j] == prev[j] + 1
        }
        // Insertions before this slot are absorbed by the previous slot's rows
        // (entry rows are already closed under insertion).
    }
    (best, choice)
}

fn oiwer_core(hypothesis: Vec<String>, standardized_reference_lists: Vec<Vec<String>>) -> CoreResult {
    // The heuristic expansion (unchanged from 0.1.4) is kept and returned
    // whenever it already reaches the optimal error count, so its output is
    // bit-identical there. Otherwise the phrase variations of an optimal path
    // are forced and the same alignment code is rerun.
    let heuristic = oiwer_core_with(&hypothesis, &standardized_reference_lists, None);
    let (h_i, h_d, h_s) = heuristic.counts;
    let (best, choice) = optimal_alignment(&hypothesis, &standardized_reference_lists);
    if ((h_i + h_d + h_s) as i64) <= best {
        return heuristic;
    }
    oiwer_core_with(&hypothesis, &standardized_reference_lists, Some(&choice))
}

fn oiwer_core_with(
    hypothesis: &[String],
    standardized_reference_lists: &[Vec<String>],
    forced: Option<&[i64]>,
) -> CoreResult {
    // ------------------------------------------------------------------
    // 1. Expand phrase references to word level.
    // ------------------------------------------------------------------
    let mut expanded_reference_list: Vec<Vec<String>> = Vec::new();
    let mut expanded_reference_map: Vec<[i64; 3]> = Vec::new();

    for (ref_list_index, ref_variations) in standardized_reference_lists.iter().enumerate() {
        let is_phrase = is_phrase_slot(ref_variations);

        if is_phrase {
            let mut best_var: &str = "";
            let mut best_score: i64 = -1;
            let mut best_var_idx: i64 = -1;

            if let Some(f) = forced {
                best_var_idx = f[ref_list_index];
                best_var = ref_variations[best_var_idx as usize].as_str();
            } else {
                for (var_idx, var) in ref_variations.iter().enumerate() {
                    let var_words: Vec<&str> = var.split_whitespace().collect();
                    // score = number of hypothesis word-positions whose word is in var_words
                    let mut score: i64 = 0;
                    for hw in hypothesis {
                        if var_words.iter().any(|w| *w == hw.as_str()) {
                            score += 1;
                        }
                    }
                    if score > best_score {
                        best_score = score;
                        best_var = var.as_str();
                        best_var_idx = var_idx as i64;
                    }
                }
            }

            for (word_idx, word) in best_var.split_whitespace().enumerate() {
                expanded_reference_list.push(vec![word.to_string()]);
                expanded_reference_map.push([ref_list_index as i64, best_var_idx, word_idx as i64]);
            }
        } else {
            expanded_reference_list.push(ref_variations.clone());
            expanded_reference_map.push([ref_list_index as i64, -1, 0]);
        }
    }

    let reference_lists = &expanded_reference_list;
    let total_reference_words = reference_lists.len();

    let n = reference_lists.len() + 1; // rows (reference)
    let m = hypothesis.len() + 1; // columns (hypothesis)

    // ------------------------------------------------------------------
    // 2. DP cost matrix D and backtrace matrix B.
    // ------------------------------------------------------------------
    let idx = |i: usize, j: usize| i * m + j;

    let mut d = vec![0i64; n * m];
    // D[i,0] = i ; D[0,j] = j
    for i in 1..n {
        d[idx(i, 0)] = d[idx(i - 1, 0)] + 1;
    }
    for j in 0..m {
        d[idx(0, j)] = j as i64;
    }

    let mut b = vec![Cell::default(); n * m];
    // B[1:,0] = (del=1, sub=0, ins=0, var=-1)
    for i in 1..n {
        b[idx(i, 0)] = Cell {
            del: true,
            sub: false,
            ins: false,
            var_id: -1,
        };
    }
    // B[0,1:] = (del=0, sub=0, ins=1, var=-1)
    for j in 1..m {
        b[idx(0, j)] = Cell {
            del: false,
            sub: false,
            ins: true,
            var_id: -1,
        };
    }

    for i in 1..n {
        let ref_variations = &reference_lists[i - 1];
        for j in 1..m {
            let mut substitution: i64 = INF;
            let mut best_variation_idx: i64 = -1;

            for (var_idx, variation) in ref_variations.iter().enumerate() {
                let cost = if variation == &hypothesis[j - 1] {
                    d[idx(i - 1, j - 1)]
                } else {
                    d[idx(i - 1, j - 1)] + 1
                };
                if cost < substitution {
                    substitution = cost;
                    best_variation_idx = var_idx as i64;
                }
            }

            let deletion = d[idx(i - 1, j)] + 1;
            let insertion = d[idx(i, j - 1)] + 1;
            let min_cost = deletion.min(insertion).min(substitution);
            d[idx(i, j)] = min_cost;

            b[idx(i, j)] = Cell {
                del: deletion == min_cost,
                sub: substitution == min_cost,
                ins: insertion == min_cost,
                var_id: best_variation_idx,
            };
        }
    }

    // ------------------------------------------------------------------
    // 3. Backtrace (priority: substitution/match > insertion > deletion).
    // ------------------------------------------------------------------
    let mut aligned_r: Vec<String> = Vec::new();
    let mut aligned_h: Vec<String> = Vec::new();
    let mut operations: Vec<String> = Vec::new();
    let mut meta: Vec<Meta> = Vec::new();

    let mut i = reference_lists.len();
    let mut j = hypothesis.len();

    while i > 0 || j > 0 {
        let cell = b[idx(i, j)];
        if i > 0 && j > 0 && cell.sub {
            // Substitution or match
            debug_assert!(cell.var_id > -1, "substitution with var_id == -1");
            let ref_word = reference_lists[i - 1][cell.var_id as usize].clone();
            let hyp_word = hypothesis[j - 1].clone();
            let op = if ref_word == hyp_word { "c" } else { "s" };
            aligned_r.push(ref_word);
            aligned_h.push(hyp_word);
            operations.push(op.to_string());

            let mut ref_map = expanded_reference_map[i - 1];
            if ref_map[1] == -1 {
                ref_map[1] = cell.var_id;
            }
            meta.push(Some(ref_map));
            i -= 1;
            j -= 1;
        } else if j > 0 && cell.ins {
            // Insertion
            aligned_r.push(SPACE.to_string());
            aligned_h.push(hypothesis[j - 1].clone());
            operations.push("i".to_string());
            meta.push(None);
            j -= 1;
        } else if i > 0 && cell.del {
            // Deletion
            let deleted_word = reference_lists[i - 1][0].clone();
            aligned_r.push(deleted_word);
            aligned_h.push(SPACE.to_string());
            operations.push("d".to_string());

            let mut ref_map = expanded_reference_map[i - 1];
            if ref_map[1] == -1 {
                ref_map[1] = 0;
            }
            meta.push(Some(ref_map));
            i -= 1;
        } else {
            // Unreachable for a well-formed B matrix; guards against infinite loop.
            break;
        }
    }

    aligned_r.reverse();
    aligned_h.reverse();
    operations.reverse();
    meta.reverse();

    let original_operations = operations.clone();

    // ------------------------------------------------------------------
    // 4. Span-merge: collapse an s/i/d run into 'c' when the joined
    //    hypothesis span exactly matches a whole reference variation.
    // ------------------------------------------------------------------
    let op_len = operations.len();
    let mut i = 0usize;
    while i < op_len {
        if is_sid(&operations[i]) {
            let start = i;
            let mut end = i + 1;
            while end < op_len && is_sid(&operations[end]) {
                end += 1;
            }

            let hyp_span_str = (start..end)
                .filter(|&k| aligned_h[k] != SPACE)
                .map(|k| aligned_h[k].as_str())
                .collect::<Vec<_>>()
                .join(" ");

            let mut involved: Vec<i64> = Vec::new();
            for k in start..end {
                if let Some(mp) = meta[k] {
                    if !involved.contains(&mp[0]) {
                        involved.push(mp[0]);
                    }
                }
            }

            if involved.len() == 1 {
                let target_ref_idx = involved[0];
                let candidate_variations = &standardized_reference_lists[target_ref_idx as usize];

                let mut match_found = false;
                let mut best_var_idx: i64 = -1;
                for (v_idx, var_txt) in candidate_variations.iter().enumerate() {
                    if var_txt == &hyp_span_str {
                        match_found = true;
                        best_var_idx = v_idx as i64;
                        break;
                    }
                }

                if match_found {
                    let outside_match_exists = (0..original_operations.len()).any(|k| {
                        !(start <= k && k < end)
                            && original_operations[k] == "c"
                            && meta[k].map(|mp| mp[0] == target_ref_idx).unwrap_or(false)
                    });

                    if !outside_match_exists {
                        let mut w: i64 = 0;
                        for k in start..end {
                            if aligned_h[k] != SPACE {
                                aligned_r[k] = aligned_h[k].clone();
                                operations[k] = "c".to_string();
                                meta[k] = Some([target_ref_idx, best_var_idx, w]);
                                w += 1;
                            } else {
                                operations[k] = "ignore".to_string();
                                meta[k] = None;
                            }
                        }
                    }
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }

    // ------------------------------------------------------------------
    // 5. Final assembly + metrics.
    // ------------------------------------------------------------------
    let mut final_h: Vec<String> = Vec::new();
    let mut final_r: Vec<String> = Vec::new();
    let mut final_ops: Vec<String> = Vec::new();
    let mut final_metadata: Vec<Meta> = Vec::new();

    for k in 0..operations.len() {
        if operations[k] == "ignore" {
            continue;
        }
        final_h.push(aligned_h[k].clone());
        final_r.push(aligned_r[k].clone());
        final_ops.push(operations[k].clone());
        if operations[k] != "i" {
            final_metadata.push(meta[k]);
        }
    }

    let insertions = final_ops.iter().filter(|o| *o == "i").count();
    let deletions = final_ops.iter().filter(|o| *o == "d").count();
    let substitutions = final_ops.iter().filter(|o| *o == "s").count();

    let total_errors = insertions + deletions + substitutions;
    let score = if total_reference_words > 0 {
        (total_errors as f64 / total_reference_words as f64) * 100.0
    } else {
        0.0
    };

    CoreResult {
        score,
        final_h,
        final_r,
        final_ops,
        counts: (insertions, deletions, substitutions),
        total_reference_words,
        final_metadata,
    }
}

/// Python entry point. Returns
/// `(oiwer_score, final_h, final_r, final_ops, (i, d, s),
///   total_reference_words, final_metadata)`.
/// The Python wrapper appends `standardized_reference_lists` to complete the
/// 8-tuple return signature.
#[allow(clippy::type_complexity)]
#[pyfunction]
fn compute(
    hypothesis: Vec<String>,
    standardized_reference_lists: Vec<Vec<String>>,
) -> PyResult<(
    f64,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    (usize, usize, usize),
    usize,
    Vec<Option<Vec<i64>>>,
)> {
    let r = oiwer_core(hypothesis, standardized_reference_lists);
    let metadata: Vec<Option<Vec<i64>>> = r
        .final_metadata
        .into_iter()
        .map(|m| m.map(|t| t.to_vec()))
        .collect();
    Ok((
        r.score,
        r.final_h,
        r.final_r,
        r.final_ops,
        r.counts,
        r.total_reference_words,
        metadata,
    ))
}

#[pymodule]
fn _oiwer_core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(compute, m)?)?;
    Ok(())
}
