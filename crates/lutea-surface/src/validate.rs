//! `validate` on the surfaces that answer with data (MCP, Python): the same check the command line
//! does, as a JSON object.

use lutea_core::Document;
use serde_json::{Value, json};

/// Validate a document given as text: `{"format", "issues", "valid"}`. A text that is not a
/// Lutea document is not valid, with its reason as the only issue and no format.
pub fn report(text: &str) -> Value {
    match Document::from_json(text) {
        Err(e) => json!({"format": null, "valid": false, "issues": [e.to_string()]}),
        Ok(doc) => {
            let issues: Vec<String> = doc.validate().iter().map(ToString::to_string).collect();
            json!({"format": doc.format(), "valid": issues.is_empty(), "issues": issues})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_is_not_a_document_is_invalid_with_its_reason() {
        let r = report("{}");
        assert_eq!(r["valid"], false);
        assert!(r["format"].is_null());
        assert!(r["issues"][0].as_str().unwrap().contains("format"));
    }
}
