//! `plan` on every surface: an intent planned under a domain profile, both given as text, with the
//! fonts the intent names (ADR-0016). Pure but for the font bytes, which the caller reads through
//! the function it passes, so the command line reads files and another surface can hand bytes.

use tastir_core::Document;
use tastir_core::intent::Intent;
use tastir_core::plan::{FontSet, PlanReport};
use tastir_core::profile::Profile;
use tastir_core::typeset::{Font, sha256_hex};

use crate::check::{Source, doc_ref};

/// Read an intent document from text.
pub fn read_intent(label: &str, text: &str) -> Result<Intent, String> {
    match Document::from_json(text).map_err(|e| format!("{label}: {e}"))? {
        Document::Intent(i) => Ok(*i),
        d => Err(format!("{label}: a {} document, not an intent", d.format())),
    }
}

/// Read a profile document from text.
pub fn read_profile(label: &str, text: &str) -> Result<Profile, String> {
    match Document::from_json(text).map_err(|e| format!("{label}: {e}"))? {
        Document::Profile(p) => Ok(*p),
        d => Err(format!("{label}: a {} document, not a profile", d.format())),
    }
}

/// Load the fonts an intent names by `file`, through `read` (which resolves the path, relative to
/// the intent). A declared fingerprint must match the bytes. A font without a file is noted, not
/// guessed: the methods that measure its ink will abstain.
pub fn load_fonts(
    intent: &Intent,
    mut read: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<(FontSet, Vec<String>), String> {
    let mut set = FontSet::new();
    let mut notes = Vec::new();
    for f in &intent.fonts {
        let Some(file) = &f.file else {
            notes.push(format!(
                "font `{}` names no file: planning methods that measure its ink abstain",
                f.id
            ));
            continue;
        };
        let bytes = read(file)?;
        let actual = sha256_hex(&bytes);
        if let Some(declared) = &f.sha256
            && declared != &actual
        {
            return Err(format!(
                "font `{}` ({file}): the file's SHA-256 is {actual}, the intent declares {declared}",
                f.id
            ));
        }
        let font = Font::from_bytes(bytes).map_err(|e| format!("font `{}` ({file}): {e}", f.id))?;
        let font = if f.variations.is_empty() {
            font
        } else {
            font.with_variations(&f.variations)
                .map_err(|e| format!("font `{}` ({file}): {e}", f.id))?
        };
        set.insert(f.id.clone(), font);
    }
    Ok((set, notes))
}

/// Check that a font path of an intent given inline (over MCP, or as an object to the Python
/// binding) stays inside the directory it is read from: relative, with no `..`, root or prefix
/// component. An intent read from a file names its fonts relative to itself, and may leave its
/// directory (`../../conformance/fonts`); one handed over by another party may not.
pub fn confined(file: &str) -> Result<(), String> {
    // A lexical check: a symbolic link inside the directory can still lead out of it (named in
    // the PP.2 report as a known limit).
    use std::path::Component;
    let p = std::path::Path::new(file);
    if p.components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        && !file.is_empty()
    {
        Ok(())
    } else {
        Err(format!(
            "`{file}`: a path given to the MCP server is relative and inside the working directory, without `..`"
        ))
    }
}

/// Plan documents given as text, reading the intent's fonts relative to `base` from the file
/// system. With `confine`, every font path must pass [`confined`]. `intent_original` is as for
/// [`plan`]. Returns the report and the notes of the font loading.
pub fn plan_reading_fonts(
    intent: Source<'_>,
    profile: Source<'_>,
    base: &std::path::Path,
    confine: bool,
    intent_original: bool,
) -> Result<(PlanReport, Vec<String>), String> {
    let i = read_intent(intent.label, intent.text)?;
    let (fonts, notes) = load_fonts(&i, |file| {
        if confine {
            confined(file)?;
        }
        let p = base.join(file);
        std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
    })?;
    Ok((plan(intent, profile, &fonts, intent_original)?, notes))
}

/// Plan an intent under a profile. The report records both documents by origin and SHA-256.
///
/// `intent_original` says that `intent.text` is the document's own text, read from a file or
/// given as text: the contract's `intent` reference then records the SHA-256 of its bytes. An
/// intent handed over as an already-parsed object (inline over MCP, a dict to the Python binding)
/// has no original bytes, only a re-serialization: the reference then omits the digest rather
/// than bind the derivations to bytes nobody wrote.
pub fn plan(
    intent: Source<'_>,
    profile: Source<'_>,
    fonts: &FontSet,
    intent_original: bool,
) -> Result<PlanReport, String> {
    let i = read_intent(intent.label, intent.text)?;
    let p = read_profile(profile.label, profile.text)?;
    let digest = intent_original.then(|| sha256_hex(intent.text.as_bytes()));
    let mut report =
        tastir_core::plan::plan(&i, &p, fonts, digest.as_deref()).map_err(|e| e.to_string())?;
    report.intent = doc_ref(intent.uri, intent.text);
    report.profile = doc_ref(profile.uri, profile.text);
    Ok(report)
}

/// The report as the files in the repository are written: pretty JSON with a final newline.
pub fn render(report: &PlanReport) -> String {
    let mut s = serde_json::to_string_pretty(report).expect("a report serializes");
    s.push('\n');
    s
}

/// The planned contract alone, written the same way, ready for `check`.
pub fn render_contract(report: &PlanReport) -> String {
    let mut s = serde_json::to_string_pretty(&report.contract).expect("a contract serializes");
    s.push('\n');
    s
}

/// One line for a person: the counts of the report.
pub fn summary_line(r: &PlanReport) -> String {
    let s = r.summary;
    format!(
        "plan: {} planned, {} unplanned; feasibility: {} feasible, {} infeasible, {} abstain",
        s.planned, s.unplanned, s.feasible, s.infeasible, s.abstain
    )
}
