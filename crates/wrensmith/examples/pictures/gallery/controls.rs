// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person presses, fills in or chooses.

use gpui_kit::component::button::{Button, ButtonVariants, Toggle, ToggleGroup};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, NumberInput, Textarea};
use gpui_kit::component::radio::Radio;
use gpui_kit::component::select::Select;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Disableable, IconName, Selectable, Sizable, h_flex};
use gpui_kit::{App, Div, ParentElement, Styled, div, rems};
use wrensmith::theme::TextSizes;

use super::{Gallery, card, row, text};

pub(super) fn buttons(cx: &App) -> Div {
    card("Buttons", cx)
        .child(
            row()
                .child(Button::new("main").primary().label("Create"))
                .child(Button::new("plain").label("Import…").icon(IconName::Plus))
                .child(Button::new("outline").outline().label("Open"))
                .child(Button::new("ghost").ghost().label("Reset"))
                .child(Button::new("danger").danger().label("Delete")),
        )
        .child(
            row()
                .child(
                    Button::new("main-off")
                        .primary()
                        .label("Create")
                        .disabled(true),
                )
                .child(Button::new("plain-off").label("Import…").disabled(true))
                .child(
                    Button::new("ghost-off")
                        .ghost()
                        .label("Reset")
                        .disabled(true),
                )
                .child(
                    Button::new("danger-off")
                        .danger()
                        .label("Delete")
                        .disabled(true),
                ),
        )
        .child(
            row()
                .child(Button::new("busy").label("Building").loading(true))
                .child(Button::new("chosen").label("Scene").selected(true))
                .child(Button::new("link").link().label("Website"))
                .child(
                    Button::new("icon")
                        .ghost()
                        .icon(IconName::Search)
                        .accessibility_label("Search"),
                ),
        )
        .child(
            row()
                .child(Button::new("small").small().label("Small"))
                .child(Button::new("large").large().label("Large")),
        )
}

impl Gallery {
    pub(super) fn fields(&self, cx: &App) -> Div {
        let letter = div().text_color(cx.theme().red).child("X");
        card("Fields", cx)
            .child(
                Input::new(&self.empty)
                    .bg_field(cx)
                    .prefix(IconName::Search),
            )
            .child(Input::new(&self.filled).bg_field(cx))
            .child(Input::new(&self.locked).bg_field(cx).disabled(true))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        NumberInput::new(&self.number)
                            .small()
                            .bg_field(cx)
                            .font_family(cx.theme().mono_font_family.clone())
                            .stepper(false)
                            .prefix(letter),
                    )
                    .child(NumberInput::new(&self.number).small().bg_field(cx)),
            )
            .child(Textarea::new(&self.long).bg_field(cx).h(rems(4.)))
            .child(
                h_flex()
                    .gap_2()
                    .child(Select::new(&self.select).id("select").small().bg_field(cx))
                    .child(
                        Select::new(&self.select)
                            .id("select-off")
                            .small()
                            .bg_field(cx)
                            .disabled(true),
                    ),
            )
            .child(
                text("The name is used already.")
                    .text_small()
                    .text_color(cx.theme().danger),
            )
    }

    pub(super) fn choices(&self, cx: &App) -> Div {
        card("Choices", cx)
            .child(
                row()
                    .child(Switch::new("on").checked(true).label("Shadows"))
                    .child(Switch::new("off").label("Fog"))
                    .child(
                        Switch::new("on-off")
                            .checked(true)
                            .disabled(true)
                            .label("Sky"),
                    )
                    .child(Switch::new("off-off").disabled(true).label("Rain")),
            )
            .child(
                row()
                    .child(Checkbox::new("checked").checked(true).label("Ground"))
                    .child(Checkbox::new("unchecked").label("Food"))
                    .child(Checkbox::new("some").indeterminate(true).label("Some"))
                    .child(
                        Checkbox::new("checked-off")
                            .checked(true)
                            .disabled(true)
                            .label("Water"),
                    ),
            )
            .child(
                row()
                    .child(Radio::new("one").checked(true).label("3D"))
                    .child(Radio::new("two").label("2D"))
                    .child(Radio::new("three").disabled(true).label("Neither")),
            )
            .child(
                ToggleGroup::new("group")
                    .segmented()
                    .child(Toggle::new("move").label("Move").checked(true))
                    .child(Toggle::new("rotate").label("Rotate"))
                    .child(Toggle::new("scale").label("Scale")),
            )
            .child(Slider::new(&self.slider).accessibility_label("Speed"))
            .child(
                Slider::new(&self.slider)
                    .accessibility_label("Speed that is off")
                    .disabled(true),
            )
    }

    pub(super) fn tabs(cx: &App) -> Div {
        let tabs = |id: &'static str| {
            TabBar::new(id)
                .selected_index(0)
                .child(Tab::new().label("island.bsn"))
                .child(Tab::new().label("food_plant.bsn"))
                .child(Tab::new().label("Locked").disabled(true))
        };
        card("Tabs", cx)
            .child(tabs("tabs"))
            .child(tabs("segmented").segmented())
            .child(tabs("underline").underline())
            .child(tabs("pill").pill())
    }
}
