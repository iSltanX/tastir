//! The Tastir core for Python.
//!
//! A thin layer over `tastir-surface`, the code the command line and the MCP server also call, so
//! that the three answer alike. Documents come in as JSON text or as Python objects (anything
//! `json.dumps` takes) and go out as the same JSON text the command line prints, or, with
//! `as_object=True`, as the Python object `json.loads` makes of it. Nothing here reads a file
//! except `measure_text` and `Conformance`, which are given the path of a font, `plan`, which
//! reads the font files its intent names, and `measure`, which reads the fonts given to it by path.
//!
//! ```python
//! import tastir
//! findings = tastir.check(scene, contract)               # str: the tastir.findings/0.2 document
//! report = tastir.plan(intent, profile)                   # str: the tastir.plan/0.1 report
//! scene = tastir.measure(fragment, fonts=["page.fonts/<sha256>.otf"])  # str: the scene
//! findings = tastir.check(scene, contract, as_object=True)
//! short = tastir.check(scene, contract, max_bytes=4000)  # cut explicitly, violations first
//! ```

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// `str` as it is; anything else as the text `json.dumps` makes of it.
fn text_of(obj: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Ok(s) = obj.extract::<String>() {
        return Ok(s);
    }
    obj.py()
        .import("json")?
        .call_method1("dumps", (obj,))?
        .extract()
}

/// An optional document or list, as text.
fn opt_text(obj: Option<&Bound<'_, PyAny>>) -> PyResult<Option<String>> {
    match obj {
        Some(o) if !o.is_none() => Ok(Some(text_of(o)?)),
        _ => Ok(None),
    }
}

/// The text a surface prints, or the Python object it stands for.
fn answer<'py>(py: Python<'py>, text: String, as_object: bool) -> PyResult<Bound<'py, PyAny>> {
    if as_object {
        py.import("json")?.call_method1("loads", (text,))
    } else {
        Ok(pyo3::types::PyString::new(py, &text).into_any())
    }
}

fn fail(message: String) -> PyErr {
    PyValueError::new_err(message)
}

/// The Python module `tastir`.
#[pymodule]
mod tastir {
    use super::*;
    use serde_json::Value;
    use tastir_surface::budget;
    use tastir_surface::check::{Format, Source};

    /// `__version__`: the version of the core.
    #[pymodule_init]
    fn init(m: &Bound<'_, PyModule>) -> PyResult<()> {
        m.add("__version__", tastir_surface::VERSION)
    }

    /// The size budget declared for agents, in bytes.
    #[pymodule_export]
    const AGENT_MAX_BYTES: usize = budget::AGENT_MAX_BYTES;

    /// Validate a document (a scene, a contract (0.3 or 0.4), findings, an intent, a domain profile or a plan report).
    ///
    /// Returns `{"format", "valid", "issues"}`: as JSON text, or an object with `as_object=True`.
    #[pyfunction]
    #[pyo3(signature = (document, *, as_object=false))]
    fn validate<'py>(
        py: Python<'py>,
        document: &Bound<'py, PyAny>,
        as_object: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let text = text_of(document)?;
        let report = tastir_surface::validate::report(&text);
        let out = serde_json::to_string_pretty(&report).expect("a report serialises") + "\n";
        answer(py, out, as_object)
    }

    /// Check a scene against a contract.
    ///
    /// `tokens` is a list of DTCG 2025.10 token documents imported into the contract's tokens
    /// first. `format` is `"json"` (the tastir.findings/0.2 document) or `"sarif"`. `max_bytes`
    /// cuts the answer to a size budget, explicitly (a tastir.truncated/0.1 envelope); 0 is none.
    /// Raises ValueError for a document that is not usable.
    #[pyfunction]
    #[pyo3(signature = (scene, contract, tokens=None, *, format="json", max_bytes=0, as_object=false))]
    fn check<'py>(
        py: Python<'py>,
        scene: &Bound<'py, PyAny>,
        contract: &Bound<'py, PyAny>,
        tokens: Option<Vec<Bound<'py, PyAny>>>,
        format: &str,
        max_bytes: usize,
        as_object: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let format = Format::parse(format).ok_or_else(|| fail("format is json or sarif".into()))?;
        let (scene_text, contract_text) = (text_of(scene)?, text_of(contract)?);
        let mut parsed = Vec::new();
        for (i, t) in tokens.iter().flatten().enumerate() {
            let value: Value = serde_json::from_str(&text_of(t)?)
                .map_err(|e| fail(format!("tokens[{i}]: {e}")))?;
            parsed.push((format!("tokens[{i}]"), value));
        }
        let run = tastir_surface::check::run(
            Source {
                label: "scene",
                uri: None,
                text: &scene_text,
            },
            Source {
                label: "contract",
                uri: None,
                text: &contract_text,
            },
            &parsed,
        )
        .map_err(fail)?;
        let out = budget::finish(tastir_surface::check::render(&run, format), max_bytes);
        answer(py, out, as_object)
    }

    /// Plan a contract from an intent under a domain profile (ADR-0016, ADR-0017).
    ///
    /// Returns the tastir.plan/0.1 report: the planned tastir.contract/0.4 with a derivation for
    /// every value, the feasibility of every constraint, and what was not planned and why. The
    /// intent's font files are read relative to `base` (a directory; the working directory when
    /// it is None), and a declared SHA-256 must match. The contract's `intent` records the SHA-256
    /// of the intent's text when it is given as a str, and omits it for an intent given as an
    /// object (it has no original bytes). `max_bytes` cuts the answer explicitly; 0
    /// is none. Raises ValueError for documents that are not usable or a font that cannot be read.
    #[pyfunction]
    #[pyo3(signature = (intent, profile, *, base=None, max_bytes=0, as_object=false))]
    fn plan<'py>(
        py: Python<'py>,
        intent: &Bound<'py, PyAny>,
        profile: &Bound<'py, PyAny>,
        base: Option<std::path::PathBuf>,
        max_bytes: usize,
        as_object: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (intent_text, profile_text) = (text_of(intent)?, text_of(profile)?);
        // An intent given as text keeps its bytes, and the contract records their SHA-256; one
        // given as an object has only a re-serialization, and the digest is omitted.
        let intent_original = intent.is_instance_of::<pyo3::types::PyString>();
        let base = base.unwrap_or_default();
        let (report, _notes) = tastir_surface::plan::plan_reading_fonts(
            Source {
                label: "intent",
                uri: None,
                text: &intent_text,
            },
            Source {
                label: "profile",
                uri: None,
                text: &profile_text,
            },
            &base,
            false,
            intent_original,
        )
        .map_err(fail)?;
        let out = budget::finish(tastir_surface::plan::render(&report), max_bytes);
        answer(py, out, as_object)
    }

    /// Compare two scenes of one document: what changed, the objectives before and after, and the
    /// side effects that reject an edit (the tastir.verify/0.1 document).
    ///
    /// `targets` are the element ids the edit was meant to move, `objectives` a list of
    /// objectives (center or align-edge), `tolerance` the CSS px below which a geometry has not
    /// moved (1/64 by default).
    #[pyfunction]
    #[pyo3(signature = (before, after, targets=None, objectives=None, tolerance=None, *, max_bytes=0, as_object=false))]
    #[allow(clippy::too_many_arguments)]
    fn verify<'py>(
        py: Python<'py>,
        before: &Bound<'py, PyAny>,
        after: &Bound<'py, PyAny>,
        targets: Option<Vec<String>>,
        objectives: Option<&Bound<'py, PyAny>>,
        tolerance: Option<f64>,
        max_bytes: usize,
        as_object: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let before =
            tastir_surface::check::read_scene("before", &text_of(before)?).map_err(fail)?;
        let after = tastir_surface::check::read_scene("after", &text_of(after)?).map_err(fail)?;
        let objectives = match opt_text(objectives)? {
            Some(t) => tastir_surface::verify::objectives_from_text(&t)
                .map_err(|e| fail(format!("objectives: {e}")))?,
            None => Vec::new(),
        };
        let targets = targets
            .unwrap_or_default()
            .into_iter()
            .map(tastir_core::common::ElementId)
            .collect();
        let v = tastir_surface::verify::diff(&before, &after, targets, objectives, tolerance)
            .map_err(fail)?;
        let out = budget::finish(tastir_surface::verify::render(&v) + "\n", max_bytes);
        answer(py, out, as_object)
    }

    /// Build the scene (tastir.scene/0.2) of a page from the fragment (tastir.probe-fragment/0.1)
    /// that the probe (`@tastir/probe`) wrote of it: the scene `tastir measure` writes.
    ///
    /// The fragment names each font by the SHA-256 of its bytes. `fonts` gives them, in any order:
    /// each item is the bytes of a font (`bytes` or `bytearray`), or the path of its file (the probe saves web fonts as
    /// `<sha256>.<ext>`; a system font is at the fragment's `file.path`). A font the fragment
    /// names and `fonts` does not give raises ValueError naming it, unless `allow_missing_fonts`,
    /// which leaves the ink of its text unknown. With `with_notes=True` the answer is a pair
    /// `(scene, notes)`, the notes saying what could not be computed and why.
    #[pyfunction]
    #[pyo3(signature = (fragment, fonts=None, *, allow_missing_fonts=false, with_notes=false, max_bytes=0, as_object=false))]
    #[allow(clippy::too_many_arguments)]
    fn measure<'py>(
        py: Python<'py>,
        fragment: &Bound<'py, PyAny>,
        fonts: Option<&Bound<'py, PyAny>>,
        allow_missing_fonts: bool,
        with_notes: bool,
        max_bytes: usize,
        as_object: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        use tastir_surface::measure::{self as m, GivenFonts, Missing};
        let fragment = m::read_fragment("fragment", &text_of(fragment)?).map_err(fail)?;
        let mut given = GivenFonts::new();
        if let Some(fonts) = fonts.filter(|f| !f.is_none()) {
            for (i, item) in fonts.try_iter()?.enumerate() {
                let item = item?;
                // `bytes` and `bytearray` are copied whole (not element by element); a str or an
                // os.PathLike is the path of a file.
                let bytes = if let Ok(b) = item.cast::<pyo3::types::PyBytes>() {
                    b.as_bytes().to_vec()
                } else if let Ok(b) = item.cast::<pyo3::types::PyByteArray>() {
                    b.to_vec()
                } else if let Ok(path) = item.extract::<std::path::PathBuf>() {
                    std::fs::read(&path).map_err(|e| fail(format!("{}: {e}", path.display())))?
                } else {
                    return Err(fail(format!(
                        "fonts[{i}] is neither the bytes of a font nor the path of its file"
                    )));
                };
                given.add(bytes);
            }
        }
        let missing = if allow_missing_fonts {
            Missing::Abstain
        } else {
            Missing::Refuse
        };
        let converted = m::convert_with_fonts(&fragment, &given, missing)
            .and_then(m::valid)
            .map_err(fail)?;
        let scene = answer(py, m::render(&converted.scene, max_bytes), as_object)?;
        if with_notes {
            let notes = pyo3::types::PyList::new(py, &converted.notes)?;
            Ok(pyo3::types::PyTuple::new(py, [scene, notes.into_any()])?.into_any())
        } else {
            Ok(scene)
        }
    }

    /// Shape a text in the font at the path `font`, as one buffer (script and direction guessed),
    /// and report the glyphs, the advance, and the analytic ink and control boxes: the
    /// conformance suite's `measure-text` output. `variations` maps axis tags to user-space values.
    #[pyfunction]
    #[pyo3(signature = (font, text, variations=None, *, as_object=false))]
    fn measure_text<'py>(
        py: Python<'py>,
        font: &str,
        text: &str,
        variations: Option<std::collections::BTreeMap<String, f64>>,
        as_object: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let variations = variations.map(|m| {
            m.into_iter()
                .map(|(k, v)| (k, Value::from(v)))
                .collect::<serde_json::Map<String, Value>>()
        });
        let mut imp = tastir_surface::fonts::conformance();
        let out = tastir_surface::fonts::measure_text(&mut imp, font, text, variations.as_ref())
            .map_err(fail)?;
        answer(py, out, as_object)
    }

    /// Cut a document to a size budget, explicitly (a tastir.truncated/0.1 envelope that names what
    /// it left out), as `max_bytes` does on `check` and `verify`. A document that fits, a budget
    /// of 0, and a format without lists to cut come back whole, written anew: indented, with the
    /// keys in alphabetical order.
    #[pyfunction]
    #[pyo3(signature = (document, max_bytes, *, as_object=false))]
    fn truncate<'py>(
        py: Python<'py>,
        document: &Bound<'py, PyAny>,
        max_bytes: usize,
        as_object: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let value: Value = serde_json::from_str(&text_of(document)?)
            .map_err(|e| fail(format!("document: {e}")))?;
        let text = serde_json::to_string_pretty(&value).expect("a value serialises") + "\n";
        answer(py, budget::finish(text, max_bytes), as_object)
    }

    /// An endpoint of the conformance-suite protocol (`conformance/README.md`): one JSON request
    /// line in, one JSON response line out, fonts read from the paths the requests name.
    #[pyclass]
    struct Conformance {
        inner: tastir_surface::fonts::Conformance,
    }

    #[pymethods]
    impl Conformance {
        /// A new endpoint.
        #[new]
        fn new() -> Self {
            Conformance {
                inner: tastir_surface::fonts::conformance(),
            }
        }

        /// Answer one request line with one response line (no trailing newline).
        fn handle_line(&mut self, line: &str) -> String {
            self.inner.handle_line(line)
        }
    }
}
