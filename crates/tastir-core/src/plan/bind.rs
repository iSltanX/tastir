//! Bindings: the fonts' family tokens, the roles the intent binds to elements, and the profile's
//! rules applied to them. This is how a profile reaches the check: through the contract, rule by
//! rule, each with a derivation; `check` never reads a profile.

use crate::common::RuleId;
use crate::contract::{
    AlignTarget, InputSource, Role, Rule, RuleKind, TastirTokenExtension, Token, TokenExtensions,
    TokenType, TokenValue,
};

use super::out::{Input, Out};
use super::resolve::{self, Ctx};
use super::{PASSTHROUGH, RULE_BINDING, TargetKind, UnplannedReason, font_family_token};

pub(super) fn fonts(ctx: &Ctx<'_>, out: &mut Out) {
    for (i, f) in ctx.intent.fonts.iter().enumerate() {
        let path = font_family_token(&f.id);
        let mut inputs = vec![Input::new(
            "family",
            &f.family,
            InputSource::Intent(format!("/fonts/{i}/family")),
        )];
        // An absent fallback was not declared, so it is not an input (its pointer would point at
        // nothing).
        if !f.fallback.is_empty() {
            inputs.push(Input::new(
                "fallback",
                &f.fallback,
                InputSource::Intent(format!("/fonts/{i}/fallback")),
            ));
        }
        let provenance = out.derive(format!("token.{path}"), PASSTHROUGH, inputs);
        let mut stack = vec![f.family.clone()];
        stack.extend(f.fallback.iter().cloned());
        out.tokens.insert(
            path,
            Token {
                token_type: TokenType::FontFamily,
                value: TokenValue::Families(stack),
                description: None,
                extensions: Some(TokenExtensions {
                    tastir: Some(TastirTokenExtension { provenance }),
                    other: Default::default(),
                }),
            },
        );
    }
}

/// What a rule refers to that `plan` must have produced.
fn references(kind: &RuleKind) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut scales, mut tokens, mut grids) = (Vec::new(), Vec::new(), Vec::new());
    match kind {
        RuleKind::SizeInTokens {
            allowed,
            harmonized,
            ..
        } => {
            for a in std::iter::once(allowed).chain(harmonized) {
                scales.extend(a.scales.iter().map(|s| s.as_str().to_owned()));
                tokens.extend(a.tokens.iter().cloned());
            }
        }
        RuleKind::Spacing { allowed, .. } => {
            scales.extend(allowed.scales.iter().map(|s| s.as_str().to_owned()));
            tokens.extend(allowed.tokens.iter().cloned());
        }
        RuleKind::AlignEdge {
            target: AlignTarget::Grid { grid, .. },
            ..
        } => grids.push(grid.as_str().to_owned()),
        _ => {}
    }
    (scales, tokens, grids)
}

pub(super) fn roles_and_rules(ctx: &Ctx<'_>, out: &mut Out) {
    for r in &ctx.intent.roles {
        let Some(select) = &r.select else { continue };
        let description = r.description.clone().or_else(|| {
            ctx.profile
                .roles
                .iter()
                .find(|p| p.id == r.id)
                .and_then(|p| p.description.clone())
        });
        out.roles.push(Role {
            id: r.id.clone(),
            select: select.clone(),
            description,
        });
    }
    for (j, rule) in ctx.profile.rules.iter().enumerate() {
        let mut missing = Vec::new();
        let mut unbound = Vec::new();
        let mut selects = Vec::new();
        for role in &rule.applies_to {
            match resolve::intent_role(ctx, role.as_str()) {
                Some(k) if ctx.intent.roles[k].select.is_some() => selects.push((
                    role.as_str(),
                    &ctx.intent.roles[k].select,
                    InputSource::Intent(format!("/roles/{k}/select")),
                )),
                Some(k) => {
                    unbound.push(role.as_str());
                    missing.push(InputSource::Intent(format!("/roles/{k}/select")));
                }
                None => {
                    unbound.push(role.as_str());
                    missing.push(InputSource::Intent("/roles".into()));
                }
            }
        }
        if !unbound.is_empty() {
            out.unplanned(
                TargetKind::Rule,
                rule.id.as_str(),
                UnplannedReason::InputMissing,
                None,
                missing,
                format!(
                    "the rule applies to roles the intent does not bind to elements: {}",
                    unbound.join(", ")
                ),
            );
            continue;
        }
        // The values a size rule allows for harmonized text apply to the runs in a secondary
        // script of the contract's harmonizations. Without a planned harmonization the rule is
        // bound without them; with one, a harmonized size that was not planned is left out of
        // them. Either way the derivation's note says so (ADR-0017 §8).
        let mut kind = rule.kind.clone();
        let mut note = None;
        if let RuleKind::SizeInTokens { harmonized, .. } = &mut kind
            && let Some(h) = harmonized
        {
            if out.system.harmonizations.is_empty() {
                // No run is in a secondary script of the contract's harmonizations: there are none.
                *harmonized = None;
                let declared =
                    resolve::group(ctx, "harmonization", |c| c.harmonization.as_ref()).is_some();
                note = Some(if declared {
                    "the profile's `harmonized` values are left out: the declared harmonization was not planned (`unplanned` says why), so the contract has none, and every text run is judged against `allowed`".to_owned()
                } else {
                    "the profile's `harmonized` values are left out: the intent declares no harmonization, so no text run is in a secondary script".to_owned()
                });
            } else {
                // A harmonized size that was not planned (a role without a size) leaves out its
                // own value, not the rule: the scale still holds every other run.
                let (kept, left): (Vec<String>, Vec<String>) =
                    h.tokens.iter().cloned().partition(|t| out.has_token(t));
                if !left.is_empty() {
                    note = Some(format!(
                        "harmonized sizes not planned, left out of the rule: {}",
                        left.iter()
                            .map(|t| format!("`{t}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                    h.tokens = kept;
                    if h.tokens.is_empty() && h.scales.is_empty() {
                        *harmonized = None;
                    }
                }
            }
        }
        let (scales, tokens, grids) = references(&kind);
        let absent: Vec<String> = scales
            .iter()
            .filter(|s| !out.has_scale(s))
            .map(|s| format!("scale `{s}`"))
            .chain(
                tokens
                    .iter()
                    .filter(|t| !out.has_token(t))
                    .map(|t| format!("token `{t}`")),
            )
            .chain(
                grids
                    .iter()
                    .filter(|g| !out.has_grid(g))
                    .map(|g| format!("grid `{g}`")),
            )
            .collect();
        if !absent.is_empty() {
            out.unplanned(
                TargetKind::Rule,
                rule.id.as_str(),
                UnplannedReason::DependsOnUnplanned,
                None,
                Vec::new(),
                format!(
                    "the rule refers to values that were not planned: {}",
                    absent.join(", ")
                ),
            );
            continue;
        }
        let mut inputs = vec![Input::new(
            "rule",
            rule.id.as_str(),
            InputSource::Profile(format!("/rules/{j}/id")),
        )];
        for (role, select, from) in selects {
            inputs.push(Input::new(format!("select.{role}"), select, from));
        }
        let provenance = out.derive(format!("rule.{}", rule.id), RULE_BINDING, inputs);
        if note.is_some() {
            out.annotate(&provenance, Vec::new(), note);
        }
        out.rules.push(Rule {
            id: RuleId(rule.id.as_str().to_owned()),
            applies_to: rule.applies_to.clone(),
            kind,
            tolerance: rule.tolerance.clone(),
            severity: rule.severity,
            description: rule.description.clone(),
            provenance,
        });
    }
}
