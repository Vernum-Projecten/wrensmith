// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Ready cameras.

#[cfg(feature = "free_camera")]
pub mod free {
    use bevy::camera_controller::free_camera as real;
    use bevy::ecs::reflect::ReflectComponent;
    use bevy::input::keyboard::KeyCode;
    use bevy::input::mouse::MouseButton;
    use bevy::reflect::Reflect;
    use bevy::reflect::std_traits::ReflectDefault;

    use crate::parts::own::in_place_of;

    in_place_of! {
        real::FreeCamera,
        /// A camera that flies with the keys and the mouse. The game needs `FreeCameraPlugin` for it.
        #[type_path = "bevy_camera_controller::free_camera"]
        pub struct FreeCamera {
            /// How fast it turns with the mouse.
            sensitivity: f32,
            /// The key to fly forward.
            key_forward: KeyCode,
            /// The key to fly back.
            key_back: KeyCode,
            /// The key to fly to the left.
            key_left: KeyCode,
            /// The key to fly to the right.
            key_right: KeyCode,
            /// The key to fly up.
            key_up: KeyCode,
            /// The key to fly down.
            key_down: KeyCode,
            /// The key to fly faster while it is held.
            key_run: KeyCode,
            /// The button of the mouse to turn the camera while it is held.
            mouse_key_cursor_grab: MouseButton,
            /// The key that lets the mouse turn the camera until it is pressed again.
            keyboard_key_toggle_cursor_grab: KeyCode,
            /// The key to look from the other side, held together with one of the next three.
            key_snap_reverse: KeyCode,
            /// The key to look from the top.
            axis_top: KeyCode,
            /// The key to look from the right.
            axis_right: KeyCode,
            /// The key to look from the front.
            axis_front: KeyCode,
            /// The speed.
            walk_speed: f32,
            /// The speed while the key for it is held.
            run_speed: f32,
            /// How much the wheel of the mouse changes the speed. At 0 it changes nothing.
            scroll_factor: f32,
            /// How fast it stops after the keys are let go.
            friction: f32,
            /// How fast it turns to the top, the right or the front, in radians for each second.
            rotation_speed: f32,
            /// What up and down mean.
            vertical_movement_axis: VerticalMovementAxis,
        }
    }

    /// What up and down mean for a camera that flies.
    #[derive(Clone, Copy, Debug, Default, Reflect)]
    #[reflect(Default, Clone, no_auto_register)]
    #[type_path = "bevy_camera_controller::free_camera"]
    enum VerticalMovementAxis {
        /// Up is up in the world.
        #[default]
        World,
        /// Up is up for the camera.
        Local,
    }

    impl From<real::VerticalMovementAxis> for VerticalMovementAxis {
        fn from(axis: real::VerticalMovementAxis) -> Self {
            match axis {
                real::VerticalMovementAxis::World => Self::World,
                real::VerticalMovementAxis::Local => Self::Local,
            }
        }
    }

    impl From<VerticalMovementAxis> for real::VerticalMovementAxis {
        fn from(axis: VerticalMovementAxis) -> Self {
            match axis {
                VerticalMovementAxis::World => Self::World,
                VerticalMovementAxis::Local => Self::Local,
            }
        }
    }
}

#[cfg(feature = "pan_camera")]
pub mod pan {
    use bevy::camera_controller::pan_camera as real;
    use bevy::ecs::reflect::ReflectComponent;
    use bevy::input::keyboard::KeyCode;
    use bevy::picking::pointer::PointerButton;
    use bevy::reflect::Reflect;
    use bevy::reflect::std_traits::ReflectDefault;

    use crate::parts::own::in_place_of;

    in_place_of! {
        // Bevy ends the game when the nearest zoom is behind the farthest one.
        real::PanCamera => |mut real: real::PanCamera| {
            real.max_zoom = real.max_zoom.max(real.min_zoom);
            real
        },
        /// A camera that slides over a 2D world. The game needs `PanCameraPlugin` for it.
        #[type_path = "bevy_camera_controller::pan_camera"]
        pub struct PanCamera {
            /// Whether it listens to the keys and the mouse.
            enabled: bool,
            /// How far it is zoomed out at the start.
            zoom_factor: f32,
            /// The nearest zoom.
            min_zoom: f32,
            /// The farthest zoom.
            max_zoom: f32,
            /// How fast it zooms.
            zoom_speed: f32,
            /// What stays in its place when it zooms.
            zoom_target: ZoomTarget,
            /// The key to zoom in.
            key_zoom_in: Option<KeyCode>,
            /// The key to zoom out.
            key_zoom_out: Option<KeyCode>,
            /// How fast it slides.
            pan_speed: f32,
            /// The key to slide up.
            key_up: Option<KeyCode>,
            /// The key to slide down.
            key_down: Option<KeyCode>,
            /// The key to slide to the left.
            key_left: Option<KeyCode>,
            /// The key to slide to the right.
            key_right: Option<KeyCode>,
            /// How fast it turns, in radians for each second.
            rotation_speed: f32,
            /// The key to turn against the clock.
            key_rotate_ccw: Option<KeyCode>,
            /// The key to turn with the clock.
            key_rotate_cw: Option<KeyCode>,
            /// How the mouse drags it.
            mouse_pan_settings: MousePanSettings,
        }
    }

    /// How the mouse drags a camera over a 2D world.
    #[derive(Clone, Debug, Reflect)]
    #[reflect(Default, Clone, no_auto_register)]
    #[type_path = "bevy_camera_controller::pan_camera"]
    struct MousePanSettings {
        /// Whether the mouse drags it.
        enabled: bool,
        /// The button to drag it with.
        button: PointerButton,
    }

    impl Default for MousePanSettings {
        fn default() -> Self {
            real::PanCamera::default().mouse_pan_settings.into()
        }
    }

    impl From<real::MousePanSettings> for MousePanSettings {
        fn from(real::MousePanSettings { enabled, button }: real::MousePanSettings) -> Self {
            Self { enabled, button }
        }
    }

    impl From<MousePanSettings> for real::MousePanSettings {
        fn from(MousePanSettings { enabled, button }: MousePanSettings) -> Self {
            Self { enabled, button }
        }
    }

    /// What stays in its place when the camera zooms.
    #[derive(Clone, Copy, Debug, Default, Reflect)]
    #[reflect(Default, Clone, no_auto_register)]
    #[type_path = "bevy_camera_controller::pan_camera"]
    enum ZoomTarget {
        /// The middle of the window.
        #[default]
        Center,
        /// What is under the pointer.
        Cursor,
    }

    impl From<real::ZoomTarget> for ZoomTarget {
        fn from(target: real::ZoomTarget) -> Self {
            match target {
                real::ZoomTarget::Center => Self::Center,
                real::ZoomTarget::Cursor => Self::Cursor,
            }
        }
    }

    impl From<ZoomTarget> for real::ZoomTarget {
        fn from(target: ZoomTarget) -> Self {
            match target {
                ZoomTarget::Center => Self::Center,
                ZoomTarget::Cursor => Self::Cursor,
            }
        }
    }
}
