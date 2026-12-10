//! What the stages build: the contract's parts, the derivations, and the report's lists.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::common::{DerivationId, Origin, Provenance};
use crate::contract::{Derivation, Fact, InputSource, Role, Rule, System, Token};

use super::{FeasibilityItem, TargetKind, Unplanned, UnplannedReason};

/// One input of a derivation: its name, its value as declared, and where it was declared.
pub(super) struct Input {
    pub name: String,
    pub value: Value,
    pub from: InputSource,
}

impl Input {
    pub fn new(name: impl Into<String>, value: impl serde::Serialize, from: InputSource) -> Input {
        Input {
            name: name.into(),
            value: serde_json::to_value(value).expect("a declared value serializes"),
            from,
        }
    }
}

#[derive(Default)]
pub(super) struct Out {
    pub tokens: BTreeMap<String, Token>,
    pub system: System,
    pub roles: Vec<Role>,
    pub rules: Vec<Rule>,
    pub derivations: Vec<Derivation>,
    pub unplanned: Vec<Unplanned>,
    pub feasibility: Vec<FeasibilityItem>,
}

impl Out {
    /// Record a derivation and return the provenance of the value it justifies.
    pub fn derive(&mut self, id: String, method: &str, inputs: Vec<Input>) -> Provenance {
        let mut values = BTreeMap::new();
        let mut from = BTreeMap::new();
        for i in inputs {
            from.insert(i.name.clone(), i.from);
            values.insert(i.name, i.value);
        }
        let id = DerivationId(id);
        self.derivations.push(Derivation {
            id: id.clone(),
            method: method.to_owned(),
            inputs: values,
            facts: Vec::new(),
            note: None,
            from,
        });
        Provenance {
            origin: Origin::Planned,
            derivation: Some(id),
        }
    }

    /// Record the measured facts and a note on the derivation `provenance` names.
    pub fn annotate(&mut self, provenance: &Provenance, facts: Vec<Fact>, note: Option<String>) {
        if let Some(d) = self
            .derivations
            .iter_mut()
            .rev()
            .find(|d| Some(&d.id) == provenance.derivation.as_ref())
        {
            d.facts = facts;
            d.note = note;
        }
    }

    /// Report something not planned.
    pub fn unplanned(
        &mut self,
        kind: TargetKind,
        id: impl Into<String>,
        reason: UnplannedReason,
        method: Option<&str>,
        missing: Vec<InputSource>,
        detail: impl Into<String>,
    ) {
        self.unplanned.push(Unplanned {
            kind,
            id: id.into(),
            reason,
            method: method.map(str::to_owned),
            missing,
            detail: detail.into(),
        });
    }

    /// True when the planned contract has a token of this path.
    pub fn has_token(&self, path: &str) -> bool {
        self.tokens.contains_key(path)
    }

    /// True when the planned contract has a scale (type or spacing) of this id.
    pub fn has_scale(&self, id: &str) -> bool {
        self.system.scales.iter().any(|s| s.id.as_str() == id)
            || self.system.spacing.iter().any(|s| s.id.as_str() == id)
    }

    /// True when the planned contract has a grid of this id.
    pub fn has_grid(&self, id: &str) -> bool {
        self.system.grids.iter().any(|g| g.id.as_str() == id)
    }
}
