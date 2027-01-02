// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The messages about types and their values, for `recorded.rs`.

use super::super::{
    ChoiceInfo, DescribeTypes, DescribedTypes, DrawSmallPicture, FieldInfo, LeftOutPart, PartFrom,
    PartNow, ReadValues, Reason, ReasonCode, Refusal, SmallPicture, ThingNumber, ThingValues,
    TypeInfo, ValueKind, ValueLimits, ValueNow, WhyLeftOut, WhyLocked,
};
use super::recorded::{Sample, path, question, sample, text};
use crate::wire::Kind;

const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

pub(super) fn samples() -> Vec<Sample> {
    let no_picture = Refusal::NoPicture {
        problem: text("The model shows nothing."),
        reason: Some(Reason::new(ReasonCode::NothingToSee)),
    };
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
        question(DrawSmallPicture {
            file: path("assets/models/hut.glb"),
            side: 112,
        }),
        sample("small_picture", Kind::Answer, &small_picture()),
        sample("no_picture", Kind::Refusal, &no_picture),
    ]
}

fn small_picture() -> SmallPicture {
    SmallPicture {
        png: vec![137, 80, 78, 71].into(),
        files: vec![
            path("assets/models/hut.glb"),
            path("assets/models/wood.png"),
        ],
    }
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
        without_file: (from == PartFrom::File).then_some(PartFrom::OtherScene),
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
