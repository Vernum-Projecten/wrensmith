// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says when the engine does not start, or does not open a scene.

use gpui_kit::SharedString;
use wrensmith_link::message::Refusal;
use wrensmith_project::Foreign;

use super::reasons;
use crate::engine::Why;
use crate::language::Text;
use crate::project::words::trust_ended;

/// Says why a scene does not open.
pub(super) fn refusal(why: &Refusal) -> SharedString {
    match why {
        Refusal::SceneNotFound => Text::new("scene.refused.not_found").into(),
        Refusal::SceneNotReadable {
            problem,
            line,
            reason,
        } => {
            let problem = reasons::words(reason.as_ref(), problem);
            match line {
                Some(line) => Text::new("scene.refused.line")
                    .with(&[("line", &line.to_string()), ("problem", &problem)]),
                None => Text::new("scene.refused.mistake").with(&[("problem", &problem)]),
            }
        }
        _ => Text::new("scene.refused.unclear").into(),
    }
}

/// Says why the engine does not start again by itself.
pub(super) fn gave_up(why: Option<&Why>) -> SharedString {
    let Some(why) = why else {
        return Text::new("scene.gave_up.too_often").into();
    };
    match why {
        Why::NoPrograms => Text::new("build.not_started.no_programs").into(),
        Why::Missing | Why::OtherVersion => Text::new("scene.gave_up.incomplete").into(),
        Why::NoGraphics => Text::new("scene.gave_up.no_graphics").into(),
        Why::Card(problem) => reasons::told(problem),
        Why::OtherBevy { needed, found } => Text::new("scene.gave_up.other_bevy").with(&[
            ("needed", &needed.to_string()),
            ("found", &found.to_string()),
        ]),
        Why::Project => Text::new("scene.gave_up.project").into(),
        Why::Trust(why) => trust_ended(*why).into(),
        Why::SilentDisk => Text::new("scene.gave_up.silent_disk").into(),
        Why::Ended => Text::new("scene.gave_up.ended").into(),
        Why::DidNotCome => Text::new("scene.gave_up.did_not_come").into(),
        Why::HeldUp => Text::new("build.not_started.held_up").into(),
        Why::System(reason) => {
            let reason = Foreign::from(reason.clone()).to_string();
            Text::new("build.not_started.system").with(&[("reason", &reason)])
        }
    }
}
