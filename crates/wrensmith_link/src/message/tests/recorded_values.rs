// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The messages about types and their values, for `recorded.rs`.

use super::super::{
    ChoiceInfo, DescribeTypes, DescribedTypes, FieldInfo, LeftOutPart, PartFrom, PartNow,
    ReadValues, ThingNumber, ThingValues, TypeInfo, ValueKind, ValueLimits, ValueNow, WhyLeftOut,
    WhyLocked,
};
use super::read_as;
use super::recorded::{Sample, path, question, sample};
use crate::wire::Kind;

const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

pub(super) fn samples() -> Vec<Sample> {
    vec![
        question(DescribeTypes {
            types: vec![TRANSFORM.into()],
        }),
        question(ReadValues {
            scene: path("assets/village.bsn"),
            version: 3,
            thing: ThingNumber(7),
        }),
        sample("described_types", Kind::Answer, &types()),
        sample("thing_values", Kind::Answer, &values()),
    ]
}

/// What a later version can say about values. It knows more of each choice, with and without something inside.
mod tomorrow {
    use serde::Serialize;

    #[derive(Serialize)]
    #[serde(rename_all = "snake_case")]
    pub(super) enum Value {
        One(&'static str),
        Fields(Vec<Self>),
        Curve {
            points: Vec<(f32, f32)>,
            name: Option<&'static str>,
        },
        Empty,
        Locked {
            why: Why,
            text: &'static str,
        },
    }

    #[derive(Serialize)]
    #[serde(rename_all = "snake_case")]
    pub(super) enum Why {
        TooOld { version: u8 },
    }

    #[derive(Serialize)]
    #[serde(rename_all = "snake_case")]
    pub(super) enum From {
        AddOn { name: &'static str },
    }

    #[derive(Serialize)]
    pub(super) struct Part {
        pub(super) name: &'static str,
        pub(super) from: From,
        pub(super) value: Value,
    }

    #[derive(Serialize)]
    pub(super) struct Values {
        pub(super) parts: Vec<Part>,
        pub(super) left_out: Vec<u8>,
        pub(super) misfits: Vec<u8>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "snake_case")]
    pub(super) enum Kind {
        Curve { of: &'static str },
        YesNo,
    }

    #[derive(Serialize)]
    pub(super) struct Type {
        pub(super) name: &'static str,
        pub(super) kind: Kind,
    }
}

/// One new kind costs only its own value, and everything around it is read.
#[test]
fn an_old_app_reads_what_it_knows_of_newer_values() {
    use tomorrow::{From, Kind, Part, Type, Value, Values, Why};

    let points = vec![(0.0, 1.0)];
    let value = Value::Fields(vec![
        Value::One("1.5"),
        Value::Curve { points, name: None },
        Value::Empty,
        Value::Locked {
            why: Why::TooOld { version: 2 },
            text: "x",
        },
        Value::One("true"),
    ]);
    let from = From::AddOn { name: "fog" };
    let (name, left_out) = ("village::House", vec![]);
    let parts = vec![Part { name, from, value }];
    let misfits = vec![];
    let read: ThingValues = read_as(&Values {
        parts,
        left_out,
        misfits,
    })
    .expect("the rest");
    assert_eq!(read.parts[0].from, PartFrom::Program);
    let locked = ValueNow::Locked {
        why: WhyLocked::Unknown,
        text: "x".into(),
    };
    let known = vec![
        ValueNow::One("1.5".into()),
        ValueNow::Unknown,
        ValueNow::Unknown,
        locked,
        ValueNow::One("true".into()),
    ];
    assert_eq!(read.parts[0].value, ValueNow::Fields(known));
    let types = [Kind::Curve { of: "f32" }, Kind::YesNo].map(|kind| Type { name, kind });
    let read: Vec<TypeInfo> = read_as(&types.as_slice()).expect("the rest");
    assert_eq!(read[0].kind, ValueKind::Other);
    assert_eq!(read[1].kind, ValueKind::YesNo);
}

fn field(name: Option<&str>, of: &str) -> FieldInfo {
    FieldInfo {
        name: name.map(Into::into),
        of: of.into(),
        limits: ValueLimits {
            least: Some("0.0".into()),
            most: Some("1.0".into()),
            below: None,
        },
        help: Some("How wide it is.".into()),
    }
}

/// One type of each kind.
fn types() -> DescribedTypes {
    let of = || "village::Size".into();
    let whole = ValueLimits {
        least: Some("0".into()),
        most: Some("255".into()),
        below: Some("256".into()),
    };
    let choice = ChoiceInfo {
        name: "Round".into(),
        fields: vec![field(Some("radius"), "f32")],
        help: Some("As a circle.".into()),
    };
    let kinds = [
        ValueKind::YesNo,
        ValueKind::Whole(whole),
        ValueKind::Fraction,
        ValueKind::Letter,
        ValueKind::Text,
        ValueKind::Time,
        ValueKind::Thing,
        ValueKind::File { of: Some(of()) },
        ValueKind::Range {
            of: "f32".into(),
            with_end: true,
        },
        ValueKind::Fields {
            fields: vec![field(Some("width"), "f32"), field(None, "u8")],
        },
        ValueKind::Choices {
            choices: vec![choice],
        },
        ValueKind::Optional { of: of() },
        ValueKind::List { of: of() },
        ValueKind::Pairs {
            name: "u8".into(),
            value: of(),
        },
        ValueKind::Other,
    ];
    let types = kinds.into_iter().map(|kind| TypeInfo {
        name: of(),
        kind,
        start: Some(ValueNow::One("1.0".into())),
        help: Some("How large it is.".into()),
    });
    DescribedTypes {
        types: types.collect(),
        left: vec!["village::Roof".into()],
    }
}

/// One value of each kind.
fn values() -> ThingValues {
    let locked = [
        WhyLocked::NoText,
        WhyLocked::NoNumber,
        WhyLocked::MadeByGame,
        WhyLocked::TooMuch,
        WhyLocked::Unknown,
    ];
    let locked = locked.into_iter().map(|why| ValueNow::Locked {
        why,
        text: "NaN".into(),
    });
    let mut all = vec![
        ValueNow::One("1.5".into()),
        ValueNow::Fields(vec![]),
        ValueNow::Choice {
            name: "Some".into(),
            values: vec![ValueNow::One("true".into())],
        },
        ValueNow::Thing(Some(ThingNumber(300))),
        ValueNow::Thing(None),
        ValueNow::Many(3),
        ValueNow::Unknown,
    ];
    all.extend(locked);
    let froms = [
        PartFrom::File,
        PartFrom::OtherScene,
        PartFrom::Parts(vec![TRANSFORM.into()]),
        PartFrom::Program,
    ];
    let parts = froms.into_iter().map(|from| PartNow {
        name: TRANSFORM.into(),
        from,
        value: ValueNow::Fields(all.clone()),
    });
    let left_out = [
        WhyLeftOut::UnknownType,
        WhyLeftOut::NoPart,
        WhyLeftOut::Template,
        WhyLeftOut::Unknown,
    ];
    let left_out = left_out.into_iter().map(|why| LeftOutPart {
        name: "village::House".into(),
        why,
    });
    ThingValues {
        parts: parts.collect(),
        left_out: left_out.collect(),
        misfits: vec!["`village::Size.width`: the type has no such field".into()],
    }
}
