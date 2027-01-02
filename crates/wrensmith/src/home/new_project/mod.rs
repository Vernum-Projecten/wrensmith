// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page that makes a new project. Everything on it has an answer already, so one button is
//! enough.

#[cfg(test)]
mod tests;

use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LayoutDirection, LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, SelectAll};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, Context, Div, Entity, Focusable, Hsla, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, WeakEntity, Window, actions,
    div, rems,
};
use wrensmith_project::bevy;
use wrensmith_project::create::{
    CreateError, Created, NewProject, PlaceProblem, ProjectName, Template, templates,
};

use super::ShowProjects;
use crate::language::Text;
use crate::menus::Menus;
use crate::messages;
use crate::opening;
use crate::pieces::{WithTip, button, button_with_icon, card, heading, muted, text};
use crate::projects::{self, last_place, words};
use crate::tasks;
use crate::theme::{TextSizes, edge_of_card};
use crate::window::{chooser, reading};
use crate::work::{Begin, End, Now, Running, Way};

actions!(
    wrensmith,
    [
        /// Goes back to the projects without making one.
        LeaveNewProject,
    ]
);

const CONTEXT: &str = "NewProject";

/// The name that is there before the person chose one.
const NAME: &str = "My Game";
/// The folder in the home folder that new projects go into.
///
/// It is not in "Documents", because the cloud of the system often copies that one, and a build is very large.
const FOLDER: &str = "WrensmithProjects";
/// So many numbers are tried behind that name.
const TRIES: u32 = 100;

/// What stands in the way of a new project.
#[derive(Debug)]
enum Problem {
    /// The game has no name.
    NoName,
    /// The folder cannot have its name from the game, and has none of its own.
    NoFolderName,
    Place(PlaceProblem),
    /// It is not about what the person typed.
    Other(CreateError),
}

impl From<CreateError> for Problem {
    fn from(error: CreateError) -> Self {
        match error {
            CreateError::Place(why) => Self::Place(why),
            error => Self::Other(error),
        }
    }
}

/// Lets Escape leave the page, also from a field.
pub(super) fn add_items(menus: &mut Menus) {
    menus.shortcut("escape", Box::new(LeaveNewProject), CONTEXT);
}

pub(super) struct NewProjectPage {
    templates: Vec<Template>,
    chosen: usize,
    name: Entity<InputState>,
    /// The name of the folder, for a game whose own name has no letter.
    folder_name: Entity<InputState>,
    folder: Entity<InputState>,
    wants_git: bool,
    wants_instructions: bool,
    home: Option<PathBuf>,
    /// The folder that the app or the system named, with its words in the field. The words leave
    /// out signs that nobody sees, so they are not always its path.
    named: Option<(SharedString, PathBuf)>,
    problem: Option<Problem>,
    is_making: bool,
    /// The name that the next drawing selects.
    selects: Option<Entity<InputState>>,
    /// Looks at the place that the person typed. Another one takes its place.
    checks: Task<()>,
    asks: Option<Task<()>>,
    _changes: [Subscription; 3],
}

impl NewProjectPage {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let projects = projects::the(cx);
        let projects = projects.read(cx);
        let home = projects.home().map(Path::to_owned);
        let parent = last_place(projects.recent())
            .map(Path::to_owned)
            .or_else(|| Some(home.as_ref()?.join(FOLDER)));
        let place = parent
            .as_deref()
            .map(|parent| words::folder(parent, home.as_deref()));
        let named = place.clone().zip(parent.clone());
        let name = cx.new(|cx| InputState::new(window, cx).default_value(NAME));
        let folder_name = cx.new(|cx| InputState::new(window, cx));
        let folder =
            cx.new(|cx| InputState::new(window, cx).default_value(place.unwrap_or_default()));
        // Nobody chose this name, so the page takes one that is free.
        let free = move || {
            let parent = parent?;
            let template = templates().ok()?.into_iter().next()?;
            let numbered = (2..TRIES).map(|number| format!("{NAME} {number}"));
            let mut tried = std::iter::once(NAME.to_owned()).chain(numbered);
            tried.find(|title| {
                let name = ProjectName::suggested(title);
                name.is_some_and(|name| {
                    let project = project(title, name, &parent, &template, true);
                    project.check().is_ok()
                })
            })
        };
        let free = tasks::on_own_thread("name", free, cx);
        let checks = cx.spawn_in(window, async move |this, cx| {
            let free = free.await;
            // Fails when the person left the page.
            drop(this.update_in(cx, |this, window, cx| {
                if let Some(free) = free.filter(|_| this.name.read(cx).value() == NAME) {
                    this.name
                        .update(cx, |name, cx| name.set_value(free, window, cx));
                    this.selects = Some(this.name.clone());
                }
                this.check(cx);
            }));
        });
        Self {
            templates: templates().unwrap_or_else(|error| {
                tracing::error!(%error, "a template of the app is broken");
                Vec::new()
            }),
            chosen: 0,
            _changes: [
                cx.subscribe(&name, Self::changed),
                cx.subscribe(&folder_name, Self::changed),
                cx.subscribe(&folder, Self::changed),
            ],
            name,
            folder_name,
            folder,
            wants_git: true,
            wants_instructions: true,
            home,
            named,
            problem: None,
            is_making: false,
            selects: None,
            checks,
            asks: None,
        }
    }

    fn changed(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.check(cx);
        }
    }

    pub(super) fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.name.focus_handle(cx).focus(window, cx);
        self.selects = Some(self.name.clone());
        cx.notify();
    }

    /// Returns what people call the game.
    fn title(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_owned()
    }

    /// Says whether nothing of the name of the game can be in the name of a folder.
    fn needs_folder_name(&self, cx: &App) -> bool {
        let title = self.title(cx);
        !title.is_empty() && ProjectName::suggested(&title).is_none()
    }

    /// Returns the name of the folder and the package.
    fn project_name(&self, cx: &App) -> Result<ProjectName, Problem> {
        let title = self.title(cx);
        if title.is_empty() {
            return Err(Problem::NoName);
        }
        ProjectName::suggested(&title)
            .or_else(|| ProjectName::suggested(&self.folder_name.read(cx).value()))
            .ok_or(Problem::NoFolderName)
    }

    fn parent(&self, cx: &App) -> PathBuf {
        let text = self.folder.read(cx).value();
        let named = self.named.as_ref().and_then(|(words, folder)| {
            let rest = text.trim().strip_prefix(words.as_ref())?;
            let inside = rest.strip_prefix(['/', MAIN_SEPARATOR]);
            // A person can write a folder behind it.
            (rest.is_empty() || inside.is_some()).then(|| match inside.unwrap_or_default() {
                "" => folder.clone(),
                inside => folder.join(inside),
            })
        });
        named.unwrap_or_else(|| words::typed(&text, self.home.as_deref()))
    }

    /// Finds out what is in the way of what the person typed.
    fn check(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let name = match self.project_name(cx) {
            Ok(name) => name,
            Err(why) => {
                self.problem = Some(why);
                self.checks = Task::ready(());
                return;
            }
        };
        if matches!(self.problem, Some(Problem::NoName | Problem::NoFolderName)) {
            self.problem = None;
        }
        let (title, parent) = (self.title(cx), self.parent(cx));
        let template = self.templates.get(self.chosen).cloned();
        let check = move || {
            let template = template?;
            project(&title, name, &parent, &template, true)
                .check()
                .err()
        };
        let checked = tasks::on_own_thread("place", check, cx);
        self.checks = cx.spawn(async move |this, cx| {
            let problem = checked.await;
            // Fails when the person left the page.
            drop(this.update(cx, |this, cx| {
                this.problem = problem.map(Problem::Place);
                cx.notify();
            }));
        });
    }

    /// Makes the project and opens it. A second click does nothing.
    fn make(&mut self, cx: &mut Context<Self>) {
        if self.is_making {
            return;
        }
        let Ok(name) = self.project_name(cx) else {
            return self.check(cx);
        };
        let Some(template) = self.templates.get(self.chosen).cloned() else {
            return;
        };
        let (parent, with_instructions) = (self.parent(cx), self.wants_instructions);
        let (title, package, wants_git) = (self.title(cx), name.to_string(), self.wants_git);
        self.is_making = true;
        cx.notify();
        let of_game = title.clone();
        let create =
            move || project(&of_game, name, &parent, &template, with_instructions).create();
        let making = tasks::on_own_thread("new project", create, cx);
        let opens = move |created: &Created, title, cx: &mut App| {
            opening::open_new(created, package, title, wants_git, cx);
        };
        follow(cx.weak_entity(), title, making, opens, cx);
    }

    /// Asks the system for the folder.
    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = chooser::ask_for_folder(cx);
        self.asks = Some(cx.spawn_in(window, async move |this, cx| {
            // Without a dialog of the system the person can still type the folder.
            let Ok(Ok(Some(folder))) = chosen.recv().await else {
                return;
            };
            // Fails when the person left the page.
            drop(this.update_in(cx, |this, window, cx| {
                let shown = words::folder(&folder, this.home.as_deref());
                this.named = Some((shown.clone(), folder));
                this.folder
                    .update(cx, |input, cx| input.set_value(shown, window, cx));
                this.check(cx);
            }));
        }));
    }

    fn templates(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let cards = self.templates.iter().enumerate().map(|(place, template)| {
            let (name, what) = template_words(template);
            let is_chosen = place == self.chosen;
            Radio::new(template.id())
                .accessibility_label(name)
                .w_full()
                .p_4()
                .bg(cx.theme().background)
                .border_1()
                .border_color(edge_of_card(is_chosen, cx))
                .rounded(cx.theme().radius_lg)
                .child(heading("name", name))
                .child(muted("what", what, cx))
        });
        RadioGroup::vertical("templates")
            .w_full()
            .selected_index(Some(self.chosen))
            .children(cards)
            .on_change(cx.listener(|this, place: &usize, _, cx| {
                this.chosen = *place;
                cx.notify();
            }))
    }

    fn form(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let of_name = match self.project_name(cx) {
            Ok(name) => hint(
                "name-hint",
                Text::new("new_project.folder_is").with(&[("folder", name.as_str())]),
                cx.theme().muted_foreground,
            ),
            Err(why) => hint("name-hint", problem_words(&why), cx.theme().danger),
        };
        let problem = self.problem.as_ref();
        let of_place =
            problem.filter(|why| !matches!(why, Problem::NoName | Problem::NoFolderName));
        let of_place = of_place.map(|why| hint("hint", problem_words(why), cx.theme().danger));
        let name = field(
            "name-label",
            Text::new("new_project.name"),
            Input::new(&self.name)
                .bg_field(cx)
                .aria_label(Text::new("new_project.name")),
        );
        // The words about the folder stand below the field that they come from.
        let names = if self.needs_folder_name(cx) {
            let folder_name = field(
                "folder-name-label",
                Text::new("new_project.folder_name"),
                Input::new(&self.folder_name)
                    .bg_field(cx)
                    .aria_label(Text::new("new_project.folder_name")),
            );
            [Some(name), Some(folder_name.child(of_name))]
        } else {
            [Some(name.child(of_name)), None]
        };
        let git = Checkbox::new("git")
            .label(SharedString::from(Text::new("new_project.git")))
            .checked(self.wants_git)
            .on_change(cx.listener(|this, wants: &bool, _, cx| {
                this.wants_git = *wants;
                cx.notify();
            }));
        let instructions = Checkbox::new("instructions")
            .label(SharedString::from(Text::new("new_project.instructions")))
            .checked(self.wants_instructions)
            .on_change(cx.listener(|this, wants: &bool, _, cx| {
                this.wants_instructions = *wants;
                cx.notify();
            }));
        let choose = button("choose", Text::new("new_project.choose"))
            .on_click(cx.listener(|this, _, window, cx| this.choose(window, cx)));
        v_flex()
            .w_full()
            .gap_4()
            .children(names.into_iter().flatten())
            .child(
                field(
                    "folder-label",
                    Text::new("new_project.folder"),
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .w_full()
                        .gap_2()
                        .child(
                            gpui_kit::div().flex_1().min_w(rems(12.)).child(
                                Input::new(&self.folder)
                                    .bg_field(cx)
                                    .aria_label(Text::new("new_project.folder")),
                            ),
                        )
                        .child(choose),
                )
                .children(of_place),
            )
            .child(git)
            .child(instructions)
    }
}

/// Selects the name that the app chose, so that typing replaces it.
fn select_the_name(name: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    let focus = name.focus_handle(cx);
    // Runs when this drawing is done, because only a field that is drawn hears a command.
    window.defer(cx, move |window, cx| {
        if focus.is_focused(window) {
            window.dispatch_action(Box::new(SelectAll), cx);
        }
    });
}

/// Says something about the field above it, also to a screen reader when it changes.
fn hint(id: &'static str, words: SharedString, colour: Hsla) -> impl IntoElement {
    let words = LiveRegion::new("words", words).w_full();
    div()
        .id(id)
        .test_support()
        .w_full()
        .text_small()
        .text_color(colour)
        .child(words)
}

fn field(id: &'static str, name: Text, input: impl IntoElement) -> Div {
    v_flex().w_full().gap_1().child(text(id, name)).child(input)
}

fn project<'a>(
    title: &'a str,
    name: ProjectName,
    parent: &'a Path,
    template: &'a Template,
    instructions_for_ai: bool,
) -> NewProject<'a> {
    NewProject {
        title,
        name,
        parent,
        template,
        instructions_for_ai,
    }
}

/// Returns the name of a template, and what is in it.
fn template_words(template: &Template) -> (Text, Text) {
    match template.id() {
        "empty-3d" => (
            Text::new("template.empty_3d.name"),
            Text::new("template.empty_3d.what"),
        ),
        "empty-2d" => (
            Text::new("template.empty_2d.name"),
            Text::new("template.empty_2d.what"),
        ),
        _ => (
            Text::new("template.other.name"),
            Text::new("template.other.what"),
        ),
    }
}

/// Keeps the new project in the list until it is there. It is finished also when the person leaves the page, so it always
/// opens.
fn follow(
    page: WeakEntity<NewProjectPage>,
    title: String,
    making: Task<Result<Created, CreateError>>,
    opens: impl FnOnce(&Created, String, &mut App) + 'static,
    cx: &mut App,
) {
    let report = Running::begin_unseen(begins(&title), now(), cx);
    let task = cx.spawn(async move |cx| {
        let made = making.await;
        cx.update(|cx| match made {
            Ok(created) => {
                report.end(done(title.clone()), cx);
                opens(&created, title, cx);
            }
            Err(error) => {
                tracing::warn!("a project was not made");
                let problem = Problem::from(error);
                let why = problem_words(&problem);
                let told = page.update(cx, |page, cx| {
                    page.is_making = false;
                    page.problem = Some(problem);
                    cx.notify();
                });
                // The person left the page, so only the list can tell it.
                if told.is_err() {
                    report.list(cx);
                }
                report.end(failed(title, why), cx);
            }
        });
    });
    tasks::keep(task, cx);
}

fn begins(name: &str) -> Begin {
    let title = || {
        let name = name.to_owned();
        Rc::new(move || Text::new("work.new_project.title").with(&[("name", &name)]))
    };
    Begin {
        title: title(),
        stopped_by_person: title(),
        stopped: title(),
        of: None,
        project: None,
        stop: Rc::new(|_| {}),
    }
}

fn now() -> Now {
    Now {
        step: messages::words(Text::new("work.new_project.step")),
        percent: None,
        // It is whole or not there at all, so it ends by itself.
        can_stop: false,
    }
}

fn done(name: String) -> End {
    End::Done {
        title: Rc::new(move || Text::new("work.new_project.done").with(&[("name", &name)])),
    }
}

fn failed(name: String, why: SharedString) -> End {
    End::Failed {
        title: Rc::new(move || Text::new("work.new_project.failed").with(&[("name", &name)])),
        why: Rc::new(move || why.clone()),
        way: Way::to(
            Text::new("work.new_project.again"),
            Rc::new(|cx| super::show(super::Page::New, cx)),
        ),
    }
}

fn problem_words(problem: &Problem) -> SharedString {
    match problem {
        Problem::NoName => Text::new("new_project.problem.empty").into(),
        Problem::NoFolderName => Text::new("new_project.problem.folder_name").into(),
        Problem::Place(why) => match why {
            PlaceProblem::NotAbsolute(_) => Text::new("new_project.problem.not_absolute").into(),
            PlaceProblem::Taken(_) => Text::new("new_project.problem.taken").into(),
            PlaceProblem::NotAFolder(_) => Text::new("new_project.problem.not_a_folder").into(),
            PlaceProblem::NoRights { .. } => Text::new("new_project.problem.no_rights").into(),
            PlaceProblem::DiskFull { .. } => Text::new("new_project.problem.disk_full").into(),
            _ => Text::new("new_project.problem.place").into(),
        },
        Problem::Other(error) => {
            let reason = wrensmith_project::Foreign::from(error.to_string()).to_string();
            Text::new("new_project.problem.system").with(&[("reason", &reason)])
        }
    }
}

impl NewProjectPage {
    /// Returns why the project cannot be made now.
    fn why_not(&self) -> Option<SharedString> {
        if self.is_making {
            Some(Text::new("new_project.is_making").into())
        } else if self.templates.is_empty() {
            Some(Text::new("new_project.no_templates").into())
        } else {
            self.problem.as_ref().map(problem_words)
        }
    }
}

impl Render for NewProjectPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(name) = self.selects.take() {
            select_the_name(&name, window, cx);
        }
        let back = button_with_icon(
            "back",
            if LayoutDirection::global(cx).is_rtl() {
                IconName::ArrowRight
            } else {
                IconName::ArrowLeft
            },
            Text::new("new_project.back"),
            cx,
        )
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowProjects), cx));
        let create = button("create", Text::new("new_project.create"))
            .primary()
            .loading(self.is_making)
            .off_because(self.why_not())
            .on_click(cx.listener(|this, _, _, cx| this.make(cx)));
        let version = bevy::SUPPORTED.to_string();
        let what = Text::new("new_project.what").with(&[("version", &version)]);
        let page = v_flex()
            .id("new-project-page")
            .test_support()
            .p_6()
            .key_context(CONTEXT)
            .on_action(|_: &LeaveNewProject, window, cx| {
                window.dispatch_action(Box::new(ShowProjects), cx);
            })
            .child(
                reading::column(cx)
                    .max_w(rems(40.))
                    .flex_shrink_0()
                    .gap_4()
                    // Enter in a field makes the project, as the button does.
                    .on_action(
                        cx.listener(|this, _: &gpui_kit::component::input::Enter, _, cx| {
                            if this.problem.is_none() {
                                this.make(cx);
                            }
                        }),
                    )
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .gap_3()
                            .child(back)
                            .child(
                                gpui_kit::component::label::Label::new(Text::new(
                                    "new_project.title",
                                ))
                                .id("title")
                                .text_xl()
                                .font_semibold(),
                            ),
                    )
                    .child(self.templates(cx))
                    .child(self.form(cx))
                    .child(
                        card(cx)
                            .p_4()
                            .gap_2()
                            .child(text("what", what))
                            .child(muted(
                                "first-build",
                                Text::new("new_project.first_build"),
                                cx,
                            )),
                    )
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .justify_flex_end()
                            .gap_3()
                            .when(self.is_making, |this| {
                                let words = Text::new("new_project.is_making");
                                this.child(LiveRegion::new("is-making", words).min_w_0())
                            })
                            .child(create),
                    )
                    .when(self.templates.is_empty(), |this| {
                        this.child(text("no-templates", Text::new("new_project.no_templates")))
                    }),
            );
        reading::page(page, window, cx)
    }
}
