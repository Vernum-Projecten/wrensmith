// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The field of a value that names a file: a list with the files of its kind, and a mark when its own is not there.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::base::actions::SelectDown;
use gpui_kit::component::IndexPath;
use gpui_kit::component::searchable_list::{
    SearchableListDelegate, SearchableListItem, SearchableVec,
};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, SharedString, Styled, Task, Window, div,
};
use wrensmith_link::message::SceneEdit;
use wrensmith_project::scenes::{self, AssetFile, FileKind, IsThere};
use wrensmith_project::{Foreign, ProjectRoot};

use super::content::Field;
use super::editing::Key;
use super::fields::Editor;
use super::{Inspector, Shows, texts};
use crate::language::Text;
use crate::scenes::add;
use crate::scenes::look::{Missing, Patience};
use crate::scenes::parts;
use crate::{tasks, tools};

/// The value of a line that only says something.
const NOTE: &str = "\n";

/// The files that the values of a thing can name.
#[derive(Default)]
pub(super) struct Files {
    /// What the last look found.
    found: BTreeMap<FileKind, Listed>,
    looks: BTreeSet<FileKind>,
    patience: Patience,
    /// The named files that are not there.
    gone: BTreeSet<String>,
    look: Option<Task<()>>,
    /// A look ends with this, because nobody waits for it any more.
    is_open: Arc<()>,
}

/// What the lines of a list are made of. With many files they take long, so they are made anew only when this differs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Lines {
    pub(super) kind: FileKind,
    inside: &'static str,
    /// The file of the value, as the file of the scene has it.
    pub(super) now: String,
    is_optional: bool,
    is_gone: bool,
    /// The look that found them. A closed list has only the line of its value.
    look: Option<u64>,
    is_open: bool,
}

/// The lines of a list, with what somebody searches there.
///
/// NOTE: gpui-component 1.2.0, `SelectState`: new lines stand there without the search, and `set_selected_value`
/// empties it.
pub(super) struct FileList {
    lines: SearchableVec<FileChoice>,
    search: Rc<RefCell<String>>,
}

impl FileList {
    /// Makes the lines, and leaves out what does not fit the search.
    pub(super) fn new(
        all: Vec<FileChoice>,
        search: &Rc<RefCell<String>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut lines = SearchableVec::new(all);
        let words = search.borrow().clone();
        // It is done when this returns.
        drop(lines.perform_search(&words, window, cx));
        Self {
            lines,
            search: search.clone(),
        }
    }
}

impl SearchableListDelegate for FileList {
    type Item = FileChoice;

    fn items_count(&self, section: usize) -> usize {
        self.lines.items_count(section)
    }

    fn item(&self, ix: IndexPath) -> Option<&FileChoice> {
        self.lines.item(ix)
    }

    fn position<V>(&self, value: &V) -> Option<IndexPath>
    where
        FileChoice: SearchableListItem<Value = V>,
        V: PartialEq,
    {
        self.lines.position(value)
    }

    fn perform_search(&mut self, words: &str, window: &mut Window, cx: &mut App) -> Task<()> {
        words.clone_into(&mut self.search.borrow_mut());
        self.lines.perform_search(words, window, cx)
    }
}

struct Listed {
    look: u64,
    all: Vec<AssetFile>,
    /// Why a file can be missing in the list.
    missing: Option<Missing>,
}

impl Listed {
    fn is_as(&self, other: &Self) -> bool {
        self.all == other.all && self.missing == other.missing
    }
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FileChoice {
    /// As the value names it, and empty for no file.
    value: String,
    title: SharedString,
    size: Option<SharedString>,
    is_gone: bool,
}

impl SearchableListItem for FileChoice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        self.is_gone.then(|| {
            Gone {
                name: self.title.clone(),
            }
            .into_any_element()
        })
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = self.size.clone().map(|size| {
            div()
                .flex_shrink_0()
                .text_color(cx.theme().muted_foreground)
                .child(size)
        });
        h_flex()
            .flex_row_dir(cx)
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(if self.is_gone {
                let name = self.title();
                div().flex_1().min_w_0().child(Gone { name })
            } else {
                div().flex_1().min_w_0().truncate().child(self.title())
            })
            .children(size)
    }

    fn value(&self) -> &String {
        &self.value
    }

    fn disabled(&self) -> bool {
        self.value == NOTE
    }

    /// Why a file can be missing counts for every search.
    fn matches(&self, words: &str) -> bool {
        self.value == NOTE || self.title.to_lowercase().contains(&words.to_lowercase())
    }
}

/// The name of a file that is not there.
#[derive(IntoElement)]
pub(super) struct Gone {
    pub(super) name: SharedString,
}

impl gpui_kit::RenderOnce for Gone {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let danger = cx.theme().danger;
        h_flex()
            .flex_row_dir(cx)
            .min_w_0()
            .gap_1()
            .text_color(danger)
            .child(Icon::new(IconName::TriangleAlert).xsmall().flex_shrink_0())
            .child(div().min_w_0().truncate().child(self.name))
    }
}

impl FileChoice {
    fn nothing() -> Self {
        Self {
            value: String::new(),
            title: Text::new("inspector.files.nothing").into(),
            size: None,
            is_gone: false,
        }
    }

    fn note(words: Text) -> Self {
        Self {
            value: NOTE.to_owned(),
            title: words.into(),
            size: None,
            is_gone: false,
        }
    }
}

impl Inspector {
    /// Whether a file that a value names is not there.
    pub(super) fn is_gone(&self, file: Option<&str>) -> bool {
        file.is_some_and(|file| self.files.gone.contains(file))
    }

    /// Says what the list of a value shows now.
    pub(super) fn lines_of(&self, key: &Key, field: &Field, cx: &App) -> Option<Lines> {
        let Field::File {
            kind,
            inside,
            now,
            is_optional,
        } = field
        else {
            return None;
        };
        let editor = self.editors.get(key);
        let is_open = editor.is_some_and(|editor| editor.is_file_list_open(cx));
        let look = self.files.found.get(kind).map(|listed| listed.look);
        Some(Lines {
            kind: *kind,
            inside,
            now: now.clone(),
            is_optional: *is_optional,
            is_gone: self.files.gone.contains(now),
            look: look.filter(|_| is_open),
            is_open,
        })
    }

    /// Makes the lines of a list. Before the first look it has only the file of the value itself.
    pub(super) fn file_choices(&self, lines: &Lines) -> Vec<FileChoice> {
        let Lines { inside, now, .. } = lines;
        let empty = lines.is_optional.then(FileChoice::nothing);
        let mut all: Vec<_> = empty.into_iter().collect();
        let listed = self.files.found.get(&lines.kind);
        let listed = listed.filter(|_| lines.is_open);
        let found = listed.map_or(&[][..], |listed| &listed.all);
        let found = found.iter().map(|file| FileChoice {
            value: format!("{}{inside}", file.path),
            title: shown(&file.path),
            size: Some(size_of(file.size)),
            is_gone: false,
        });
        let found: Vec<_> = found.collect();
        // Nothing happened to a file only because a look did not come to it.
        if !now.is_empty() && !found.iter().any(|one| one.value == *now) {
            let file = now.strip_suffix(inside).unwrap_or(now);
            all.push(FileChoice {
                value: now.clone(),
                title: shown(file),
                size: None,
                is_gone: lines.is_gone,
            });
        }
        let note = match listed {
            None => Some(Text::new("inspector.files.looks")),
            Some(listed) if listed.missing.is_some() => Some(add::about(listed.missing)),
            Some(_) if found.is_empty() => Some(match lines.kind {
                FileKind::Picture => Text::new("inspector.files.no_picture"),
                FileKind::Model => Text::new("inspector.files.no_model"),
                FileKind::Sound => Text::new("inspector.files.no_sound"),
                FileKind::Font => Text::new("inspector.files.no_font"),
                _ => Text::new("inspector.files.no_file"),
            }),
            Some(_) => None,
        };
        all.extend(found);
        all.extend(note.map(FileChoice::note));
        all
    }

    pub(super) fn file_editor(
        key: Key,
        lines: Lines,
        all: Vec<FileChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Editor {
        let (kind, search) = (lines.kind, Rc::default());
        let items = FileList::new(all, &search, window, cx);
        let select = cx.new(|cx| {
            let mut select = SelectState::new(items, None, window, cx).searchable(true);
            select.set_selected_value(&lines.now, window, cx);
            select
        });
        // GPUI Kit does not tell that the list opens. It takes the keyboard then.
        let closed = select.focus_handle(cx);
        let (is_closed, was_open) = (closed.clone(), Cell::new(false));
        let opened = key.clone();
        let turns = cx.observe_in(&select, window, move |this, select, window, cx| {
            let is_open = select.focus_handle(cx) != is_closed;
            if was_open.replace(is_open) == is_open {
                return;
            }
            if is_open {
                this.look_for_files(kind, window, cx);
            }
            this.put_back(&opened, window, cx);
        });
        let hears = cx.subscribe_in(
            &select,
            window,
            move |this, _, event: &SelectEvent<FileList>, window, cx| {
                let SelectEvent::Confirm(Some(file)) = event else {
                    return;
                };
                this.choose_file(&key, file, window, cx);
            },
        );
        Editor::File {
            select,
            closed,
            lines,
            search,
            _hears: [turns, hears],
        }
    }

    /// Looks for all files of a kind, because somebody opened their list.
    fn look_for_files(&mut self, kind: FileKind, window: &mut Window, cx: &mut Context<Self>) {
        self.look_at_the_files(window, cx);
        let Some(game) = self.project.read(cx).game_folder() else {
            return;
        };
        if !self.files.looks.insert(kind) {
            return;
        }
        let (mut patience, is_open) = (self.files.patience, Arc::downgrade(&self.files.is_open));
        let disk = tools::disk(cx);
        let look = move || {
            disk.begins();
            let goes_on = || is_open.strong_count() > 0;
            let game = ProjectRoot::open(&game);
            let found = game.map(|game| scenes::find_kind(&game, kind, patience.time(), &goes_on));
            let listed = match found {
                Ok(Some(found)) => Some(Listed {
                    look: 0,
                    missing: patience.judge(found.stopped, found.incomplete),
                    all: found.all,
                }),
                // Nobody hears this answer.
                Ok(None) => None,
                Err(error) => {
                    tracing::warn!(%error, "nobody can look at the files of the game");
                    Some(Listed {
                        look: 0,
                        all: Vec::new(),
                        missing: Some(Missing::NotRead),
                    })
                }
            };
            (listed, patience)
        };
        let look = tasks::on_own_thread("the files of a kind", look, cx);
        cx.spawn_in(window, async move |this, cx| {
            let (listed, patience) = look.await;
            // Fails when the panel is gone.
            drop(this.update_in(cx, |this, window, cx| {
                this.files.looks.remove(&kind);
                this.files.patience = patience;
                if let Some(mut listed) = listed {
                    let before = this.files.found.get(&kind);
                    // Most looks find the same files again.
                    listed.look = match before {
                        Some(before) if before.is_as(&listed) => before.look,
                        Some(before) => before.look.wrapping_add(1),
                        None => 0,
                    };
                    this.files.found.insert(kind, listed);
                }
                this.fill(false, window, cx);
                cx.notify();
            }));
        })
        .detach();
    }

    /// Looks whether the files that the thing names are there.
    pub(super) fn look_at_the_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let rows = shown.content.parts.iter();
        let rows = rows.flat_map(|part| part.rows.iter().chain(&part.more));
        // The colour of a shape says it in its own words.
        let names = rows.filter(|row| row.file.is_none());
        let names: BTreeSet<String> = names.filter_map(|row| row.asset.clone()).collect();
        let Some(game) = self.project.read(cx).game_folder() else {
            return;
        };
        if names.is_empty() {
            self.files.gone.clear();
            self.files.look = None;
            return;
        }
        let look = move || {
            let game = ProjectRoot::open(&game).ok()?;
            let all = scenes::are_there(&game, names.iter().map(String::as_str));
            let all = names.into_iter().zip(all);
            let gone = all.filter_map(|(name, is)| (is == IsThere::No).then_some(name));
            Some(gone.collect::<BTreeSet<_>>())
        };
        let look = tasks::on_own_thread("the named files", look, cx);
        self.files.look = Some(cx.spawn_in(window, async move |this, cx| {
            let gone = look.await.unwrap_or_default();
            // Fails when the panel is gone.
            drop(this.update_in(cx, |this, window, cx| {
                if this.files.gone != gone {
                    this.files.gone = gone;
                    this.fill(false, window, cx);
                    cx.notify();
                }
            }));
        }));
    }

    fn choose_file(&self, key: &Key, file: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Shows::Thing(shown), Some(row)) = (&self.shows, self.row(key)) else {
            return;
        };
        let Field::File {
            now, is_optional, ..
        } = &row.field
        else {
            return;
        };
        if now == file {
            return;
        }
        let value = match (file, is_optional) {
            ("", _) => "None".to_owned(),
            (file, true) => format!("Some({})", texts::text_for_file(file)),
            (file, false) => texts::text_for_file(file),
        };
        let edit = SceneEdit::SetValue {
            things: vec![shown.thing],
            part: key.part.as_str().into(),
            field: key.way.as_str().into(),
            value: value.into(),
        };
        let path = file.rsplit_once('#').map_or(file, |(path, _)| path);
        let feature = scenes::feature_for(Path::new(path));
        let scene = shown.scene.clone();
        parts::set_file(
            &self.project,
            scene,
            shown_name(path),
            edit,
            feature,
            window,
            cx,
        );
        // Until the scene has it, the field shows what the scene has. A person can still say no.
        let (own, key) = (cx.weak_entity(), key.clone());
        window.defer(cx, move |window, cx| {
            // Fails when the panel is gone.
            drop(own.update(cx, |this, cx| this.put_back(&key, window, cx)));
        });
    }
}

/// Marks the first of the new lines when none is marked, so that Enter takes it. A search does that by itself.
pub(super) fn choose_the_first(
    select: &Entity<SelectState<FileList>>,
    window: &mut Window,
    cx: &mut App,
) {
    if select.read(cx).selected_index(cx).is_none() {
        window.dispatch_action(Box::new(SelectDown), cx);
    }
}

fn shown(path: &str) -> SharedString {
    Foreign::from(path.to_owned()).to_string().into()
}

fn shown_name(path: &str) -> SharedString {
    shown(path.rsplit('/').next().unwrap_or(path))
}

/// Says how large a file is, as a person compares them.
fn size_of(bytes: u64) -> SharedString {
    const KILO: u64 = 1000;
    // What is taken off first lets the number go up only from the half.
    let (number, unit) = match bytes {
        0..KILO => (bytes, "B"),
        KILO..999_500 => (bytes.saturating_sub(499).div_ceil(KILO), "KB"),
        _ => (bytes.saturating_sub(499_999).div_ceil(KILO * KILO), "MB"),
    };
    format!("{number} {unit}").into()
}

#[cfg(test)]
mod tests {
    use super::size_of;

    #[test]
    fn a_size_has_one_short_number() {
        let sizes = [
            (0, "0 B"),
            (999, "999 B"),
            (1_600, "2 KB"),
            (999_600, "1 MB"),
            (2_400_000, "2 MB"),
        ];
        for (bytes, words) in sizes {
            assert_eq!(size_of(bytes), words);
        }
    }
}
