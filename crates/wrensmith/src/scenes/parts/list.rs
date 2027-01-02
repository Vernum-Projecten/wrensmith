// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The groups, the search, and what the chosen part is.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::sidebar::{Sidebar, SidebarMenu, SidebarMenuItem};
use gpui_kit::component::{ActiveTheme, Icon, IndexPath, Sizable, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    Overflow, ParentElement, Point, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, rems,
};
use wrensmith_project::Foreign;

use super::{Target, choose};
use crate::bevy_names::{self, PartName};
use crate::language::Text;
use crate::layouts::give_back;
use crate::palette::{self, search};
use crate::pieces::{heading, muted, text};
use crate::theme::{TextSizes, scaled};
use crate::window::reading;

/// With less room, in root sizes, the groups are headings of one list.
const WIDE: f32 = 52.;

/// The room for what the chosen part is, in root sizes, so that the list does not jump.
const ABOUT: f32 = 6.5;

/// The key of the group with what a person added last. It is not one of Bevy.
const LATELY: &str = "lately";

/// The same in a low window.
const ABOUT_LOW: f32 = 4.;

/// One part of the list.
struct Entry {
    kind: &'static str,
    part: &'static PartName,
    words: search::Words,
    why_not: Option<WhyNot>,
}

/// Why the thing cannot get a part now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WhyNot {
    IsThere,
    NoView,
    NotRead,
    /// A game with it does not build yet.
    NotBuilt,
    NeedsValue,
}

/// Some parts below one heading.
struct Section {
    heading: SharedString,
    rows: Vec<usize>,
}

pub(super) struct PartList {
    target: Target,
    entries: Vec<Entry>,
    /// The rows that a person added last, the newest first.
    lately: Vec<usize>,
    /// The key of the group that is open.
    group: &'static str,
    typed: String,
    sections: Vec<Section>,
    list: Entity<CommandState>,
    /// The place of the chosen row. The rows read it while they are drawn.
    selected: Rc<Cell<IndexPath>>,
    /// What the chosen part is can be longer than its room.
    about: ScrollHandle,
    _redraws: Subscription,
}

/// Shows the window for a thing.
pub(super) fn show(target: Target, lately: &[String], window: &mut Window, cx: &mut App) {
    let list = cx.new(|cx| CommandState::new(window, cx));
    let view = cx.new(|cx| PartList::new(target, lately, list.clone(), cx));
    let before = window.focused(cx);
    window.open_dialog(cx, move |dialog, window, cx| {
        let view = view.clone();
        dialog
            .close_button(false)
            .on_close(give_back(before.clone()))
            .p_0()
            .width(scaled(760., cx))
            .margin_top(palette::top(window, cx))
            .content(move |content, _, _| content.child(view.clone()))
    });
    // Otherwise GPUI Kit gives it to the first group.
    list.focus_handle(cx).focus(window, cx);
}

impl Entry {
    fn new(kind: &'static str, part: &'static PartName, target: &Target) -> Self {
        let group = group_name(&part.group);
        let of_bevy = bevy_names::short(kind);
        let asks_for_a_camera = part.is_for_camera() && target.chosen.has_no_camera(kind);
        let gets_none = target.chosen.gets_none(kind, part) && !asks_for_a_camera;
        let why_not = if gets_none {
            Some(WhyNot::IsThere)
        } else if part.is_not_built() {
            Some(WhyNot::NotBuilt)
        } else {
            match target.can_read(kind) {
                None => Some(WhyNot::NoView),
                // Our list says enough about it to write it, and the game has it.
                Some(false) if !part.needs_more() || later(&part.group).is_some() => {
                    Some(WhyNot::NotRead)
                }
                Some(_) => (!part.to_choose().is_empty()).then_some(WhyNot::NeedsValue),
            }
        };
        let name = format!("{} {} {of_bevy}", part.name, split(of_bevy));
        Self {
            kind,
            part,
            words: search::Words::new(&name, group),
            why_not,
        }
    }

    /// Says why the thing cannot get it, or nothing when it can.
    fn reason(&self, target: &Target) -> Option<SharedString> {
        Some(match self.why_not? {
            WhyNot::IsThere if target.chosen.are_several() => {
                Text::new("add_component.are_there").into()
            }
            WhyNot::IsThere => Text::new("add_component.is_there").into(),
            WhyNot::NoView => Text::new("add_component.no_view").into(),
            WhyNot::NotRead => later(&self.part.group)
                .unwrap_or(Text::new("add_component.not_read"))
                .into(),
            WhyNot::NotBuilt => Text::new("add_component.not_built").into(),
            WhyNot::NeedsValue => {
                let values = self.part.to_choose().join(", ");
                Text::new("add_component.needs_value").with(&[("values", &values)])
            }
        })
    }
}

/// Says when the parts of a group come that the 3D view cannot show yet.
fn later(group: &str) -> Option<Text> {
    Some(match group {
        "menus" | "controls" => Text::new("add_component.later.menus"),
        "sound" => Text::new("add_component.later.sound"),
        "states" => Text::new("add_component.later.states"),
        _ => return None,
    })
}

fn group_name(key: &str) -> &'static str {
    let mut all = bevy_names::groups();
    all.find(|(known, _)| *known == key)
        .map_or("", |(_, name)| name)
}

/// Divides a name of Bevy into its words: `Screen Space Reflections` for `ScreenSpaceReflections`.
fn split(name: &str) -> String {
    let mut words = String::new();
    let mut before = ' ';
    for letter in name.chars() {
        if letter.is_uppercase() && !before.is_uppercase() {
            words.push(' ');
        }
        words.push(letter);
        before = letter;
    }
    words
}

fn icon(group: &str) -> IconName {
    match group {
        LATELY => IconName::Clock,
        "place" => IconName::Move,
        "look" => IconName::Box,
        "light" => IconName::Sun,
        "camera" => IconName::Video,
        "effects" => IconName::Eye,
        "sound" => IconName::Volume2,
        "animation" => IconName::Spline,
        "text" => IconName::Type,
        "menus" => IconName::PanelTop,
        "controls" => IconName::SlidersHorizontal,
        "input" => IconName::MousePointer2,
        "states" => IconName::Play,
        "scenes" => IconName::File,
        "tests" => IconName::Search,
        _ => IconName::Settings,
    }
}

/// Returns the first paragraph of what Bevy says, without the marks of its text.
fn first_words(help: &str) -> String {
    let first = help.trim().split("\n\n").next().unwrap_or_default();
    let mut words = String::new();
    let mut rest = first;
    while let Some((text, link)) = rest.split_once("](") {
        words.push_str(text);
        rest = link.split_once(')').map_or("", |(_, rest)| rest);
    }
    words.push_str(rest);
    words.retain(|sign| !matches!(sign, '`' | '[' | ']'));
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl PartList {
    fn new(
        target: Target,
        lately: &[String],
        list: Entity<CommandState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let entries: Vec<_> = bevy_names::to_add()
            .map(|(kind, part)| Entry::new(kind, part, &target))
            .collect();
        let row = |kind: &String| entries.iter().position(|entry| entry.kind == kind);
        let lately = lately.iter().filter_map(row).collect();
        let mut this = Self {
            target,
            entries,
            lately,
            group: "",
            typed: String::new(),
            sections: Vec::new(),
            _redraws: cx.observe(&list, |_, _, cx| cx.notify()),
            list,
            selected: Rc::default(),
            about: ScrollHandle::default(),
        };
        this.group = this.groups().first().map_or("", |(key, _, _)| key);
        this
    }

    /// Returns the groups that have parts, each with their number. Those that the thing can get something of come
    /// first.
    fn groups(&self) -> Vec<(&'static str, SharedString, usize)> {
        let all = bevy_names::groups();
        let all = all.map(|(key, name)| (key, name.into(), self.rows_of(key).len()));
        let mut groups: Vec<_> = all.filter(|(_, _, count)| *count > 0).collect();
        groups.sort_by_key(|(key, _, _)| !self.has_something(key));
        if !self.lately.is_empty() {
            let name = Text::new("add_component.lately").into();
            groups.insert(0, (LATELY, name, self.lately.len()));
        }
        groups
    }

    /// Says once for a whole group why nothing of it can come.
    fn heading(&self, key: &str, name: &SharedString) -> SharedString {
        match self.later_as_a_whole(key) {
            Some(why) => format!("{name}. {}", SharedString::from(why)).into(),
            None => name.clone(),
        }
    }

    /// Says when a group comes of which the 3D view can show nothing yet.
    fn later_as_a_whole(&self, group: &str) -> Option<Text> {
        let why = later(group)?;
        let mut all = self.entries.iter().filter(|it| it.part.group == group);
        all.all(|it| it.why_not == Some(WhyNot::NotRead))
            .then_some(why)
    }

    /// Whether a group has a part that can come, or that the thing has already.
    fn has_something(&self, group: &str) -> bool {
        let mut all = self.entries.iter().filter(|it| it.part.group == group);
        all.any(|it| matches!(it.why_not, None | Some(WhyNot::IsThere)))
    }

    fn rows_of(&self, group: &str) -> Vec<usize> {
        if group == LATELY {
            return self.lately.clone();
        }
        let all = self.entries.iter().enumerate();
        all.filter(|(_, entry)| entry.part.group == group)
            .map(|(row, _)| row)
            .collect()
    }

    /// Sorts the parts below headings: the open group, all groups without room for them, or what was found.
    fn divide(&self, is_wide: bool) -> Vec<Section> {
        if !self.typed.trim().is_empty() {
            let found = search::find(self.entries.iter().map(|entry| &entry.words), &self.typed);
            let count = u64::try_from(found.len()).unwrap_or(u64::MAX);
            let heading = Text::new("add_component.found").count(count, &[]);
            let is_some = !found.is_empty();
            return is_some
                .then_some(Section {
                    heading,
                    rows: found,
                })
                .into_iter()
                .collect();
        }
        let groups = self.groups().into_iter();
        let groups = groups.filter(|(key, _, _)| !is_wide || *key == self.group);
        let sections = groups.map(|(key, name, _)| Section {
            heading: self.heading(key, &name),
            rows: self.rows_of(key),
        });
        sections.collect()
    }

    fn entry(&self, at: IndexPath) -> Option<&Entry> {
        let row = self.sections.get(at.section)?.rows.get(at.row)?;
        self.entries.get(*row)
    }

    fn search(&mut self, typed: &str, cx: &mut Context<Self>) {
        typed.clone_into(&mut self.typed);
        self.selected.set(IndexPath::default());
        self.read_anew();
        cx.notify();
    }

    fn open_group(&mut self, group: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.group = group;
        self.typed.clear();
        self.selected.set(IndexPath::default());
        self.read_anew();
        // The arrow keys go on in the list, from its first row.
        self.list.focus_handle(cx).focus(window, cx);
        let list = self.list.clone();
        // The list tells this view at once that its field is empty, so it waits until the click is done.
        window.defer(cx, {
            let list = list.clone();
            move |window, cx| list.update(cx, |list, cx| list.set_query("", window, cx))
        });
        window.on_next_frame(move |window, cx| {
            list.update(cx, |list, cx| {
                list.set_selected_index(Some(IndexPath::default()), window, cx);
            });
        });
        cx.notify();
    }

    fn confirm(&self, at: IndexPath, window: &mut Window, cx: &mut App) {
        let Some(entry) = self.entry(at).filter(|entry| entry.why_not.is_none()) else {
            return;
        };
        let (kind, part, target) = (entry.kind, entry.part, self.target.clone());
        // It gives the focus back, and after that a question can take it.
        window.close_dialog(cx);
        window.defer(cx, move |window, cx| choose(kind, part, target, window, cx));
    }

    fn item(&self, at: IndexPath, entry: &Entry) -> CommandItem {
        let (name, of_bevy) = (&entry.part.name, bevy_names::short(entry.kind));
        let label = match entry.reason(&self.target) {
            Some(_) if self.is_said_above(entry) => format!("{name}, {of_bevy}").into(),
            Some(reason) => format!("{name}, {of_bevy}. {reason}").into(),
            None => SharedString::from(format!("{name}, {of_bevy}")),
        };
        let (icon, why_not) = (icon(&entry.part.group), entry.why_not);
        let name = SharedString::from(name.clone());
        let selected = Rc::clone(&self.selected);
        // A row that GPUI Kit calls disabled is out of reach for the arrow keys.
        CommandItem::new().label(label).child(move |_, cx| {
            let muted = cx.theme().muted_foreground;
            h_flex()
                .flex_row_dir(cx)
                .relative()
                .w_full()
                .pe(rems(palette::BAR), cx)
                .gap_2()
                .text_normal()
                .when(why_not.is_some(), |row| row.text_color(muted))
                .when(selected.get() == at, |row| {
                    row.child(palette::chosen_row(cx))
                })
                .child(Icon::new(icon).small().flex_shrink_0())
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .justify_between()
                        .flex_1()
                        .min_w_0()
                        .gap_x_3()
                        .child(div().min_w_0().child(name.clone()))
                        .child(
                            div()
                                .min_w_0()
                                .text_small()
                                .text_color(muted)
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(of_bevy),
                        ),
                )
                .when(why_not == Some(WhyNot::IsThere), |row| {
                    row.child(Icon::new(IconName::Check).xsmall().flex_shrink_0())
                })
        })
    }

    /// Whether the heading says for the whole group why it cannot come.
    fn is_said_above(&self, entry: &Entry) -> bool {
        self.typed.trim().is_empty()
            && entry.why_not == Some(WhyNot::NotRead)
            && self.later_as_a_whole(&entry.part.group).is_some()
    }

    /// Says what the chosen part is, what comes with it, and why the thing cannot get it.
    fn about(&self, room: f32, cx: &App) -> AnyElement {
        let about = v_flex()
            .id("about-part")
            .test_support()
            .h(rems(room))
            .flex_shrink_0()
            .ps(rems(1.), cx)
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_normal();
        let Some(entry) = self.entry(self.selected.get()) else {
            return about.into_any_element();
        };
        let part = entry.part;
        let known = self.target.known.as_ref();
        let help = known.and_then(|known| known.get(entry.kind)?.help.as_ref());
        let help = part.says.clone().or_else(|| {
            let help = Foreign::<String>::from(first_words(help?.as_str()));
            Some(help.to_string())
        });
        let brings = bevy_names::brings(entry.kind).join(", ");
        let mut needs = Vec::new();
        let missing = self.target.chosen.missing(entry.kind, part);
        let missing = missing.filter(|_| entry.why_not.is_none());
        if part.is_for_camera() && self.target.chosen.has_no_camera(entry.kind) {
            needs.push(Text::new("add_component.for_camera"));
        }
        if entry.why_not.is_none() && self.target.is_only_in_game(entry.kind, part) {
            needs.push(Text::new("add_component.only_in_game"));
        }
        if !part.needs.is_empty() || !part.code.is_empty() {
            needs.push(Text::new("add_component.needs_more"));
        }
        if part.computer().is_some() {
            needs.push(Text::new("add_component.needs_computer"));
        }
        let others = self.target.chosen.who_not(entry.kind, part);
        let others = others.filter(|_| entry.why_not.is_none());
        let needs = needs.into_iter().map(SharedString::from);
        let needs: Vec<_> = others.into_iter().chain(needs).collect();
        let needs = needs.join(" ");
        let why_not = entry.reason(&self.target);
        let why_not = why_not.filter(|_| !self.is_said_above(entry));
        let brings = (!brings.is_empty()).then(|| {
            let words = Text::new("add_component.brings").with(&[("parts", &brings)]);
            muted("brings", words, cx).into_any_element()
        });
        let needs = (!needs.is_empty()).then(|| muted("needs", needs, cx).into_any_element());
        let parts = [
            Some(heading("part", part.name.clone()).into_any_element()),
            // Before the help, which can be long.
            missing.map(|it| text("belongs-on", it.says()).into_any_element()),
            why_not.map(|why| {
                let why = LiveRegion::new("why-not", why).w_full();
                div().child(why).into_any_element()
            }),
            help.map(|help| text("help", help).into_any_element()),
            brings,
            needs,
        ];
        let words = reading::text("about-words", &self.about, parts.into_iter().flatten());
        about.child(words).into_any_element()
    }

    /// The next part is read from its first line.
    fn read_anew(&self) {
        self.about.set_offset(Point::default());
    }

    fn bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        // What is found comes from every group.
        let finds = !self.typed.trim().is_empty();
        let items = self.groups().into_iter().map(|(key, name, count)| {
            let mut row = SidebarMenuItem::new(name);
            // GPUI Kit 1.2.0 cuts the ring of the focus off here.
            row.style().overflow.x = Some(Overflow::Visible);
            row.id(SharedString::from(format!("group-{key}")))
                .icon(icon(key))
                .active(key == self.group && !finds)
                .suffix(move |_, cx| {
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(count.to_string())
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_group(key, window, cx);
                }))
        });
        Sidebar::new("component-groups")
            .collapsible(false)
            .w(rems(15.))
            // The list around it cuts as well, so the ring gets room.
            .child(SidebarMenu::new().px_1().children(items))
    }
}

impl Render for PartList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_wide = window.viewport_size().width >= window.rem_size() * WIDE;
        self.sections = self.divide(is_wide);
        let sections: Vec<_> = self.sections.iter().enumerate().collect();
        let groups = sections.into_iter().map(|(section, shown)| {
            let rows = shown.rows.iter().enumerate();
            let items = rows.filter_map(|(row, entry)| {
                let at = IndexPath::new(row).section(section);
                Some(self.item(at, self.entries.get(*entry)?))
            });
            CommandGroup::new()
                .label(shown.heading.clone())
                .items(items)
        });
        let groups: Vec<_> = groups.collect();
        let asks = self.target.chosen.asks();
        let about = cx.weak_entity();
        let (typed, chosen, confirmed) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let list = self.list.clone();
        let size = window.viewport_size();
        let is_low = size.height < window.rem_size() * super::LOW;
        let for_about = if is_low { ABOUT_LOW } else { ABOUT };
        // It keeps its height, so that nothing jumps from one group to another.
        let height = (size.height - palette::top(window, cx) * 2.).min(scaled(560., cx));
        let command = Command::new(&self.list)
            .large()
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            .filterable(false)
            .placeholder(asks.clone())
            .aria_label(asks.clone())
            .h(height)
            .max_h(height)
            .on_query(move |query, _, cx| {
                update(&typed, cx, |this, cx| this.search(query, cx));
            })
            .on_select(move |at, _, cx| {
                update(&chosen, cx, |this, cx| {
                    if this.selected.replace(at) != at {
                        this.read_anew();
                    }
                    cx.notify();
                });
            })
            .on_confirm(move |at, window, cx| {
                update(&confirmed, cx, |this, cx| this.confirm(at, window, cx));
            })
            .empty(|_, _, _| {
                v_flex()
                    .items_center()
                    .p_6()
                    .text_normal()
                    .child(LiveRegion::new(
                        "nothing",
                        Text::new("add_component.nothing"),
                    ))
            })
            .footer(move |_, _, cx| {
                let about = about
                    .upgrade()
                    .map(|view| view.read(cx).about(for_about, cx));
                let hints = (!is_low).then(|| hints(cx));
                v_flex().flex_shrink_0().children(about).children(hints)
            });
        let command = groups.into_iter().fold(command, Command::group);
        // The arrow keys belong to the list, and the page keys read on below it.
        reading::scrolls_with_keys(h_flex(), &self.about)
            .id("add-component")
            .test_support()
            .role(Role::Search)
            .aria_label(asks)
            .flex_row_dir(cx)
            .items_stretch()
            .w_full()
            .h(height)
            .children(is_wide.then(|| self.bar(cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    // A click that adds nothing takes the focus away from the field.
                    .capture_any_mouse_down(move |_, window, cx| {
                        let list = list.clone();
                        window.defer(cx, move |window, cx| {
                            list.focus_handle(cx).focus(window, cx);
                        });
                    })
                    .child(command),
            )
    }
}

/// Says what the keys do.
fn hints(cx: &App) -> impl IntoElement + use<> {
    let words = [
        Text::new("add.arrows"),
        Text::new("add_component.enter"),
        Text::new("add_component.search"),
    ];
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_x_4()
        .px_4()
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .text_small()
        .text_color(cx.theme().muted_foreground)
        .children(words.map(SharedString::from))
}

fn update(
    list: &WeakEntity<PartList>,
    cx: &mut App,
    change: impl FnOnce(&mut PartList, &mut Context<PartList>),
) {
    // Fails when the window closed, and then nobody waits for the answer.
    drop(list.update(cx, change));
}

#[cfg(test)]
mod tests {
    use super::{first_words, split};

    #[test]
    fn a_name_of_bevy_is_found_by_its_words() {
        assert_eq!(
            split("ScreenSpaceReflections").trim(),
            "Screen Space Reflections"
        );
        assert_eq!(split("Camera3d").trim(), "Camera3d");
    }

    #[test]
    fn the_words_of_bevy_lose_their_marks() {
        let help = "A [`Lamp`](crate::Lamp) that\nshines. See [`Sun`].\n\nMore of it.";
        assert_eq!(first_words(help), "A Lamp that shines. See Sun.");
        assert_eq!(first_words(""), "");
    }
}
