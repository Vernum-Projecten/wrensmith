// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person works in: code, differences, commands and colours.

use gpui_kit::component::color_picker::{ColorPickerState, ColorSelect};
use gpui_kit::component::combobox::{Combobox, ComboboxState};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::diff::{Diff, DiffFile, DiffState};
use gpui_kit::component::input::{Editor, EditorState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme, IconName, IndexPath, button::Button};
use gpui_kit::{App, AppContext, Div, Entity, ParentElement, Styled, Window, div, rems};
use wrensmith::theme::TextSizes;

use super::{Duplicate, card, text};

const CODE: &str = "pub fn use_energy() {\n    let cost = 0.18;\n    pay(cost);\n}";

const CHANGE: &str = "\
diff --git a/src/energy.rs b/src/energy.rs
--- a/src/energy.rs
+++ b/src/energy.rs
@@ -1,4 +1,4 @@
 pub fn use_energy() {
-    let cost = 0.25;
+    let cost = 0.18;
     spend(cost);
 }
";

/// The states of these components.
pub(super) struct Work {
    editor: Entity<EditorState>,
    diff: Entity<DiffState>,
    command: Entity<CommandState>,
    names: Entity<ComboboxState<Vec<&'static str>>>,
    colour: Entity<ColorPickerState>,
}

impl Work {
    pub(super) fn new(window: &mut Window, cx: &mut App) -> Self {
        let files = DiffFile::parse(CHANGE).unwrap_or_default();
        let water = cx.theme().primary;
        Self {
            editor: cx.new(|cx| {
                EditorState::new(window, cx)
                    .line_number(true)
                    .default_value(CODE)
            }),
            diff: cx.new(|cx| DiffState::new(files, cx)),
            command: cx.new(|cx| CommandState::new(window, cx)),
            names: cx.new(|cx| {
                let names = vec!["Ground", "Food", "Water"];
                let chosen = vec![IndexPath::default(), IndexPath::default().row(1)];
                ComboboxState::new(names, chosen, window, cx).multiple(true)
            }),
            colour: cx.new(|cx| ColorPickerState::new(window, cx).default_value(water)),
        }
    }

    pub(super) fn code(&self, cx: &App) -> Div {
        let editor = Editor::new(&self.editor).aria_label("Code").h(rems(7.));
        card("Editor", cx).child(editor)
    }

    pub(super) fn difference(&self, cx: &App) -> Div {
        // Without a size of its own, its text grows twice as fast as everything else.
        let diff = Diff::new(&self.diff).text_normal();
        card("Difference", cx).child(div().h(rems(13.)).w_full().child(diff))
    }

    pub(super) fn commands(&self, cx: &App) -> Div {
        let add = CommandGroup::new().label("Scene").items([
            CommandItem::new().label("Add a light").icon(IconName::Sun),
            CommandItem::new()
                .label("Duplicate")
                .action(Box::new(Duplicate)),
        ]);
        let command = Command::new(&self.command)
            .placeholder("Search commands")
            .group(add);
        card("Command", cx).child(command)
    }

    pub(super) fn popups(&self, open: bool, cx: &App) -> Div {
        // The popup hangs below its button, so the card keeps room for it.
        card("Popover and fields with a list", cx)
            .child(
                Combobox::new(&self.names)
                    .placeholder("What it touches")
                    .bg_field(cx),
            )
            .child(ColorSelect::new(&self.colour).accessibility_label("Colour"))
            .child(
                Popover::new("popover")
                    .open(open)
                    .overlay_closable(false)
                    .trigger(Button::new("open").label("Ask"))
                    .content(|_, _, _| text("Make it walk to its food").text_normal()),
            )
            .child(div().h(rems(4.)))
    }
}
