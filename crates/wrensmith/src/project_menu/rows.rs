// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The projects in the menu: those that are open now, and those that were opened before.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::list::{ListDelegate, ListItem, ListState};
use gpui_kit::component::{ActiveTheme, Icon, IndexPath, Sizable, h_flex, v_flex};
use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, rems,
};
use wrensmith_project::recent::ProjectPlace;

use super::badge_of;
use crate::language::Text;
use crate::pieces::{muted, text, tip};
use crate::projects::{Badge, Entry, Projects, Recent, is_missing, state_of, words};
use crate::theme::TextSizes;

/// The height of a row and of a heading, in root sizes.
const ROW: f32 = 3.125;
const HEADING: f32 = 2.125;

/// One project.
#[derive(Clone)]
pub(super) struct Row {
    pub(super) folder: PathBuf,
    badge: Badge,
    name: SharedString,
    place: SharedString,
    /// Why it cannot be opened.
    trouble: Option<SharedString>,
    /// Whether it is the one of this window.
    pub(super) is_here: bool,
}

/// What happens when a person chooses a project.
pub(super) type Choose = Rc<dyn Fn(&Row, &mut Window, &mut App)>;

pub(super) struct Rows {
    /// The open projects, and then the others.
    all: [Vec<Row>; 2],
    /// Those that the search leaves, by their place.
    shown: [Vec<usize>; 2],
    query: String,
    selected: Option<IndexPath>,
    /// The folder of the chosen project, because its place changes with the list.
    chosen: Option<PathBuf>,
    choose: Choose,
}

impl Rows {
    pub(super) fn new(choose: Choose) -> Self {
        Self {
            all: [Vec::new(), Vec::new()],
            shown: [Vec::new(), Vec::new()],
            query: String::new(),
            selected: None,
            chosen: None,
            choose,
        }
    }

    /// Takes the projects as they are now. The one of this window, in `here`, is the first.
    pub(super) fn take(&mut self, projects: &Projects, here: Option<&Path>, cx: &App) {
        let mut open: Vec<_> = projects
            .all()
            .map(|project| {
                let project = project.read(cx);
                let folder = project.root().folder();
                Row {
                    folder: folder.to_owned(),
                    badge: badge_of(project),
                    name: project.name(),
                    place: words::folder(folder, projects.home()),
                    trouble: None,
                    is_here: Some(folder) == here,
                }
            })
            .collect();
        open.sort_by_key(|row| !row.is_here);
        let before = match projects.recent() {
            Recent::Known(entries) => entries
                .iter()
                .filter(|entry| projects.open_in(entry.project.folder.raw()).is_none())
                .map(|entry| closed(entry, projects))
                .collect(),
            _ => Vec::new(),
        };
        self.all = [open, before];
        self.filter();
    }

    pub(super) fn search(&mut self, query: &str) {
        self.query = query.trim().to_lowercase();
        self.filter();
    }

    fn filter(&mut self) {
        let fits = |row: &Row| {
            row.name.to_lowercase().contains(&self.query)
                || row.place.to_lowercase().contains(&self.query)
        };
        self.shown = self.all.each_ref().map(|rows| {
            let rows = rows.iter().enumerate();
            rows.filter(|(_, row)| fits(row))
                .map(|(place, _)| place)
                .collect()
        });
    }

    /// Returns the height of all projects, in root sizes. It does not change while a person searches.
    pub(super) fn height(&self) -> f32 {
        let part = |rows: &Vec<Row>| {
            let heading = if rows.is_empty() { 0. } else { HEADING };
            rows.iter().map(|_| ROW).sum::<f32>() + heading
        };
        self.all.iter().map(part).sum()
    }

    /// Returns every place in the order of the list.
    fn places(&self) -> impl DoubleEndedIterator<Item = IndexPath> + '_ {
        let sections = self.shown.iter().enumerate();
        sections.flat_map(|(section, rows)| {
            (0..rows.len()).map(move |row| IndexPath::new(row).section(section))
        })
    }

    /// Returns where Enter leads first: to another project than the one of this window.
    pub(super) fn first(&self) -> Option<IndexPath> {
        let other = |at: &IndexPath| self.at(*at).is_some_and(|row| !row.is_here);
        self.places().find(other).or_else(|| self.places().next())
    }

    /// Returns where the chosen project stands now, or where Enter leads without it.
    pub(super) fn again(&self) -> Option<IndexPath> {
        let is_it = |at: &IndexPath| self.at(*at).map(|row| &row.folder) == self.chosen.as_ref();
        self.places().find(is_it).or_else(|| self.first())
    }

    /// Returns the place after the chosen one or before it. The ends of the list lead to each other.
    pub(super) fn next(&self, is_forward: bool) -> Option<IndexPath> {
        let places: Vec<_> = self.places().collect();
        let now = places.iter().position(|at| Some(*at) == self.selected);
        let next = match (now, is_forward) {
            (Some(now), true) => places.get(now.saturating_add(1)),
            (Some(now), false) => now.checked_sub(1).and_then(|before| places.get(before)),
            (None, _) => None,
        };
        let end = if is_forward {
            places.first()
        } else {
            places.last()
        };
        next.or(end).copied()
    }

    pub(super) fn chosen(&self) -> Option<&Row> {
        self.at(self.selected?)
    }

    fn at(&self, index: IndexPath) -> Option<&Row> {
        let place = *self.shown.get(index.section)?.get(index.row)?;
        self.all.get(index.section)?.get(place)
    }
}

impl Row {
    /// Says everything about it, for a screen reader.
    pub(super) fn label(&self) -> SharedString {
        let mut parts = vec![self.name.clone(), self.place.clone()];
        parts.extend(self.trouble.clone());
        if self.is_here {
            parts.push(Text::new("project_menu.here").into());
        }
        parts.join(", ").into()
    }
}

fn closed(entry: &Entry, projects: &Projects) -> Row {
    let folder = entry.project.folder.raw();
    let name = entry.project.name.to_string();
    Row {
        badge: Badge::of(&name, entry.project.package.raw()),
        name: name.into(),
        place: words::folder(folder, projects.home()),
        trouble: trouble(entry.place),
        folder: folder.clone(),
        is_here: false,
    }
}

fn trouble(place: Option<ProjectPlace>) -> Option<SharedString> {
    let words = state_of(place).filter(|_| is_missing(place))?;
    Some(words.into())
}

impl ListDelegate for Rows {
    type Item = ListItem;

    fn sections_count(&self, _: &App) -> usize {
        self.shown.len()
    }

    fn items_count(&self, section: usize, _: &App) -> usize {
        self.shown.get(section).map_or(0, Vec::len)
    }

    fn variable_item_height(&self, _: &App) -> bool {
        true
    }

    fn item_accessibility_label(&self, index: IndexPath, _: &App) -> Option<SharedString> {
        self.at(index).map(Row::label)
    }

    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        let (id, words) = if section == 0 {
            ("open-now", Text::new("project_menu.open_now"))
        } else {
            ("opened-before", Text::new("project_menu.opened_before"))
        };
        Some(
            div()
                .px_3()
                .pt_2()
                .pb_1()
                .child(muted(id, words, cx).text_small()),
        )
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let row = self.at(index)?.clone();
        let is_selected = self.selected == Some(index);
        let warning = cx.theme().warning;
        // What is wrong stands in the place of the folder, so that no row grows when a disk answers.
        let second = match row.trouble {
            Some(words) => h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .text_color(warning)
                .child(Icon::new(IconName::TriangleAlert).xsmall().flex_shrink_0())
                .child(
                    text("trouble", words)
                        .text_color(warning)
                        .truncate()
                        .text_small(),
                )
                .into_any_element(),
            // The end of a path says more than its start.
            None => muted("place", row.place.clone(), cx)
                .truncate()
                .text_ellipsis_start()
                .text_small()
                .into_any_element(),
        };
        let place = row.place;
        let here = div().flex_shrink_0().w(rems(1.)).children(
            row.is_here
                .then(|| Icon::new(IconName::Check).xsmall().flex_shrink_0()),
        );
        let id = SharedString::from(row.folder.to_string_lossy().into_owned());
        Some(
            ListItem::new(id)
                .px_3()
                .py_1()
                .edge_of_choice(is_selected, cx)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .items_start()
                        .w_full()
                        .gap_3()
                        .child(div().pt_0p5().child(row.badge.draw(rems(1.75), cx)))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(text("name", row.name).truncate().text_normal())
                                .child(div().id("second").w_full().child(second).tooltip(
                                    move |window, cx| tip(place.clone()).build(window, cx),
                                )),
                        )
                        .child(here),
                ),
        )
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        let words = Text::new("projects.not_found").with(&[("words", &self.query)]);
        div()
            .p_3()
            .child(muted("not-found", words, cx).text_normal())
    }

    fn set_selected_index(
        &mut self,
        index: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
        self.selected = index;
        self.chosen = self.chosen().map(|row| row.folder.clone());
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        if let Some(row) = self.chosen() {
            (self.choose)(row, window, cx);
        }
    }
}
