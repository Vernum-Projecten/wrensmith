// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What has to be switched on before a piece of the source is there.

use std::collections::BTreeSet;

use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, ExprLit, Lit, Meta, Token};

/// The features of its own crate that a piece of source asks for.
#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum Gate {
    /// It is always there. A system or a target counts as that too.
    #[default]
    Open,
    /// It needs this feature.
    Feature(String),
    /// It needs all of them.
    All(Vec<Self>),
    /// One of them is enough.
    Any(Vec<Self>),
    /// It is there without this.
    Not(Box<Self>),
}

impl Gate {
    /// Reads every `#[cfg(...)]` of an item.
    pub fn of(attributes: &[Attribute]) -> Self {
        let cfg = attributes.iter().filter(|it| it.path().is_ident("cfg"));
        cfg.filter_map(|it| it.parse_args::<Meta>().ok())
            .map(|it| Self::read(&it))
            .fold(Self::Open, Self::and)
    }

    fn read(meta: &Meta) -> Self {
        match meta {
            Meta::NameValue(it) if it.path.is_ident("feature") => match &it.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(name),
                    ..
                }) => Self::Feature(name.value()),
                _ => Self::Open,
            },
            Meta::List(it) => {
                let inside = it.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated);
                let inside: Vec<Self> = inside.iter().flatten().map(Self::read).collect();
                if it.path.is_ident("all") {
                    inside.into_iter().fold(Self::Open, Self::and)
                } else if it.path.is_ident("any") {
                    inside.into_iter().reduce(Self::or).unwrap_or_default()
                } else if it.path.is_ident("not") {
                    match inside.into_iter().next() {
                        Some(Self::Open) | None => Self::Open,
                        Some(it) => Self::Not(Box::new(it)),
                    }
                } else {
                    Self::Open
                }
            }
            _ => Self::Open,
        }
    }

    /// Asks for both.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Open, it) | (it, Self::Open) => it,
            (one, other) if one == other => one,
            (Self::All(mut all), it) => {
                all.push(it);
                Self::All(all)
            }
            (one, other) => Self::All(vec![one, other]),
        }
    }

    /// Asks for one of them.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Open, _) | (_, Self::Open) => Self::Open,
            (one, other) if one == other => one,
            (Self::Any(mut any), it) => {
                any.push(it);
                Self::Any(any)
            }
            (one, other) => Self::Any(vec![one, other]),
        }
    }

    /// Says whether it is there with these features of its crate.
    pub fn is_open(&self, on: &BTreeSet<String>) -> bool {
        match self {
            Self::Open => true,
            Self::Feature(it) => on.contains(it),
            Self::All(all) => all.iter().all(|it| it.is_open(on)),
            Self::Any(any) => any.iter().any(|it| it.is_open(on)),
            Self::Not(it) => !it.is_open(on),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Gate;

    #[test]
    fn a_gate_opens_with_its_features() {
        let gate = |text: &str| {
            let item: syn::ItemStruct = syn::parse_str(&format!("{text} struct A;")).unwrap();
            Gate::of(&item.attrs)
        };
        let is_open = |text: &str, on: &[&str]| {
            gate(text).is_open(&on.iter().map(ToString::to_string).collect())
        };
        assert_eq!(gate("#[cfg(unix)] #[derive(Debug)]"), Gate::Open);
        let both = r#"#[cfg(feature = "a")] #[cfg(any(feature = "b", feature = "c"))]"#;
        assert!(is_open(both, &["a", "c"]));
        assert!(!is_open(both, &["a"]));
        assert!(!is_open(both, &["b", "c"]));
        let without = r#"#[cfg(all(feature = "a", not(feature = "b"), unix))]"#;
        assert!(is_open(without, &["a"]));
        assert!(!is_open(without, &["a", "b"]));
        assert!(is_open(r#"#[cfg(any(feature = "a", windows))]"#, &[]));
    }
}
