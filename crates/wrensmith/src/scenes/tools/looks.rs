// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the view shows a scene: with light or without, and what helps beside it. Nothing of it is in the scene.

use gpui_kit::component::Sizable;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::toolbar::Toolbar;
use gpui_kit::{
    Action, App, Entity, FocusHandle, InteractiveElement, IntoElement, SharedString, actions,
};
use wrensmith_link::message::{Shading, ViewChange};
use wrensmith_project::settings::Show;

use crate::engine::{Engine, Looks};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Off, Place, State};
use crate::pieces::{Flat, WithTip};
use crate::preferences::{self, Edit};

actions!(
    scene,
    [
        /// Shows a scene with its lights.
        Lit,
        /// Shows a scene without light or shadow.
        Unlit,
        /// Shows the edges of every triangle too.
        Wireframe,
        /// Shows or hides the grid on the ground.
        ToggleGrid,
        /// Shows or hides the marks of the lights.
        ToggleLights,
        /// Shows or hides the marks of the cameras.
        ToggleCameras,
        /// Shows or hides the marks of things without anything to show.
        ToggleEmpty,
        /// Shows or hides the sky of the scene.
        ToggleSky,
    ]
);

type Shaded = (Shading, Text, Box<dyn Action>);

fn shadings() -> [Shaded; 3] {
    [
        (Shading::Lit, Text::new("tools.lit"), Box::new(Lit)),
        (Shading::Unlit, Text::new("tools.unlit"), Box::new(Unlit)),
        (
            Shading::Wireframe,
            Text::new("tools.wireframe"),
            Box::new(Wireframe),
        ),
    ]
}

/// One kind of help, with the part of the setting that switches it.
struct Help {
    name: Text,
    action: Box<dyn Action>,
    part: fn(&mut Show) -> &mut bool,
}

impl Help {
    fn is_on(&self, mut show: Show) -> bool {
        *(self.part)(&mut show)
    }
}

fn helps() -> [Help; 5] {
    [
        Help {
            name: Text::new("tools.grid"),
            action: Box::new(ToggleGrid),
            part: |show| &mut show.grid,
        },
        Help {
            name: Text::new("tools.lights"),
            action: Box::new(ToggleLights),
            part: |show| &mut show.lights,
        },
        Help {
            name: Text::new("tools.cameras"),
            action: Box::new(ToggleCameras),
            part: |show| &mut show.cameras,
        },
        Help {
            name: Text::new("tools.empty"),
            action: Box::new(ToggleEmpty),
            part: |show| &mut show.empty,
        },
        Help {
            name: Text::new("tools.sky"),
            action: Box::new(ToggleSky),
            part: |show| &mut show.sky,
        },
    ]
}

pub(super) fn add_items(menus: &mut Menus) {
    for (order, (_, name, action)) in (10..).step_by(10).zip(shadings()) {
        menus.boxed_item(Place(MenuName::View, 62, order), name, action);
    }
    for (order, help) in (10..).step_by(10).zip(helps()) {
        menus.boxed_item(Place(MenuName::View, 64, order), help.name, help.action);
    }
}

/// Says why one of them can do nothing now.
pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_look = shadings().iter().any(|(_, _, own)| own.partial_eq(action));
    let is_ours = is_look || helps().iter().any(|help| help.action.partial_eq(action));
    is_ours.then(|| Text::new("scene.no_scene"))
}

pub(super) fn marks(now: Option<Looks>) -> impl Iterator<Item = (Box<dyn Action>, State)> {
    let shadings = shadings().into_iter().map(move |(shading, _, action)| {
        let checked = now.is_some_and(|now| now.shading == shading);
        let is_off = shading == Shading::Wireframe && now.is_some_and(|now| !now.has_wireframe);
        let off = is_off.then_some(Off::Grey);
        (action, State { checked, off })
    });
    shadings.chain(helps().into_iter().map(move |help| {
        let checked = now.is_some_and(|now| help.is_on(now.show));
        (help.action, State { checked, off: None })
    }))
}

pub(super) fn handle<E: InteractiveElement>(element: E, now: Looks, engine: &Entity<Engine>) -> E {
    let element = shadings()
        .into_iter()
        .filter(|(shading, ..)| now.has_wireframe || *shading != Shading::Wireframe)
        .fold(element, |element, (shading, _, action)| {
            super::on(element, action.as_ref(), engine, move |engine, cx| {
                engine.change_view(ViewChange::Shading(shading), cx);
            })
        });
    helps().into_iter().fold(element, |element, help| {
        let part = help.part;
        super::on(element, help.action.as_ref(), engine, move |_, cx| {
            let mut show = preferences::current(cx).show;
            let is_on = part(&mut show);
            *is_on = !*is_on;
            preferences::change(Edit::Show(show), cx);
        })
    })
}

/// Makes the two buttons at the end of the bar. In a flat scene nothing has light, so only the second one is there.
pub(super) fn bar(now: Looks, is_flat: bool, focus: &FocusHandle, cx: &App) -> Toolbar {
    let bar = Toolbar::new("looks");
    let bar = if is_flat {
        bar
    } else {
        bar.content(shading(now, focus, cx))
    };
    bar.content(show(now.show, focus, cx))
}

fn shading(now: Looks, focus: &FocusHandle, cx: &App) -> impl IntoElement + use<> {
    let all = shadings().into_iter();
    let short = all
        .filter(|(shading, ..)| *shading == now.shading)
        .map(|(_, name, _)| name)
        .next()
        .unwrap_or_else(|| Text::new("tools.lit"));
    let name = Text::new("tools.surfaces").with(&[("now", &SharedString::from(short))]);
    let focus = focus.clone();
    button("shading", short, name, cx).dropdown_menu(move |menu, _, _| {
        let menu = menu.action_context(focus.clone());
        shadings()
            .into_iter()
            .fold(menu, |menu, (shading, name, action)| {
                let item = PopupMenuItem::new(name)
                    .checked(shading == now.shading)
                    .disabled(shading == Shading::Wireframe && !now.has_wireframe)
                    .action(action);
                menu.item(item)
            })
    })
}

fn show(now: Show, focus: &FocusHandle, cx: &App) -> impl IntoElement + use<> {
    let focus = focus.clone();
    let (short, name) = (Text::new("tools.show"), Text::new("tools.show_what"));
    button("show", short, name.into(), cx).dropdown_menu(move |menu, _, _| {
        let menu = menu.action_context(focus.clone());
        helps().into_iter().fold(menu, |menu, help| {
            let item = PopupMenuItem::new(help.name)
                .checked(help.is_on(now))
                .action(help.action);
            menu.item(item)
        })
    })
}

fn button(id: &'static str, short: Text, name: SharedString, cx: &App) -> Button {
    Button::new(id)
        .flat(cx)
        .small()
        .compact()
        .label(short)
        .dropdown_caret(true)
        .accessibility_label(name.clone())
        .with_tip(name)
}
