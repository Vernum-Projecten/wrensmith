// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the engine has to say about a scene and its files, in the words of the app.

use gpui_kit::SharedString;
use wrensmith_link::message::{self, Reason, ReasonCode};
use wrensmith_project::Foreign;

use crate::engine::Problem;
use crate::language::Text;

/// Says a problem in plain words.
pub(crate) fn told(problem: &Problem) -> SharedString {
    words(problem.reason.as_ref(), &problem.text).into()
}

/// Says a reason in plain words. A newer engine can have one that this app does not know, and then
/// its own words stand here.
pub(super) fn words(reason: Option<&Reason>, english: &message::Text) -> String {
    let known = reason.and_then(|reason| Some((reason, sentence(reason.code)?)));
    let Some((reason, sentence)) = known else {
        return shown(english);
    };
    let has_one = matches!(
        reason.code,
        // The values after the first one name what the sentence leaves out.
        ReasonCode::MemoryFull | ReasonCode::PictureOfWrongShape
    );
    let count = if has_one { 1 } else { reason.values.len() };
    let values: Vec<String> = reason.values.iter().take(count).map(shown).collect();
    let mut value = values.join(", ");
    if reason.more > 0 && !has_one {
        let more = u64::from(reason.more);
        value = Text::new("reason.and_more")
            .count(more, &[("names", &value)])
            .to_string();
    }
    sentence.with(&[("value", &value)]).to_string()
}

fn shown(text: &message::Text) -> String {
    Foreign::from(text.as_str().to_owned()).to_string()
}

fn sentence(code: ReasonCode) -> Option<Text> {
    Some(match code {
        ReasonCode::FileMissing => Text::new("reason.file_missing"),
        ReasonCode::FileOutside => Text::new("reason.file_outside"),
        ReasonCode::FileTooLarge => Text::new("reason.file_too_large"),
        ReasonCode::FileRefused => Text::new("reason.file_refused"),
        ReasonCode::FileBroken => Text::new("reason.file_broken"),
        ReasonCode::FileOfUnknownKind => Text::new("reason.file_of_unknown_kind"),
        ReasonCode::PartMissing => Text::new("reason.part_missing"),
        ReasonCode::ModelTooDeep => Text::new("reason.model_too_deep"),
        ReasonCode::ModelNotATree => Text::new("reason.model_not_a_tree"),
        ReasonCode::ModelTooLarge => Text::new("reason.model_too_large"),
        ReasonCode::PictureTooLarge => Text::new("reason.picture_too_large"),
        ReasonCode::PictureTooLong => Text::new("reason.picture_too_long"),
        ReasonCode::PictureOfWrongShape => Text::new("reason.picture_of_wrong_shape"),
        ReasonCode::FileTakesLong => Text::new("reason.file_takes_long"),
        ReasonCode::FileNeverEnds => Text::new("reason.file_never_ends"),
        ReasonCode::WorldOfBevy => Text::new("reason.world_of_bevy"),
        ReasonCode::NotAFile => Text::new("reason.not_a_file"),
        ReasonCode::NotAScene => Text::new("reason.not_a_scene"),
        ReasonCode::NotUtf8 => Text::new("reason.not_utf8"),
        ReasonCode::SceneTooDeep => Text::new("reason.scene_too_deep"),
        ReasonCode::SceneTooLarge => Text::new("reason.scene_too_large"),
        ReasonCode::WrongSign => Text::new("reason.wrong_sign"),
        ReasonCode::EndsTooEarly => Text::new("reason.ends_too_early"),
        ReasonCode::SceneBroken => Text::new("reason.scene_broken"),
        ReasonCode::UnknownComponents => Text::new("reason.unknown_components"),
        ReasonCode::NotComponents => Text::new("reason.not_components"),
        ReasonCode::Templates => Text::new("reason.templates"),
        ReasonCode::OtherScenes => Text::new("reason.other_scenes"),
        ReasonCode::ValueRefused => Text::new("reason.value_refused"),
        ReasonCode::TextTooLarge => Text::new("reason.text_too_large"),
        ReasonCode::OtherRelationships => Text::new("reason.other_relationships"),
        ReasonCode::WouldGetLost => Text::new("reason.would_get_lost"),
        ReasonCode::NoMemoryForFile => Text::new("reason.no_memory_for_file"),
        ReasonCode::MoreProblems => Text::new("reason.more_problems"),
        ReasonCode::SecondWindow => Text::new("reason.second_window"),
        ReasonCode::DrawnByTheProcessor => Text::new("reason.drawn_by_the_processor"),
        ReasonCode::EngineBroke => Text::new("reason.engine_broke"),
        ReasonCode::MemoryFull => Text::new("reason.memory_full"),
        ReasonCode::GraphicsLost => Text::new("reason.graphics_lost"),
        ReasonCode::GraphicsHang => Text::new("reason.graphics_hang"),
        ReasonCode::GraphicsMemoryFull => Text::new("reason.graphics_memory_full"),
        ReasonCode::GraphicsFailed => Text::new("reason.graphics_failed"),
        ReasonCode::SystemRefused => Text::new("reason.system_refused"),
        _ => return None,
    })
}
