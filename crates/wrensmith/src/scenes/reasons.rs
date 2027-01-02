// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the engine has to say about a scene and its files, in the words of the app.

use std::rc::Rc;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, SharedString};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{self, Reason, ReasonCode, Refusal, SceneEdited};
use wrensmith_project::Foreign;

use super::circle;
use crate::engine::Problem;
use crate::language::Text;
use crate::messages::{self, Message, Topic};

/// Says a problem in plain words.
pub(crate) fn told(problem: &Problem) -> SharedString {
    let reason = problem.reason.as_ref();
    if let Some(reason) = reason.filter(|it| it.code == ReasonCode::ScenesInCircle) {
        return circle::words(reason, problem.file.as_ref());
    }
    words(reason, &problem.text).into()
}

/// Returns the path of a file that has no place in the project, as the scene has it.
pub(crate) fn path_outside(problem: &Problem) -> Option<&str> {
    let reason = problem.reason.as_ref().filter(|_| problem.file.is_none())?;
    let place = match reason.code {
        ReasonCode::FileMissing | ReasonCode::FileOutside | ReasonCode::FileOfUnknownKind => 0,
        // Before it stands what went wrong.
        ReasonCode::FileRefused | ReasonCode::FileBroken => 1,
        _ => return None,
    };
    Some(reason.values.get(place)?.as_str())
}

/// Says why a scene did not take an edit.
pub(crate) fn not_changed(error: &DeskError) -> SharedString {
    tracing::warn!(%error, "a scene did not change");
    match error {
        DeskError::Refused(Refusal::EditRefused {
            problem, reason, ..
        }) => words(reason.as_ref(), problem).into(),
        _ => Text::new("scene.not_changed.try_again").into(),
    }
}

/// Says it in the corner, for an edit that has no place of its own on the screen.
pub(crate) fn tell_not_changed(error: &DeskError, cx: &mut App) {
    // Nobody waits for it any more.
    if matches!(error, DeskError::OtherProject | DeskError::Closed) {
        return;
    }
    say_not_changed(not_changed(error), cx);
}

/// Nobody knows what the person clicked on.
pub(crate) const CLICK_UNCLEAR: Text = Text::new("scene.not_changed.click_unclear");

/// What came before a key took too long.
pub(crate) const TOO_SLOW: Text = Text::new("scene.not_changed.try_again");

/// Returns why something did not change, for the question before something closes. What the corner advises only works after
/// Cancel.
pub(crate) fn in_the_question(why: &SharedString) -> SharedString {
    if *why == SharedString::from(TOO_SLOW) {
        Text::new("unsaved.change_not_taken").into()
    } else {
        Text::new("unsaved.did_not_work").with(&[("reason", why)])
    }
}

/// Says in the corner why nothing was changed.
pub(crate) fn say_not_changed(why: SharedString, cx: &mut App) {
    let message = Message {
        topic: Topic::NotChanged,
        kind: NotificationType::Error,
        title: messages::words(Text::new("scene.not_changed.title")),
        lines: vec![Rc::new(move || why.clone())],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

/// Says in the corner what came out of a change in another way than a person expects.
pub(super) fn say_changed(edited: &SceneEdited, cx: &mut App) {
    let Some(what) = notes(edited) else {
        return;
    };
    let message = Message {
        // The next change takes it away.
        topic: Topic::NotChanged,
        kind: NotificationType::Info,
        title: Rc::new(move || what.clone()),
        lines: Vec::new(),
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

/// Says what came out of a change in another way than a person expects.
pub(crate) fn notes(edited: &SceneEdited) -> Option<SharedString> {
    // The inspector says that a component does nothing. Only an agent needs it here.
    let all = edited.notes.iter();
    let all = all.filter(|note| note.code != ReasonCode::Misplaced);
    let all: Vec<_> = all
        .map(|note| words(Some(note), &message::Text::shortened("")))
        .collect();
    (!all.is_empty()).then(|| all.join(" ").into())
}

/// Says a reason in plain words. A newer engine can have one that this app does not know, and then
/// its own words stand here.
pub(crate) fn words(reason: Option<&Reason>, english: &message::Text) -> String {
    let known = reason.and_then(|reason| Some((reason, sentence_of(reason)?)));
    let Some((reason, sentence)) = known else {
        return shown(english);
    };
    let has_one = matches!(
        reason.code,
        // The values after the first one name what the sentence leaves out.
        ReasonCode::MemoryFull
            | ReasonCode::ModelTooManyParts
            | ReasonCode::PictureOfWrongShape
            | ReasonCode::FileRefused
            | ReasonCode::FileBroken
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

fn sentence_of(reason: &Reason) -> Option<Text> {
    let needs = reason.values.get(1).map(message::Text::as_str);
    let has_names = || reason.values.iter().all(|name| !name.as_str().is_empty());
    match (reason.code, needs) {
        (ReasonCode::GotTransform, _) if !has_names() => {
            Some(Text::new("reason.what_is_around_got_transform"))
        }
        (ReasonCode::ThingWithoutPlace, _) if reason.values.is_empty() => {
            Some(Text::new("reason.one_without_place"))
        }
        (ReasonCode::GotTransform, Some(_)) => Some(Text::new("reason.several_got_transform")),
        (ReasonCode::PictureOfWrongShape, Some("cube")) => {
            Some(Text::new("reason.picture_without_six_sides"))
        }
        (code, _) => sentence(code),
    }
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
        ReasonCode::ModelTooManyParts => Text::new("reason.model_too_many_parts"),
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
        ReasonCode::TooManyValues => Text::new("reason.too_many_values"),
        ReasonCode::WrongSign => Text::new("reason.wrong_sign"),
        ReasonCode::EndsTooEarly => Text::new("reason.ends_too_early"),
        ReasonCode::SceneBroken => Text::new("reason.scene_broken"),
        ReasonCode::UnknownComponents => Text::new("reason.unknown_components"),
        ReasonCode::NotComponents => Text::new("reason.not_components"),
        ReasonCode::Templates => Text::new("reason.templates"),
        ReasonCode::OtherScenes => Text::new("reason.other_scenes"),
        ReasonCode::OtherSceneTooDeep => Text::new("reason.other_scene_too_deep"),
        ReasonCode::OtherSceneTooLarge => Text::new("reason.other_scene_too_large"),
        ReasonCode::OwnRelationships => Text::new("reason.own_relationships"),
        ReasonCode::ValueRefused => Text::new("reason.value_refused"),
        ReasonCode::TextTooLarge => Text::new("reason.text_too_large"),
        ReasonCode::OtherRelationships => Text::new("reason.other_relationships"),
        ReasonCode::WouldGetLost => Text::new("reason.would_get_lost"),
        ReasonCode::NoMemoryForFile => Text::new("reason.no_memory_for_file"),
        ReasonCode::MoreProblems => Text::new("reason.more_problems"),
        ReasonCode::SecondWindow => Text::new("reason.second_window"),
        ReasonCode::DrawnByTheProcessor => Text::new("reason.drawn_by_the_processor"),
        ReasonCode::WrongWithDirectX12 => Text::new("reason.wrong_with_directx_12"),
        ReasonCode::EngineBroke => Text::new("reason.engine_broke"),
        ReasonCode::MemoryFull => Text::new("reason.memory_full"),
        ReasonCode::GraphicsLost => Text::new("reason.graphics_lost"),
        ReasonCode::GraphicsHang => Text::new("reason.graphics_hang"),
        ReasonCode::GraphicsMemoryFull => Text::new("reason.graphics_memory_full"),
        ReasonCode::GraphicsFailed => Text::new("reason.graphics_failed"),
        ReasonCode::ShaderRefused => Text::new("reason.shader_refused"),
        ReasonCode::GraphicsNotOpened => Text::new("reason.graphics_not_opened"),
        ReasonCode::SystemRefused => Text::new("reason.system_refused"),
        ReasonCode::DiskFull => Text::new("reason.disk_full"),
        ReasonCode::MayNotWrite => Text::new("reason.may_not_write"),
        ReasonCode::NotWritten => Text::new("reason.not_written"),
        ReasonCode::WorkOfUnknownProject => Text::new("reason.work_of_unknown_project"),
        ReasonCode::ThingGone => Text::new("reason.thing_gone"),
        ReasonCode::PartGone => Text::new("reason.part_gone"),
        ReasonCode::PartIsThere => Text::new("reason.part_is_there"),
        ReasonCode::NoSuchValue => Text::new("reason.no_such_value"),
        ReasonCode::ValuesAroundUnknown => Text::new("reason.values_around_unknown"),
        ReasonCode::ViewHasToRun => Text::new("reason.view_has_to_run"),
        ReasonCode::ViewTooBusy => Text::new("reason.view_too_busy"),
        ReasonCode::ShapeChanged => Text::new("reason.shape_changed"),
        ReasonCode::ListNeedsLibrary => Text::new("reason.list_needs_library"),
        ReasonCode::RowChanged => Text::new("reason.row_changed"),
        ReasonCode::ListMayNeedLibrary => Text::new("reason.list_may_need_library"),
        ReasonCode::GotTransform => Text::new("reason.got_transform"),
        ReasonCode::OthersCanMove => Text::new("reason.others_can_move"),
        ReasonCode::NotAGroup => Text::new("reason.not_a_group"),
        ReasonCode::NoPlaceInside => Text::new("reason.no_place_inside"),
        ReasonCode::IntoItself => Text::new("reason.into_itself"),
        ReasonCode::SceneInItself => Text::new("reason.scene_in_itself"),
        ReasonCode::NameIsTaken => Text::new("reason.name_is_taken"),
        ReasonCode::NameIsNeeded => Text::new("reason.name_is_needed"),
        ReasonCode::NothingToSee => Text::new("reason.nothing_to_see"),
        ReasonCode::ThingWithoutPlace => Text::new("reason.thing_without_place"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::{PathInProject, Reason, ReasonCode, Text};

    use super::{path_outside, words};
    use crate::engine::Problem;

    #[test]
    fn a_picture_that_does_not_fit_says_which_one_does() {
        let reason = Reason::new(ReasonCode::PictureOfWrongShape).with("EnvironmentMapLight");
        let needs = |shape: &str| words(Some(&reason.clone().with(shape)), &Text::shortened(""));
        assert!(needs("cube").contains("the six sides of a cube"));
        assert!(!needs("flat").contains("six sides"));
    }

    #[test]
    fn a_model_that_shows_nothing_says_so_in_the_language_of_the_app() {
        let reason = Reason::new(ReasonCode::NothingToSee);
        let said = words(Some(&reason), &Text::shortened("the words of the engine"));
        assert_eq!(said, "This model shows nothing.");
    }

    #[test]
    fn a_file_without_a_place_in_the_project_has_its_path() {
        let of = |file: Option<PathInProject>, reason| {
            let (text, reason) = (Text::shortened("It is gone."), Some(reason));
            path_outside(&Problem { file, text, reason }).map(ToOwned::to_owned)
        };
        let outside = Reason::new(ReasonCode::FileOutside).with("../a.png");
        assert_eq!(of(None, outside.clone()).as_deref(), Some("../a.png"));
        let refused = Reason::new(ReasonCode::FileRefused).with("It is locked.");
        assert_eq!(of(None, refused.clone()), None);
        let refused = refused.with("../a.png");
        let said = words(Some(&refused), &Text::shortened(""));
        assert!(
            said.contains("It is locked.") && !said.contains("a.png"),
            "{said}"
        );
        assert_eq!(of(None, refused).as_deref(), Some("../a.png"));
        let file = PathInProject::try_from("assets/a.png".to_owned()).unwrap();
        assert_eq!(of(Some(file), outside), None);
    }
}
