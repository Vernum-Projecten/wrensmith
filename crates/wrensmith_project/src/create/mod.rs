// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Makes a new project from a template, whole or not at all.
//!
//! - `name`: the names that a project can have
//! - `place`: the folder that it goes to
//! - `template`: the templates that come with the app
//! - `write`: writes the project beside its place and moves it there

mod name;
mod place;
mod template;
mod write;

pub use name::{NameError, ProjectName};
pub use place::PlaceProblem;
pub use template::{Kind, Template, TemplateError, templates};
pub use write::{CreateError, Created, NewProject};
