// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text that a person types.

use bevy::color::Color;
use bevy::ecs::reflect::ReflectComponent;
use bevy::reflect::std_traits::ReflectDefault;

use super::own::in_place_of;

in_place_of! {
    bevy::text::TextCursorStyle,
    /// The colours of the cursor and of chosen text in a text field.
    #[type_path = "bevy_text::cursor"]
    pub(super) struct TextCursorStyle {
        /// The colour of the cursor.
        color: Color,
        /// The colour behind chosen text.
        selection_color: Color,
        /// The colour behind chosen text while the person types somewhere else.
        unfocused_selection_color: Color,
        /// The colour of chosen text itself. Without one it keeps its own.
        selected_text_color: Option<Color>,
        /// How round the corners behind chosen text are, from 0 to 0.5 of its height.
        selection_radius: f32,
    }
}
