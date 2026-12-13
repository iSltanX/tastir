//! The output-size budget: a deterministic, explicit way to make a document fit the
//! few thousand tokens an agent can afford, without ever dropping anything silently.
//!
//! **The rule.** A document that fits (or a budget of 0, which means "no budget") is returned
//! byte for byte as it was. A document that does not fit is returned as a
//! [`TRUNCATED_FORMAT`] envelope: `budget` says what was left out, and `document` is the original
//! document with its long lists cut:
//!
//! - Everything that is not a list named below stays whole: the format tag, the summary, the
//!   verdict, the references, the engine. These are the answer; the lists are its detail.
//! - The lists named for the document's format (a *section*) are cut. Their items are ranked, most
//!   important first (violations before abstentions before passes; side effects before changes),
//!   then taken in that order across all the sections, and in each section's own order within a
//!   rank, for as many as fit. The kept items of a list keep the list's order.
//! - Whole items only: an item is kept entire or left out. Nothing is shortened inside.
//! - `budget.omitted` names every list that lost items: its JSON pointer, how many items it had,
//!   how many were kept and left out, and (when the items have a class) how many of each class
//!   were left out. `budget.hint` says how to ask for the whole document.
//! - The result is the longest such prefix whose pretty-printed text (with its final newline) is
//!   at most the budget. When even the skeleton is over the budget, nothing of the lists is kept
//!   and `budget.below_minimum` is true: the budget is not met, and it says so.
//!
//! The same input and the same budget always give the same output. A document of a format that has
//! no sections is returned whole: the budget does not apply to what it cannot cut by item.
//!
//! The envelope starts with its `format`; the keys inside `budget` and `document` are in
//! alphabetical order (the tree is rebuilt as a JSON value).

use serde_json::{Map, Value, json};

/// The default budget declared for agents (MCP): 32 KiB, about eight thousand tokens.
pub const AGENT_MAX_BYTES: usize = 32 * 1024;

/// The tag of the envelope of a document that did not fit its budget.
pub const TRUNCATED_FORMAT: &str = "tastir.truncated/0.1";

/// How to ask for the whole document, the same words on every surface.
pub const HOW_TO_GET_ALL: &str = "ask again without a budget: --max-bytes 0 on the command line, \
     max_bytes 0 in MCP and Python";

/// How the importance of an item is read.
#[derive(Clone, Copy)]
enum Rank {
    /// Every item of the list has this rank.
    Const(u8),
    /// The rank is the position of the string at `pointer` in `order` (after the last when absent).
    ByValue {
        pointer: &'static str,
        order: &'static [&'static str],
    },
}

/// A list that may be cut.
struct Section {
    path: &'static str,
    rank: Rank,
    /// Where in an item its class is, for the count of omitted items by class.
    class: Option<&'static str>,
}

/// What may be cut in the documents of one format, and in which order.
struct Spec {
    sections: &'static [Section],
    order: &'static str,
}

const FINDINGS: Spec = Spec {
    sections: &[
        Section {
            path: "/findings",
            rank: Rank::ByValue {
                pointer: "/outcome/status",
                order: &["violation", "abstain", "pass"],
            },
            class: Some("/outcome/status"),
        },
        Section {
            path: "/diagnostics",
            rank: Rank::Const(1),
            class: Some("/code"),
        },
    ],
    order: "violations, then abstentions and diagnostics, then passes; the document's order within each",
};

const VERIFY: Spec = Spec {
    sections: &[
        Section {
            path: "/objectives",
            rank: Rank::Const(0),
            class: None,
        },
        Section {
            path: "/side_effects",
            rank: Rank::Const(0),
            class: Some("/kind"),
        },
        Section {
            path: "/changes",
            rank: Rank::Const(1),
            class: None,
        },
    ],
    order: "objectives and side effects first, then the other changes; the document's order within each",
};

const REPAIR: Spec = Spec {
    sections: &[
        Section {
            path: "/verification/objectives",
            rank: Rank::Const(0),
            class: None,
        },
        Section {
            path: "/verification/side_effects",
            rank: Rank::Const(0),
            class: Some("/kind"),
        },
        Section {
            path: "/verification/changes",
            rank: Rank::Const(1),
            class: None,
        },
        Section {
            path: "/trials",
            rank: Rank::Const(2),
            class: None,
        },
        Section {
            path: "/notes",
            rank: Rank::Const(2),
            class: None,
        },
    ],
    order: "objectives and side effects first, then the other changes, then the trials and notes; the document's order within each",
};

const SCENE: Spec = Spec {
    sections: &[Section {
        path: "/elements",
        rank: Rank::Const(0),
        class: Some("/kind"),
    }],
    order: "the document's order",
};

const PLAN: Spec = Spec {
    sections: &[
        Section {
            path: "/feasibility",
            rank: Rank::ByValue {
                pointer: "/status",
                order: &["infeasible", "abstain", "feasible"],
            },
            class: Some("/status"),
        },
        Section {
            path: "/unplanned",
            rank: Rank::Const(1),
            class: Some("/reason"),
        },
    ],
    // The contract is never cut: a contract without some of its derivations is not a valid
    // contract (`dangling-ref`), and an agent may hand it to `check` as it comes.
    order: "infeasible constraints, then abstentions and unplanned values, then feasible constraints; the document's order within each; the contract is whole",
};

const SARIF: Spec = Spec {
    sections: &[Section {
        path: "/runs/0/results",
        rank: Rank::ByValue {
            pointer: "/kind",
            order: &["fail", "open", "notApplicable", "pass"],
        },
        class: Some("/kind"),
    }],
    order: "failures, then open, then not applicable, then passes; the document's order within each",
};

fn spec_for(doc: &Value) -> Option<&'static Spec> {
    if let Some(format) = doc.get("format").and_then(Value::as_str) {
        return match format.split('/').next()? {
            "tastir.findings" => Some(&FINDINGS),
            "tastir.verify" => Some(&VERIFY),
            "tastir.repair-report" => Some(&REPAIR),
            "tastir.scene" => Some(&SCENE),
            "tastir.plan" => Some(&PLAN),
            _ => None,
        };
    }
    (doc.get("version").and_then(Value::as_str) == Some("2.1.0") && doc.get("runs").is_some())
        .then_some(&SARIF)
}

fn rank_of(section: &Section, item: &Value) -> u8 {
    match section.rank {
        Rank::Const(r) => r,
        Rank::ByValue { pointer, order } => {
            let at = item
                .pointer(pointer)
                .and_then(Value::as_str)
                .and_then(|v| order.iter().position(|o| *o == v))
                .unwrap_or(order.len());
            u8::try_from(at).unwrap_or(u8::MAX)
        }
    }
}

/// A budget as a person gives it: a whole number of bytes (0 for none), or `agent`, the default
/// declared for agents ([`AGENT_MAX_BYTES`]).
pub fn parse_max_bytes(s: &str) -> Result<usize, String> {
    if s == "agent" {
        return Ok(AGENT_MAX_BYTES);
    }
    s.parse::<usize>()
        .map_err(|_| format!("a size budget is a whole number of bytes, 0 for none, or `agent` ({AGENT_MAX_BYTES}): got `{s}`"))
}

/// A JSON value as pretty text, every line after the first indented by two spaces (a value nested
/// one level down in the envelope).
fn nested(v: &Value) -> String {
    serde_json::to_string_pretty(v)
        .expect("a JSON value serialises")
        .replace('\n', "\n  ")
}

/// The envelope as text, with the format tag first (the keys inside are in alphabetical order).
fn envelope_text(budget: &Value, document: &Value) -> String {
    format!(
        "{{\n  \"format\": \"{TRUNCATED_FORMAT}\",\n  \"budget\": {},\n  \"document\": {}\n}}\n",
        nested(budget),
        nested(document)
    )
}

/// Make the pretty-printed JSON `text` (ending in a newline) fit `max_bytes`, as the module
/// documentation says. `max_bytes` 0, text that fits, text that is not a JSON document, and
/// documents of a format without sections come back as they are.
pub fn finish(text: String, max_bytes: usize) -> String {
    if max_bytes == 0 || text.len() <= max_bytes {
        return text;
    }
    within(text, max_bytes, max_bytes)
}

/// [`finish`] for an answer that comes with notes beside the document (one line each, as a second
/// block of text): the two together fit `max_bytes`, or the envelope says `below_minimum`. The
/// document comes first. When it fits with room to say that notes were left out, it is whole and
/// the notes take what it leaves; otherwise they take a quarter of the budget at most, and the
/// document is cut to the rest. Notes are kept whole lines, from the first, with the last one (the
/// command's own summary), and a line in the place of the others says how many were left out.
/// Returns the blocks: the document, then the notes when there are any.
pub fn finish_with_notes(text: String, notes: &[String], max_bytes: usize) -> Vec<String> {
    if notes.is_empty() {
        return vec![finish(text, max_bytes)];
    }
    let whole: String = notes.iter().map(|n| format!("{n}\n")).collect();
    if max_bytes == 0 || text.len() + whole.len() <= max_bytes {
        return vec![text, whole];
    }
    let room = if text.len() + LEFT_OUT_BYTES <= max_bytes {
        max_bytes - text.len()
    } else {
        max_bytes / 4
    };
    let notes = cut_notes(notes, room);
    let document = if text.len() + notes.len() <= max_bytes {
        text
    } else {
        within(text, max_bytes.saturating_sub(notes.len()), max_bytes)
    };
    vec![document, notes]
}

/// Room enough for the line that says notes were left out.
const LEFT_OUT_BYTES: usize = 160;

/// The longest run of `notes` from the first, with the last, that fits `room` with the line that
/// counts the others; that line alone when no more fits.
fn cut_notes(notes: &[String], room: usize) -> String {
    let total: usize = notes.iter().map(|n| n.len() + 1).sum();
    if total <= room {
        return notes.iter().map(|n| format!("{n}\n")).collect();
    }
    let left_out = |lines: usize, bytes: usize| {
        format!(
            "note: {lines} more line(s), {bytes} bytes, left out by max_bytes (0 returns all)\n"
        )
    };
    let (first, last) = notes.split_at(notes.len() - 1);
    // With the last line if it can be kept at all.
    for tail in [last, &[]] {
        let head = if tail.is_empty() { notes } else { first };
        let tail_bytes: usize = tail.iter().map(|n| n.len() + 1).sum();
        // Sizes of the first k lines; the last k that fits is the answer.
        let mut kept = 0;
        let mut best = None;
        for k in 0..head.len() {
            let gap = left_out(head.len() - k, total - kept - tail_bytes);
            if kept + gap.len() + tail_bytes <= room {
                best = Some((k, gap));
            }
            kept += head[k].len() + 1;
            if kept > room {
                break;
            }
        }
        if let Some((k, gap)) = best {
            let lines =
                |part: &[String]| -> String { part.iter().map(|n| format!("{n}\n")).collect() };
            return lines(&head[..k]) + &gap + &lines(tail);
        }
    }
    left_out(notes.len(), total)
}

/// The document `text` cut to `limit` bytes, in an envelope that names `max_bytes`, the budget the
/// caller asked for; as it is when it is not JSON or its format has no sections.
fn within(text: String, limit: usize, max_bytes: usize) -> String {
    let Ok(doc) = serde_json::from_str::<Value>(&text) else {
        return text;
    };
    cut(&doc, limit, max_bytes, text.len()).unwrap_or(text)
}

/// The truncated envelope of `doc` for `max_bytes` as pretty text, or `None` when the format has
/// no sections to cut. `full_bytes` is the size of the whole document's text, reported in the
/// envelope.
pub fn truncate(doc: &Value, max_bytes: usize, full_bytes: usize) -> Option<String> {
    cut(doc, max_bytes, max_bytes, full_bytes)
}

/// [`truncate`] to `limit` bytes, the envelope naming the budget `max_bytes`.
fn cut(doc: &Value, limit: usize, max_bytes: usize, full_bytes: usize) -> Option<String> {
    let spec = spec_for(doc)?;
    // The lists that exist, with their items.
    let mut lists: Vec<(&Section, &Vec<Value>)> = Vec::new();
    for s in spec.sections {
        if let Some(Value::Array(items)) = doc.pointer(s.path) {
            lists.push((s, items));
        }
    }
    // All items, most important first: (rank, list, index in the list).
    let mut order: Vec<(u8, usize, usize)> = Vec::new();
    for (li, (s, items)) in lists.iter().enumerate() {
        for (i, item) in items.iter().enumerate() {
            order.push((rank_of(s, item), li, i));
        }
    }
    order.sort_unstable();

    let mut skeleton = doc.clone();
    for (s, _) in &lists {
        if let Some(slot) = skeleton.pointer_mut(s.path) {
            *slot = Value::Array(Vec::new());
        }
    }

    let build = |k: usize, below_minimum: bool| -> String {
        let mut keep: Vec<Vec<usize>> = vec![Vec::new(); lists.len()];
        for &(_, li, i) in &order[..k] {
            keep[li].push(i);
        }
        let mut document = skeleton.clone();
        let mut omitted = Vec::new();
        for (li, (s, items)) in lists.iter().enumerate() {
            keep[li].sort_unstable();
            let kept: Vec<Value> = keep[li].iter().map(|&i| items[i].clone()).collect();
            if let Some(slot) = document.pointer_mut(s.path) {
                *slot = Value::Array(kept);
            }
            let left = items.len() - keep[li].len();
            if left == 0 {
                continue;
            }
            let mut entry = Map::new();
            entry.insert("path".into(), json!(s.path));
            entry.insert("total".into(), json!(items.len()));
            entry.insert("kept".into(), json!(keep[li].len()));
            entry.insert("omitted".into(), json!(left));
            if let Some(class) = s.class {
                let mut by: Map<String, Value> = Map::new();
                for (i, item) in items.iter().enumerate() {
                    if keep[li].binary_search(&i).is_ok() {
                        continue;
                    }
                    let name = item.pointer(class).and_then(Value::as_str).unwrap_or("?");
                    let n = by.get(name).and_then(Value::as_u64).unwrap_or(0) + 1;
                    by.insert(name.to_owned(), json!(n));
                }
                entry.insert("omitted_by_class".into(), Value::Object(by));
            }
            omitted.push(Value::Object(entry));
        }
        let mut budget = Map::new();
        budget.insert("max_bytes".into(), json!(max_bytes));
        budget.insert("full_bytes".into(), json!(full_bytes));
        budget.insert("complete".into(), json!(false));
        budget.insert("order".into(), json!(spec.order));
        budget.insert("omitted".into(), Value::Array(omitted));
        budget.insert("hint".into(), json!(HOW_TO_GET_ALL));
        if below_minimum {
            budget.insert("below_minimum".into(), json!(true));
        }
        envelope_text(&Value::Object(budget), &document)
    };

    if build(0, false).len() > limit {
        return Some(build(0, true));
    }
    // The longest prefix of the ranked items that fits.
    let (mut lo, mut hi) = (0, order.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if build(mid, false).len() <= limit {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    Some(build(lo, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn findings(violations: usize, passes: usize) -> String {
        let mut items = Vec::new();
        for i in 0..passes {
            items.push(
                json!({"rule": format!("pass-{i}"), "elements": [format!("p{i}")],
                "outcome": {"status": "pass"},
                "evidence": [{"kind": "measurement", "description": "x".repeat(60)}]}),
            );
            if i < violations {
                items.push(
                    json!({"rule": format!("bad-{i}"), "elements": [format!("v{i}")],
                    "outcome": {"status": "violation"}, "evidence": []}),
                );
            }
        }
        let doc = json!({"format": "tastir.findings/0.2", "scene": {"uri": "s.json"},
            "summary": {"violation": violations, "pass": passes, "abstain": 0},
            "findings": items, "diagnostics": []});
        let mut s = serde_json::to_string_pretty(&doc).unwrap();
        s.push('\n');
        s
    }

    #[test]
    fn what_fits_is_returned_byte_for_byte() {
        let text = findings(2, 5);
        assert_eq!(finish(text.clone(), 0), text);
        assert_eq!(finish(text.clone(), text.len()), text);
    }

    #[test]
    fn violations_come_first_and_every_omission_is_counted() {
        let text = findings(3, 30);
        let out = finish(text.clone(), 2500);
        assert!(out.len() <= 2500, "{} bytes", out.len());
        assert!(out.starts_with("{\n  \"format\": \"tastir.truncated/0.1\",\n  \"budget\": {"));
        assert!(out.ends_with("\n}\n"));
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["format"], TRUNCATED_FORMAT);
        assert_eq!(v["budget"]["complete"], false);
        assert_eq!(v["budget"]["full_bytes"], text.len());
        let kept = v["document"]["findings"].as_array().unwrap();
        // All three violations are in; no pass is in before a violation.
        let statuses: Vec<&str> = kept
            .iter()
            .map(|f| f["outcome"]["status"].as_str().unwrap())
            .collect();
        assert_eq!(statuses.iter().filter(|s| **s == "violation").count(), 3);
        let omitted = &v["budget"]["omitted"][0];
        assert_eq!(omitted["path"], "/findings");
        assert_eq!(omitted["total"], 33);
        assert_eq!(omitted["kept"].as_u64().unwrap() as usize, kept.len());
        assert_eq!(
            omitted["omitted"].as_u64().unwrap() as usize,
            33 - kept.len()
        );
        assert_eq!(
            omitted["omitted_by_class"]["pass"].as_u64().unwrap() as usize,
            33 - kept.len()
        );
        // The summary is the answer: it is never cut.
        assert_eq!(v["document"]["summary"]["pass"], 30);
        assert!(
            v["budget"]["hint"]
                .as_str()
                .unwrap()
                .contains("max_bytes 0")
        );
    }

    #[test]
    fn the_result_is_deterministic_and_grows_with_the_budget() {
        let text = findings(2, 40);
        let a = finish(text.clone(), 3000);
        assert_eq!(a, finish(text.clone(), 3000));
        let count = |s: &str| {
            serde_json::from_str::<Value>(s).unwrap()["document"]["findings"]
                .as_array()
                .unwrap()
                .len()
        };
        let b = finish(text.clone(), 6000);
        assert!(count(&b) > count(&a));
        assert!(b.len() <= 6000);
    }

    #[test]
    fn a_budget_below_the_skeleton_says_so() {
        let out = finish(findings(2, 10), 200);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["budget"]["below_minimum"], true);
        assert!(v["document"]["findings"].as_array().unwrap().is_empty());
        assert_eq!(v["budget"]["omitted"][0]["omitted"], 12);
    }

    /// A plan report (MR, PR.1): infeasible items first, then abstentions and unplanned values,
    /// then feasible items; the summary and the contract stay whole (a contract cut of its
    /// derivations would not be valid).
    #[test]
    fn a_plan_report_keeps_infeasible_items_first() {
        let mut feasibility = Vec::new();
        for i in 0..20 {
            feasibility.push(json!({"constraint": format!("c{i}"), "subject": "body",
                "status": "feasible", "detail": "y".repeat(80)}));
        }
        feasibility.push(
            json!({"constraint": "late", "subject": "label", "status": "infeasible",
            "reason": "above-maximum", "detail": "z"}),
        );
        let derivations: Vec<Value> = (0..20)
            .map(|i| json!({"id": format!("d{i}"), "method": "m", "inputs": [], "note": "w".repeat(80)}))
            .collect();
        let doc = json!({"format": "tastir.plan/0.1",
            "contract": {"format": "tastir.contract/0.4", "tokens": {"a": 1}, "derivations": derivations},
            "feasibility": feasibility,
            "unplanned": [{"kind": "token", "id": "line-height.label", "reason": "sample-too-long", "detail": "x"}],
            "summary": {"planned": 1, "unplanned": 1, "feasible": 20, "infeasible": 1, "abstain": 0}});
        let mut text = serde_json::to_string_pretty(&doc).unwrap();
        text.push('\n');
        let out = finish(text.clone(), 6500);
        assert!(out.len() <= 6500, "{} bytes", out.len());
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["format"], TRUNCATED_FORMAT);
        let kept = v["document"]["feasibility"].as_array().unwrap();
        assert_eq!(
            kept[kept.len() - 1]["status"],
            "infeasible",
            "the document's order is kept"
        );
        assert!(kept.iter().any(|f| f["status"] == "infeasible"));
        assert_eq!(v["document"]["unplanned"].as_array().unwrap().len(), 1);
        assert_eq!(v["document"]["summary"]["infeasible"], 1);
        assert_eq!(
            v["document"]["contract"], doc["contract"],
            "the contract is whole"
        );
        let paths: Vec<&str> = v["budget"]["omitted"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["/feasibility"]);
        assert_eq!(finish(text.clone(), 0), text);
    }

    #[test]
    fn a_document_without_sections_is_returned_whole() {
        let text =
            "{\n  \"format\": \"tastir.contract/0.3\",\n  \"x\": \"yyyyyyyyyyyyyyyyyyyyyyy\"\n}\n";
        assert_eq!(finish(text.into(), 20), text);
        assert_eq!(finish("not json".into(), 3), "not json");
    }

    /// The notes beside a document are part of what is returned: 300 colours in a token file gave
    /// 55 KB of notes under a budget of 3000 bytes.
    #[test]
    fn notes_are_inside_the_budget_and_say_what_they_left_out() {
        let text = findings(3, 30);
        let notes: Vec<String> = (0..500)
            .map(|i| format!("note: the note number {i}"))
            .chain(["the summary".to_owned()])
            .collect();
        // No budget, or room for all: both as they are.
        let whole: String = notes.iter().map(|n| format!("{n}\n")).collect();
        for max in [0, text.len() + whole.len()] {
            assert_eq!(
                finish_with_notes(text.clone(), &notes, max),
                [text.clone(), whole.clone()]
            );
        }
        assert_eq!(
            finish_with_notes(text.clone(), &[], 2500),
            [finish(text.clone(), 2500)]
        );
        // A document that fits with room to spare stays whole, whatever the notes weigh.
        let blocks = finish_with_notes(text.clone(), &notes, text.len() + 400);
        assert_eq!(blocks[0], text);
        for max in [2500, 4000, text.len(), text.len() + 10, text.len() + 400] {
            let blocks = finish_with_notes(text.clone(), &notes, max);
            let size: usize = blocks.iter().map(String::len).sum();
            assert!(size <= max, "{size} bytes of {max}");
            let lines: Vec<&str> = blocks[1].lines().collect();
            assert_eq!(*lines.last().unwrap(), "the summary");
            let gap = lines
                .iter()
                .position(|l| l.contains("left out by max_bytes"));
            let gap = gap.expect("the gap is declared");
            let left: usize = lines[gap].split(' ').nth(1).unwrap().parse().unwrap();
            assert_eq!(gap + left + 1, notes.len(), "every line is kept or counted");
            assert_eq!(lines[..gap], notes[..gap], "from the first, in order");
            if blocks[0] != text {
                let v: Value = serde_json::from_str(&blocks[0]).unwrap();
                assert_eq!(
                    v["budget"]["max_bytes"], max,
                    "the budget that was asked for"
                );
                assert!(v["budget"].get("below_minimum").is_none());
            }
        }
        // Under the document's skeleton the budget is not met, and both say so.
        let blocks = finish_with_notes(text.clone(), &notes, 100);
        let v: Value = serde_json::from_str(&blocks[0]).unwrap();
        assert_eq!(v["budget"]["below_minimum"], true);
        assert!(
            blocks[1].starts_with("note: 501 more line(s), "),
            "{}",
            blocks[1]
        );
    }

    /// The numbers of a document are the same inside the envelope: reading the text back used to
    /// move some by the last digit, so a contract in an envelope was not the contract written.
    #[test]
    fn a_cut_document_keeps_its_numbers_to_the_last_digit() {
        let numbers =
            "[14.786504733195759,28.751536981213974,990.8701741838819,1189.1369811100747]";
        let text = format!(
            "{{\"format\":\"tastir.plan/0.1\",\"contract\":{{\"v\":{numbers}}},\"feasibility\":[{{\"detail\":\"{}\"}}]}}",
            "x".repeat(2000)
        );
        let out = finish(text, 1500);
        let squeezed: String = out.split_whitespace().collect();
        assert!(squeezed.contains(numbers), "{out}");
    }
}
