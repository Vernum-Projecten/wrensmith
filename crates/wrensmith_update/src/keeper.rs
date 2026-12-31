// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

/// Says who looks after this copy of the app.
///
/// The app replaces itself only where it knows that it stands there in a form of ours. So no list of package
/// managers has to be complete.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Keeper {
    /// The app replaces itself. It is our signed app on macOS, stands where our installer put it on Windows, or
    /// is an `AppImage` on Linux.
    App,
    /// Our app on macOS that still runs from its disk image, or from the copy that macOS makes of an app that
    /// nobody moved yet. It has to say what to do: "Move Wrensmith to Applications first, and then update."
    Unmoved,
    /// Our `.deb`, which a person opens to install it. [`Offer::deb`](crate::Offer::deb) is the new one.
    DebPackage,
    /// The copy came in another way, such as with a package manager, or somebody built it. It is updated there,
    /// and the app only tells about a version.
    Elsewhere,
}
