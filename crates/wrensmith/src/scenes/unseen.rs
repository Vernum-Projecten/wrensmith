// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line at the bottom of the inspector that says why nobody can see the chosen thing, or move it, with a button that repairs it.

use std::path::Path;

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::v_flex;
use gpui_kit::{
    App, AsyncApp, ClickEvent, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, relative,
};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{
    EditScene, HandleTool, NamedThing, PathInProject, ReadThing, SceneAuthor, SceneCommand,
    SceneEdit, ThingNumber, WhyUnseen,
};
use wrensmith_project::{Foreign, scenes};

use super::open::OpenScenes;
use super::report::{Change, Changes};
use super::{add, reasons};
use crate::engine::{Apart, Engine};
use crate::language::Text;
use crate::messages::{self, Topic};
use crate::panels::documents::Open;
use crate::pieces::{button_with_icon, line};
use crate::project::Project;
use crate::window::reading;

const VISIBILITY: &str = "bevy_camera::visibility::Visibility";
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// What the button does.
#[derive(Clone, Debug)]
enum Repair {
    Edit(SceneEdit),
    /// Adds a part from the file with our shapes, which comes into the project when it is not there.
    Shape(SceneEdit),
    Look,
    ShowProblems,
    /// Lets a thing of the scene show again.
    Show(ThingNumber),
    /// Shows what a person hid while they work. That is no edit of the scene.
    ShowHere(ThingNumber),
}

pub(crate) struct Unseen {
    project: Entity<Project>,
    engine: Entity<Engine>,
    /// Gets the focus when the button goes.
    focus: FocusHandle,
    /// Words that are long scroll.
    scroll: ScrollHandle,
    /// Where the line stands.
    place: ScrollHandle,
    _changes: Subscription,
}

impl Unseen {
    pub(crate) fn new(
        project: Entity<Project>,
        focus: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let engine = project.read(cx).engine().clone();
        Self {
            _changes: cx.observe(&engine, |_, _, cx| cx.notify()),
            project,
            engine,
            focus,
            scroll: ScrollHandle::new(),
            place: ScrollHandle::new(),
        }
    }

    fn repair(
        &self,
        scene: &PathInProject,
        repair: &Repair,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        let question = |edit: &SceneEdit| edit_of(scene.clone(), edit.clone());
        let scenes = self.engine.read(cx).scenes().clone();
        match repair {
            Repair::ShowHere(thing) => self.engine.update(cx, |engine, cx| {
                // Before its first answer, a second click would hide it again.
                if engine.has_one_apart(scene, &[*thing], Apart::Hidden) {
                    engine.turn_apart(scene, vec![*thing], Apart::Hidden, cx);
                }
            }),
            Repair::Look => {
                self.engine.update(cx, Engine::look_at_selection);
            }
            Repair::ShowProblems => {
                let tab = "problems".into();
                window.dispatch_action(Box::new(Open { tab }), cx);
            }
            Repair::Show(thing) => {
                let things = vec![*thing];
                let read = ReadThing {
                    scene: scene.clone(),
                    thing: *thing,
                };
                let Some(content) = scenes.read(cx).ask(read) else {
                    return;
                };
                let change = Change::begin(&self.project, scene, Changes::Repair, cx);
                let scene = scene.clone();
                cx.spawn(async move |_, cx| {
                    let went = match content.answer().await {
                        Ok(content) => {
                            let mut parts = content.parts.iter();
                            let is_here =
                                parts.any(|part| part.key.as_str().starts_with(VISIBILITY));
                            // Another scene can say it too, and this file goes over that.
                            let edit = if is_here {
                                let part = VISIBILITY.into();
                                SceneEdit::RemovePart { things, part }
                            } else {
                                let part = format!("{VISIBILITY}::Inherited").into();
                                SceneEdit::AddPart { things, part }
                            };
                            ask(&scenes, edit_of(scene, edit), cx).await
                        }
                        Err(error) => said(Err(error)),
                    };
                    cx.update(|cx| tell(change, went, cx));
                })
                .detach();
            }
            Repair::Edit(edit) => {
                let question = question(edit);
                scenes.update(cx, |scenes, cx| scenes.change(question, cx));
            }
            Repair::Shape(edit) => {
                let (question, project) = (question(edit), self.project.downgrade());
                let change = Change::begin(&self.project, scene, Changes::Repair, cx);
                cx.spawn(async move |_, cx| {
                    let went = match add::bring_shapes(&project, &change, cx).await {
                        Ok(()) => ask(&scenes, question, cx).await,
                        Err(why) => Err(why.into()),
                    };
                    cx.update(|cx| tell(change, went, cx));
                })
                .detach();
            }
        }
    }
}

impl Unseen {
    /// Returns the height of the line, when it was there at the last look.
    pub(crate) fn height(&self) -> Pixels {
        self.place.bounds().size.height
    }

    /// Returns the line, when there is something to say.
    pub(crate) fn line(&self, window: &Window, cx: &Context<Self>) -> Option<impl IntoElement> {
        let engine = self.engine.read(cx);
        let scene = engine.scene_in_view()?.clone();
        let selected = *engine.selected(&scene).last()?;
        let why = engine.unseen();
        let (words, (icon, name), repair) =
            if engine.has_one_apart(&scene, &[selected], Apart::Hidden) {
                let show = (IconName::Eye, Text::new("unseen.show"));
                let words = Text::new("unseen.hidden_here").into();
                (words, show, Repair::ShowHere(selected))
            } else {
                // Many things need no place, such as the rules of a game. It counts when somebody wants to move one.
                let moves = !matches!(engine.tools().tool, None | Some(HandleTool::Select));
                told(
                    selected,
                    why.filter(|why| moves || !matches!(why, WhyUnseen::NoPlace { .. }))?,
                )
            };
        let another = match (&repair, why) {
            (Repair::ShowProblems, Some(WhyUnseen::File { file: Some(file) }))
                if scenes::is_model(Path::new(file.as_str())) =>
            {
                let (scene, file) = (scene.clone(), file.clone());
                let (icon, name) = (IconName::Box, Text::new("unseen.another"));
                let button = button_with_icon("another-file", icon, name, cx);
                Some(button.on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    let scene = scene.clone();
                    add::choose_another(&this.project, scene, selected, &file, window, cx);
                })))
            }
            _ => None,
        };
        let act = cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.repair(&scene, &repair, window, cx);
        });
        let button = button_with_icon("repair-unseen", icon, name, cx).on_click(act);
        let mark = if matches!(why, Some(WhyUnseen::NoPlace { .. })) {
            IconName::TriangleAlert
        } else {
            IconName::EyeOff
        };
        let line = line(
            "unseen",
            (cx.theme().warning, mark),
            LiveRegion::new("why", words),
            &self.scroll,
            another.into_iter().chain([button]),
            window,
            cx,
        );
        // The values above it stay in sight. A longer line scrolls with its buttons.
        let whole = v_flex()
            .id("unseen-place")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.place)
            .child(div().w_full().flex_shrink_0().child(line));
        let place = v_flex()
            .relative()
            .flex_shrink_0()
            .max_h(relative(0.5))
            .child(whole)
            .vertical_scrollbar(&self.place);
        Some(reading::scrolls_with_keys(place, &self.place))
    }
}

/// Asks for an edit, and returns why it did not work.
async fn ask(
    scenes: &Entity<OpenScenes>,
    question: EditScene,
    cx: &AsyncApp,
) -> Result<(), SharedString> {
    let asked = scenes.read_with(cx, |scenes, _| scenes.ask(question));
    match asked {
        Some(asked) => said(asked.answer().await.map(|_| ())),
        None => Ok(()),
    }
}

/// Nobody waits for an answer any more when the project closed.
fn said(answer: Result<(), DeskError>) -> Result<(), SharedString> {
    match answer {
        Ok(()) | Err(DeskError::OtherProject | DeskError::Closed) => Ok(()),
        Err(error) => Err(reasons::not_changed(&error)),
    }
}

fn tell(change: Change, went: Result<(), SharedString>, cx: &mut App) {
    change.end(went.clone(), cx);
    match went {
        Ok(()) => messages::withdraw(Topic::NotChanged, cx),
        Err(why) => reasons::say_not_changed(why, cx),
    }
}

pub(super) fn edit_of(scene: PathInProject, edit: SceneEdit) -> EditScene {
    EditScene {
        scene,
        command: SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture: None,
        },
    }
}

/// Returns the words, the button and what it does.
fn told(selected: ThingNumber, why: &WhyUnseen) -> (SharedString, (IconName, Text), Repair) {
    // It is the thing itself, or one that it is in.
    let of = |by: &NamedThing, itself: Text, other: Text| {
        if by.thing == selected {
            return itself.into();
        }
        let name = by.name.as_ref().map_or_else(
            || SharedString::from(Text::new("unseen.something")),
            |name| Foreign::<String>::from(name.as_str()).to_string().into(),
        );
        other.with(&[("name", &name)])
    };
    let things = vec![selected];
    match why {
        WhyUnseen::Hidden { by } => (
            of(
                by,
                Text::new("unseen.hidden"),
                Text::new("unseen.hidden_by"),
            ),
            (IconName::Eye, Text::new("unseen.show")),
            Repair::Show(by.thing),
        ),
        WhyUnseen::NoSize { by } => (
            of(
                by,
                Text::new("unseen.no_size"),
                Text::new("unseen.no_size_by"),
            ),
            (IconName::MoveDiagonal, Text::new("unseen.usual_size")),
            // Another scene can have the 0, so leaving the value out is not enough.
            Repair::Edit(SceneEdit::SetValue {
                things: vec![by.thing],
                part: TRANSFORM.into(),
                field: "scale".into(),
                value: "glam::Vec3 { x: 1.0, y: 1.0, z: 1.0 }".into(),
            }),
        ),
        WhyUnseen::NoMesh {} => (
            Text::new("unseen.no_mesh").into(),
            (IconName::Box, Text::new("unseen.give_cube")),
            Repair::Shape(SceneEdit::AddPart {
                things,
                part: add::cube().into(),
            }),
        ),
        WhyUnseen::NoMaterial {} => (
            Text::new("unseen.no_material").into(),
            (IconName::Palette, Text::new("unseen.give_material")),
            Repair::Shape(SceneEdit::AddPart {
                things,
                part: add::material().into(),
            }),
        ),
        WhyUnseen::OutOfView {} => (
            Text::new("unseen.out_of_view").into(),
            (IconName::Focus, Text::new("unseen.look")),
            Repair::Look,
        ),
        WhyUnseen::TooFar {} => (
            Text::new("unseen.too_far").into(),
            (IconName::Focus, Text::new("unseen.look")),
            Repair::Look,
        ),
        WhyUnseen::File { file } => (
            file.as_ref().map_or_else(
                || Text::new("unseen.some_file").into(),
                |file| {
                    let file = Foreign::<String>::from(file.as_str()).to_string();
                    Text::new("unseen.file").with(&[("file", &file)])
                },
            ),
            (IconName::ListChecks, Text::new("unseen.show_problems")),
            Repair::ShowProblems,
        ),
        WhyUnseen::NoPlace { by } => (
            of(
                by,
                Text::new("unseen.no_place"),
                Text::new("unseen.no_place_by"),
            ),
            (IconName::Move, Text::new("unseen.give_place")),
            Repair::Edit(SceneEdit::AddPart {
                things: vec![by.thing],
                part: TRANSFORM.into(),
            }),
        ),
        // A newer engine can have one that this app does not know.
        _ => (
            Text::new("unseen.some_reason").into(),
            (IconName::Focus, Text::new("unseen.look")),
            Repair::Look,
        ),
    }
}
