//! The audit of a planned contract: every value is `planned` with a derivation, and every input of
//! every derivation says where it was declared (charter §5.4, rule 9: no value without its
//! derivation). `plan` runs it on what it returns, and validation runs it on any plan report.

use crate::common::Provenance;
use crate::contract::{Contract, ContractFormat};
use crate::validate::Issue;

use super::is_planned;

/// Number of values that carry a provenance in a contract: tokens, system primitives and rules.
pub(super) fn planned_values(c: &Contract) -> usize {
    let s = &c.system;
    c.tokens.len()
        + s.scales.len()
        + s.grids.len()
        + s.rhythms.len()
        + s.spacing.len()
        + s.harmonizations.len()
        + c.rules.len()
}

/// Issues of a planned contract that is not fully derived (empty when it is).
pub fn audit(c: &Contract) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut push = |path: String, code: &'static str, message: String| {
        out.push(Issue {
            path,
            code,
            message,
        })
    };
    if c.format != ContractFormat::V0_4 {
        push(
            "/format".into(),
            "plan-format",
            "a planned contract is written in format 0.4, which records where inputs come from"
                .into(),
        );
    }
    if c.intent.is_none() {
        push(
            "/intent".into(),
            "plan-intent-missing",
            "a planned contract names the intent it was planned from".into(),
        );
    }
    if c.profile.is_none() {
        push(
            "/profile".into(),
            "plan-profile-missing",
            "a planned contract names the profile it was planned under".into(),
        );
    }
    let mut value = |path: String, p: &Provenance| {
        if !is_planned(p.origin) || p.derivation.is_none() {
            push(
                path,
                "value-not-derived",
                "every value of a planned contract is `planned` and names its derivation".into(),
            );
        }
    };
    for (k, t) in &c.tokens {
        value(
            format!("/tokens/{k}/$extensions/org.tastir/provenance"),
            &t.provenance(),
        );
    }
    let s = &c.system;
    for (i, x) in s.scales.iter().enumerate() {
        value(format!("/system/scales/{i}/provenance"), &x.provenance);
    }
    for (i, x) in s.grids.iter().enumerate() {
        value(format!("/system/grids/{i}/provenance"), &x.provenance);
    }
    for (i, x) in s.rhythms.iter().enumerate() {
        value(format!("/system/rhythms/{i}/provenance"), &x.provenance);
    }
    for (i, x) in s.spacing.iter().enumerate() {
        value(format!("/system/spacing/{i}/provenance"), &x.provenance);
    }
    for (i, x) in s.harmonizations.iter().enumerate() {
        value(
            format!("/system/harmonizations/{i}/provenance"),
            &x.provenance,
        );
    }
    for (i, x) in c.rules.iter().enumerate() {
        value(format!("/rules/{i}/provenance"), &x.provenance);
    }
    for (i, d) in c.derivations.iter().enumerate() {
        for name in d.inputs.keys() {
            if !d.from.contains_key(name) {
                out.push(Issue {
                    path: format!("/derivations/{i}/from"),
                    code: "input-without-source",
                    message: format!("the input `{name}` does not say where it was declared"),
                });
            }
        }
    }
    out
}
