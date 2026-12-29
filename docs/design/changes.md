<!-- SPDX-FileCopyrightText: 2026 Wrensmith contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Changes to the designs

All 61 screens were held against the 129 component pages of GPUI Kit 1.2.0, its design guide
and our own [menus](../menus.md) on 2026-12-29. Nothing was run, so each point is tried again
when the screen is built. A screen leaves this list when its picture is updated.

Trust, Template and Undo history work as drawn. Six screens need more than a detail, and are
marked **redraw**. The others need small changes.

## For every screen

- The menus are File, Edit, Add, View, Game, Task, Tools, Window and Help. The pictures show
  older names. One word for one command, taken from [menus.md](../menus.md).
- Shortcuts are written by `Kbd`: `⌘P` on macOS and `Ctrl+P` on Windows and Linux.
- Buttons with only an icon get a name and a tooltip. A button that asks for more gets `…`.
- Draw the smallest window and 200% text: what goes into a menu, what scrolls and what
  stands below each other.
- Full pages, such as Review, Git and the Profiler, open as a tab in the middle. The way back
  is the other tab.
- On or off is a `Switch`. One of a few is a `ToggleGroup`. A value that the game works out is
  text and no field.
- A step that runs shows a `Spinner`. Colour is never the only sign.
- Themes: light, dark and strong contrast. Everforest and Tokyo Night only when their
  licences allow it.

## Panels, trees, windows and navigation

### The shared frame

- Menu names: the pictures show File, Edit, View, Entity, Assets, Game, Agent, Window, Help.
  `menus.md` has File, Edit, Add, View, Game, Task, Tools, Window, Help. Redraw with the names
  of menus.md.
- Assets panel: the picture puts it under the scene tree and the 3D view, but not under the
  inspector. Dock has two forms only: under the centre, or under both side docks (base/dock,
  set_bottom_dock_spans_sides). To keep the drawing, put scene tree, view and assets as splits
  in the centre and only the inspector in a side dock. The tree and assets then lose the
  built-in dock collapse button. Otherwise change the drawing to one of the two forms.
- Top bar in a narrow window: Toolbar and TitleBar have no overflow menu, and TitleBar lets
  wide content be cut off (toolbar.rs, title_bar.rs). Draw which buttons move into a menu at
  800 x 500, the smallest window in main_window.rs, and at 200% text.
- The + beside the last scene tab: DockSkin puts panel buttons at the far right of the tab bar,
  next to zoom (dock/tab_panel.rs, suffix). Draw + there, or we write our own tab bar.
- The mode buttons without words (globe, cross, speaker, sliders) need names. The design guide
  asks for an accessible name and a tooltip on each icon button.

### Home ([picture](home.jpg))

- The three texts under Learn are underlined links. The design guide allows a Link only for
  something outside the app. If they open our own help, make them rows or buttons.
- Two primary buttons, New project and Continue. The design guide and our rules allow one, the
  one that Enter presses.
- Open folder and Get from Git need another step, so they get an ellipsis (design guide). The
  menu calls the first one Open project…, so use one name.
- Missing tools have a cross here and three dots on the Setup screen. Use one sign for the same
  state.
- Draw the narrow window: the right column has to go below the projects, or be hidden.

### New project ([picture](new-project.jpg))

- Choose opens a folder window, so it becomes Choose… (design guide).
- Draw the narrow window: four large cards beside a fixed side panel do not fit at 200% text.

### Setup ([picture](setup.jpg))

- Command line tools from Apple exists on macOS only. Draw what Windows and Linux show in its
  place (ADR 0027).
- Change and Choose open a chooser, so they get an ellipsis (design guide).
- If How to install opens a web page, the design guide wants a Link.

### First build ([picture](first-build.jpg))

- Play looks usable while the game is still being built. The design guide says a control shows
  whether it is available: draw it disabled.

### Scene ([picture](scene.jpg))

- Tree: a plain click on a thing with children selects it and also opens or closes it
  (gpui-base tree.rs, on_entry_click). The drawing implies that only the arrow does that. Keep
  the drawing and catch the click ourselves, or accept the behaviour.
- Message box: a Popover closes on an outside click by default. Add another item needs a click
  in the 3D view, so set overlay_closable(false) and state that Escape or the cross closes it.

### Empty project ([picture](empty-project.jpg))

- Make ground uses terrain, which `menus.md` puts at Later. In the first version this card has
  no working feature, so leave it out until then.
- Choose files becomes Choose files… (design guide).

### Layout ([picture](layout.jpg)), **redraw**

- The loose Materials panel cannot exist. Dock has no floating panel or window; its own page
  calls this a capability gap (base/dock, How this compares). Draw a tab being dragged: the
  preview is only the title (dock/tab_panel.rs, DragPanelPreview).
- The place where it lands is a plain coloured area. DockSkin draws no words or dashed line, so
  remove Place it here, or we write our own renderer.
- Layout Second screen: one Dock lives in one window. This needs a second window with its own
  Dock, saved separately. menus.md puts it at Later, so take it out of the first version.
- Put everything back is Reset the layout in `menus.md`, and Save this layout is Save the
  layout. Use the names of menus.md.
- Four views uses a check mark as its icon and hidden panels use a plus. A PopupMenu item has a
  check or no check: draw one style for on and off.
- Cmd 1 to Cmd 5 are not in `menus.md`. Add them there or remove them.

### Shortcuts ([picture](shortcuts.jpg))

- Shortcut signs: Kbd writes ⌘P on macOS and Ctrl+P on Windows and Linux (kbd.rs). The pictures
  write Cmd P. The component wins, also in all menus.
- Find anything is Cmd P here and Command palette… is Mod+Shift+P in `menus.md`. Choose one
  name and one shortcut.
- Names differ from `menus.md`: Look at the selection is Focus on the selection, Make another
  is Duplicate.
- The row with the conflict is taller. DataTable uses one row height for all rows
  (table/state.rs), so use the simple Table or a List with variable_item_height, or put the
  warning in its own column.

### Windows ([picture](windows.jpg))

- The menu bar scrolls when it does not fit (app_menu_bar.rs). Drop the project name from the
  middle first in a narrow window, and draw that.
- TitleBar has a fixed height of 34 pixels (TITLE_BAR_HEIGHT). At 200% text the menu words need
  more, so its height has to follow the text.

### Linux light ([picture](linux-light.jpg))

- The first menu is Wrensmith. `menus.md` has that menu on macOS only. Show the icon, as on the
  Windows picture.
- Window buttons: TitleBar draws flat buttons and follows the desktop's own order and side, so
  they may stand at the left or be missing (title_bar.rs). The three round buttons are only an
  example.
- When the system draws its own title bar, TitleBar hides its buttons (title_bar.rs). Then
  there are two bars; note this in the design.

### Right click ([picture](right-click.jpg))

- Our rule makes this a NativeMenu. Its items hold a name, icon, check and disabled state, and
  no shortcut or danger colour (native_menu/mod.rs). Draw it without shortcuts and without a
  coloured cross on macOS and Windows, or change the rule to a ContextMenu, which has both.
- Names differ from `menus.md`: Look at it is Focus, Make another is Duplicate, Put in a folder
  is Group, Ask the agent about this is Ask about this.
- Add a component is in `menus.md` and not in the picture. Rename, Copy, Paste place and size,
  the two template items and Hear its sounds are in the picture and not in menus.md. SCN-23
  also says that nothing may exist only here.

### Several things ([picture](several-things.jpg))

- Three signs for the same state: a dash, Mixed and Different values. The design guide wants
  one term; a short one also fits the number fields.
- Species and Behaviour turn from a Select into a text field when the values differ. Keep the
  Select and show the state as its placeholder, so a choice can still be made.

### Find ([picture](find.jpg))

- Enter at the end of the chosen row: the ready row shows only the shortcut of its action
  (component/command). Put Enter and Cmd Enter in the footer of Command.

### Add ([picture](add.jpg)), **redraw**

- No component has a search field, submenus and a grid together. PopupMenu has submenus but no
  search field; Command has search and groups but no submenus (popup_menu.rs, command.rs).
  Redraw as one Command list with groups Shapes, Lights, Cameras and so on, each row with a
  small picture. This also keeps arrow keys and screen readers working.
- Empty thing has Shift Cmd N, which `menus.md` gives to New project….
- Folder is not in the Add menu of `menus.md`. Groups such as Effects and Sounds are at Later
  and appear when they work.

### First steps ([picture](first-steps.jpg))

- The menu bar at the top of the screen is drawn dimmed. macOS draws that bar, so our app
  cannot dim it.
- The card covers part of the inspector. State where it goes in a narrow window; Popover can be
  kept inside a boundary.

## Values, forms and settings

### Settings ([picture](settings.jpg))

- Drop the Back row, or drop the window title bar. The picture shows its own Settings window
  and also a Back button, and Settings has no slot for one: its sidebar holds only the search
  field and the pages (setting/settings.rs).
- Add the search field at the top of the sidebar. Settings draws it by default, and the picture
  leaves it out (page component/settings).
- Remove the groups AI tools and Privacy with 'Look for updates' from General. The sidebar
  already has pages AI tools and Updates, so the same setting would stand in two places. Search
  and reveal_item find it on its own page.
- Add 'Strong contrast' to the theme choices. `menus.md` has Light, Dark, Strong contrast in
  View, and Q-18 needs it.
- Let the five theme cards wrap. In one row they do not fit a small window or 200% text.

### Project settings ([picture](project-settings.jpg)), **redraw**

- Put all groups in one column. SettingPage draws its groups in one vertical list and has no
  two-column layout (setting/page.rs). The other way is to build the page from GroupBox, and
  then we lose search, reset and reveal.
- Move 'Open as text' beside the title or into the Files group. title_suffix stands directly
  after the title, and the right end belongs to the reset button (setting/page.rs).
- Remove the Graphics group from General. The sidebar has a page Graphics.
- Glow is on or off, so use a Switch. the interface guide and the design guide both ask for
  one.
- Name the two size fields, for example W and H as prefix. The design guide wants a visible
  label for each field.
- Write 'Choose…'. A button that opens a dialog gets an ellipsis (design guide, Capitalization,
  punctuation, and symbols).

### Controls ([picture](controls.jpg))

- Make 'Add action' a default button. The design guide says an Add command in a management
  toolbar is not primary.
- Show how a key is changed: a press-a-key state, a conflict, and remove. The picture has no
  path for it, by mouse or keyboard.
- Players can change controls: Yes becomes a Switch (the interface guide, on or off).
- Use one name. `menus.md` says 'Keys and buttons…', and the page says Controls.
- The situations are one choice of several, so draw them as one ToggleGroup and keep 'Add a
  situation' outside it.
- Use Kbd::label for the keys of the game. A normal Kbd shows ⇧ and ⎋ on macOS, while the
  design shows Shift and Escape (kbd.rs).

### Physics ([picture](physics.jpg))

- Use a Checkbox in each cell of What collides. A check mark and the word 'no' do not look or
  act as controls. Name each cell, such as 'Ground and Food'.
- Name the two Size fields: radius and height. Without a label nobody knows which is which.
- Touches opens a Combobox with several choices. Select takes one value only. the interface
  guide asks for names with check marks.

### Light and sky ([picture](light-and-sky.jpg))

- Show Hour as 19:24 with TimeField. The picture has 19.4 in the inspector and 19:24 in the
  view.
- Give the strength of the sun in lux, with a slider mapping that suits large numbers. the
  interface guide says lux for the sun, and the picture shows 4.2 without a unit.
- Moon and Light beams become a Switch. They are on or off.
- Put units after the number as a suffix (22 m, 52.1 N). NumberInput rejects letters in the
  text itself.
- Make Morning to Snow one ToggleGroup, so the chosen one stays marked.

### Material ([picture](material.jpg))

- Use ColorSelect for Base: one field with swatch, hex value and arrow. The design has a swatch
  and a hex field to type in. In the component you type hex in the popup.
- Give the Glow colour the same field. It is drawn as text without a swatch.
- Keep the Strength slider of Glow and say so in the interface guide. The colour picker cannot
  hold a value above 1, so a bright glow is colour times strength.
- Both sides becomes a Switch.
- Make Ball, Cube and Creature one ToggleGroup with one choice.

### Effects ([picture](effects.jpg))

- Draw points on the curves and stops on the gradient, with a number field for the chosen
  point. The picture shows lines without any handle, so it is not clear that they can change,
  and the keyboard has no way in.
- Give the light strength in lumen. the interface guide says lumen for a lamp, and the picture
  shows 60 without a unit.
- Put units after the number, and not in the label (Spread, deg and Size, m). terrain.jpg and
  paths.jpg use both ways.

### Terrain ([picture](terrain.jpg))

- Build the nine brushes as own tiles on the base RadioGroup. The ready ToggleGroup is one row,
  moves with Left and Right only, and a click on the chosen item switches it off
  (button/toggle.rs).
- Keep away takes several values, so use a Combobox with several choices.
- Show how ground layers change order, by dragging and by keyboard. The order decides which
  layer wins, and List has no reordering of its own.
- Give the eye buttons a name for screen readers that says shown or hidden.
- Write 'Import…' (design guide, ellipsis for a button that opens a dialog).

### Sound ([picture](sound.jpg))

- Draw the pressed state of Mute and Solo, as Toggle. The picture shows plain buttons, so you
  cannot see what is muted.
- Expect a round slider thumb. The flat fader in the picture is not what Slider draws, and
  docs/components.md says the component wins.
- Let the mixer scroll sideways. Six channels and the effects do not fit a small window or 200%
  text.

### Paths ([picture](paths.jpg))

- Show Distance as locked text. It is worked out by the game, but looks like a field you can
  type in (the interface guide, worked out by Bevy).
- Avoids others becomes a Switch.
- Jump down: a number field with m, or a Switch and a number for the optional value. A menu
  with 'Up to 2 m' hides the number.

### Behaviour ([picture](behaviour.jpg)), **redraw**

- Show the three rows under What it knows as text. They are drawn as input fields, but nobody
  can change what a creature sees.
- Show that the game plays: a green border around the view, and Pause and Stop as the active
  buttons (the interface guide, Playing). The picture shows the bar of a stopped game.
- The bar says 1x speed and the view says 'Playing at half speed'. Make them the same.
- Rename 'Stop when it flees' to 'Pause when it flees'. Stop ends the game in `menus.md`, and
  the button has the pause icon.
- Offer the choices as a list or Tree too, and let the graph scroll. Boxes with lines have no
  keyboard order, and seven boxes do not fit a small panel.

### Add component ([picture](add-component.jpg))

- Close the list when the dialog opens. The picture shows both at once, and the design guide
  says to avoid stacking overlays.
- Put headings above the three columns: name, kind, start value. Now the fields have no label.
- The start value follows the kind: a Switch for yes or no, a number field for a number.
- Show the shortcut with Kbd. The text 'Cmd K' is wrong on Windows and Linux. It is also
  missing from `menus.md`.
- Use one name. `menus.md` says 'New component in Rust…', the list says 'Make a new component',
  and the dialog says 'New component'.

### Import ([picture](import.jpg))

- Stack the two columns when the window is narrow, and keep the footer outside the scrolling
  part. Dialog is never wider or higher than the window. Its children scroll, but a content()
  builder does not (dialog/dialog.rs).
- Write 'Choose…' for the missing material.
- Make New version and Current version one ToggleGroup, with the chosen one marked.

### Build game ([picture](build-game.jpg)), **redraw**

- Change 'Windows: Comes later'. ADR 0027 says Windows, macOS and Linux are equal, and SHP-1
  says a build for the current system. Write 'Needs a Windows computer', as for Linux.
- Split it in two states: first the form with a Build button, then the progress. The picture
  has a form that still looks editable while the build runs, and no Build button. The design
  guide asks to block a second start.
- Show a Spinner for the running step and an empty mark for a waiting one. Both now have the
  same three dots, and the design guide says not to use dots for work under way.
- Escape and a click outside must do Hide, and never Stop. Dialog closes on both by default.
- Show the signing row per system. The text names only Macs.
- Write 'Choose…', and use the name from `menus.md`: 'Build the game…'.

### Saved games ([picture](saved-games.jpg))

- Write 'Choose parts…', or put a Checkbox in the Saved column and drop the button.
- Put the right column below the table in a narrow window. Two columns with four table columns
  do not fit at 200% text.

## Work with AI, code, messages and dialogs

### Agent ([picture](agent.jpg))

- Question card and step list: ADR 0003 says we cannot read the CLI reliably, and its hooks
  only report ready, working, waiting and finished. Fill both from our own MCP tools. Also draw
  the fallback: 'Claude Code is waiting' with a button that goes to the terminal.
- If we use Questionnaire: clicking a choice submits after 150 ms and choices are rows, so
  'Yes' and 'No, make new ones' become two rows with the free answer as a third
  (component/questionnaire, gpui-base questionnaire/state.rs). Two plain Buttons keep the
  drawing as it is.
- 'Yes' does not name its result. Use for example 'Use the clip' (design guide, Buttons and
  confirmation dialogs).

### Review ([picture](review.jpg)), **redraw**

- Pictures and separate diff cards share one scrolling column. Diff needs a bounded height,
  owns its scrolling, and the page says not to nest it in a scrolling region (component/diff).
  Source confirms its list fills the given height and there is no size-to-content option
  (diff/mod.rs). Let the tree on the left choose what the centre shows: one Diff with all code
  files, the pictures, or the scene changes.
- The Result panel misses how each proof was measured and what the agent did not check. TSK-12
  is a Must in docs/requirements.md.
- 'Keep all' and 'Undo all' are 'Accept' and 'Go back' in `menus.md`. Choose one pair. 'Ask for
  a change' needs an ellipsis, as in the menu.
- No 3D view is visible and nothing closes the screen. the interface guide says the 3D view
  always stays. Open it as a closable centre tab of Dock, or change that rule. The same holds
  for checkpoints, versions, git, checks and draw.

### Checkpoints ([picture](checkpoints.jpg))

- 'Save one now' is 'Save a checkpoint' in `menus.md`. Use the same words.
- No 3D view and no way to close: see review.

### Code ([picture](code.jpg))

- 'Ask about this, Cmd K' stands inside a code line. Editor has no inline widgets, and inlay
  hints are paint-only labels without an action (component/editor, gpui-base input source).
  Place our own Button over the editor with row_bounds, or move it to the gutter or right-click
  menu.
- Cmd K is not in `menus.md`. Add it to 'Ask about the selection…' and draw it with Kbd, so
  Windows and Linux show Ctrl.
- The completion list with explanation beside it works as drawn (completion_menu.rs).

### Play ([picture](play.jpg))

- The eye and the back arrow on each change have no words. Give each an accessible name and a
  tooltip, for example 'Show' and 'Undo this' (design guide, Typography and icons).
- 'Keep them' and 'Drop them' are 'Keep the changed values' and 'Throw them away' in
  `menus.md`. Use one word for dropping.
- 'Keep all' and 'Undo all': see review.

### Build error ([picture](build-error.jpg))

- The compiler message is drawn as extra lines inside the code. Editor cannot insert text lines
  that are not code. Put the message below a read-only Editor with its red underline, or use
  DiffFile::excerpts with an annotation under line 31, which gives the drawn result
  (component/diff, Annotations).
- The red bar belongs to the 3D view. Notification places itself in the whole window
  (notification.rs), so it would cover the bottom panel. Use Alert inside the view.

### Ai tools ([picture](ai-tools.jpg))

- The panel is about 540 px high. Popover stays inside the window but has no height limit or
  scrolling of its own (popover.rs), so it is cut off in a small window or at 200% text. Keep
  title and server buttons fixed and let the rest scroll.
- 'Add another tool' and 'Connect another program' ask for more input, so they need an ellipsis
  (design guide, Capitalization).
- If 'How to install' opens a website it must be a Link. If it opens a guide in the app it
  stays a Button.

### Connect ai ([picture](connect-ai.jpg))

- The three green sentences use the success colour as decoration, which the design guide
  forbids (Color and themes). Use normal text with a check icon.
- Give Diff a fixed height and let the body scroll. Use rem for the width, because Dialog takes
  pixels and caps at the window.
- DialogFooter is one row that does not wrap by itself (dialog/footer.rs). Turn wrapping on for
  200% text.
- Set the first focus ourselves on 'Add and connect' or 'Not now'.

### Without ai ([picture](without-ai.jpg))

- The MCP dot is an empty circle. the interface guide only knows green, amber and a red cross.
  Describe this fourth state or use one of the three.
- 'How to install': same Link or Button question as ai-tools.

### Versions ([picture](versions.jpg))

- The chosen version shows only by a blue border and a blue button. Colour may not be the only
  sign (the interface guide). Add a radio mark or the word 'Chosen'.
- Three wide cards beside each other do not fit a small window or 200% text. Let them wrap,
  with scrolling.
- 'Combine' and 'Try another' need more input, so they get an ellipsis.
- No 3D view and no way to close: see review.

### Git ([picture](git.jpg))

- A code diff and a scene card share one scrolling column: same Diff limit as review. A file is
  already selected on the left, so show only that file on the right.
- 'Throw away' loses work. Make it undoable, or ask with AlertDialog and add an ellipsis.
- No 3D view and no way to close: see review.

### Changed elsewhere ([picture](changed-elsewhere.jpg))

- Four buttons in one footer do not fit at 200% text, and DialogFooter does not wrap by itself
  (dialog/footer.rs). Turn wrapping on.
- The first focus lands on 'Compare', the first control. Set it on 'Keep both' (root.rs,
  schedule_initial_focus).
- 'Compare' opens another view, so it needs an ellipsis.

### Unsaved ([picture](unsaved.jpg))

- DANGER: a custom footer focuses its first control, here 'Close without saving'. Enter would
  throw work away (component/alert-dialog, Initial Focus and Enter; root.rs). Three buttons
  need a custom footer, so set the focus on 'Save and close' ourselves and test it.
- Give 'Close without saving' the danger style.
- 'Stay here' becomes 'Cancel', the fixed word for leaving without a choice (design guide). The
  cross then does the same, and AlertDialog has none by default.

### Recovery ([picture](recovery.jpg))

- Remove the cross or say what it does. The kept changes must survive every way of closing,
  also Escape.
- The first focus lands on 'Look'. Set it on 'Bring my changes back'.
- Let the file list scroll and the footer wrap at 200% text.

### Checks ([picture](checks.jpg))

- The failed rule says only 'World 5, at 41.2 s' with a red dot. Without colour it does not
  read as failed. Write 'Failed in world 5, at 41.2 s' (the interface guide: nothing depends on
  colour alone).
- 'Add a check' needs an ellipsis.
- No 3D view and no way to close: see review.

### Make model ([picture](make-model.jpg))

- The agent is working but there is no Stop. the interface guide says long work can be
  cancelled, and TSK-4 is a Must. Add Stop as on the agent screen.
- The dashed plus tile needs an accessible name such as 'Add a picture'.
- The remove button of Attachment shows only on hover on desktop (attachment.rs). Add a visible
  or right-click way to remove a picture.

### Draw ([picture](draw.jpg))

- The five drawing tools are icons without words, and '</>' and '>' do not say what they draw.
  Use clear icons with accessible names and tooltips.
- The two colours need names and a sign besides the ring.
- Drawing needs a mouse. Add a keyboard way, for example adding a thing from the scene to 'Your
  marks'.
- There is no Cancel or close. See review for the tab.

## Tables, charts, timelines and pictures

### The shared frame

- The menu bar shows File, Edit, View, Entity, Assets, Game, Agent, Window, Help. `menus.md`
  has File, Edit, Add, View, Game, Task, Tools, Window, Help. Redraw it.
- The menu bar is drawn only as the macOS bar at the top of the screen. `menus.md` puts the
  menus inside the window on Windows and Linux. Draw that variant once and check that menus,
  modes, play buttons and the right side fit a small window.
- Full-page screens (profiler, world, new Bevy version) show no tab, close button or selected
  mode, so the way back to the scene is not visible. Give them a tab or a back button.

### Animation ([picture](animation.jpg))

- The timeline has no visible zoom control, so a long clip in a small window depends on a
  trackpad or wheel. Add zoom buttons or a slider (design guide: every action is reachable by
  keyboard).
- Selected keys differ only by colour (orange against white). Add an outline or size change,
  because the interface guide says nothing depends on colour alone.

### Cutscene ([picture](cutscene.jpg))

- The timeline has no time ruler, while the animation screen has one. Use the same ruler,
  playhead and zoom control in both, so one part serves both screens.
- Clips have fixed-height bars with text inside. Let row height follow the text size and
  shorten long names with a tooltip, for 200% text.

### Profiler ([picture](profiler.jpg))

- Main action: the interface guide says Record, but the only primary button is Ask the agent to
  fix it. Make Record the primary button, or change the interface guide.
- Choosing a slow frame needs a visible selected bar and a keyboard path. Charts have no click
  event and no focus (gpui-base src/plot/element.rs handles pointer hover only). Add previous
  and next slow frame buttons.
- `menus.md` and the bottom tabs call this Profiler and show it as a panel. The picture is a
  full page titled What makes it slow. Decide which one it is and use one name.

### Activity ([picture](activity.jpg))

- The panel opens at the bottom right. the interface guide says that Saved at the bottom left
  opens it, and the bottom right belongs to the MCP button. Anchor it at the left.
- The name differs: Activity here, Background work in the Window menu of `menus.md`. Choose
  one.
- Three dots mark the running build. The design guide says to use a progress indicator, not
  decorative dots. Use Spinner or only the bar.

### Undo history ([picture](undo-history.jpg))

- Undone steps are only paler. Add a word or a dividing line, so they do not look disabled and
  do not depend on colour alone.
- The tab says History, the menu says Undo history. Use the menu name, because checkpoints are
  a history too.

### World ([picture](world.jpg))

- The states look like pill buttons, but a separate button does the change. Show them as plain
  steps with the current one marked, or make each one a real button and drop Go to Paused.
- System bars need names that survive a small window: scroll sideways inside the card, and give
  the same data as a table for keyboard and screen readers.
- Menu name is Resources, states and systems, the sidebar says World and the page title says
  What the game is doing. Use one name.

### Languages ([picture](languages.jpg))

- Add language is a primary button. The design guide says an Add command in a management
  toolbar normally uses a default Button. It also opens a choice, so write Add language….
- Too long replaces the German text, so you cannot see what is too long. Show the text with a
  mark beside it.
- With many languages the cards and columns do not fit. Pin the Name column (fixed left),
  scroll the table sideways, and let the cards wrap.
- Editing by keyboard must be designed: DataTable binds no Enter key and reports only
  double-click (src/table/data_table.rs, state.rs). Show how a cell opens and closes.

### Missing files ([picture](missing-files.jpg))

- Fix all three breaks with another number and in translation. Use Fix all.
- Choose a folder to search opens a system window, so it needs an ellipsis (design guide).
- Draw it with hundreds of files: the table scrolls and the buttons stay in view. Dialog
  already limits its height to the window (src/dialog/dialog.rs).

### New bevy version ([picture](new-bevy-version.jpg))

- Read what is new opens a web page, going by its globe icon. The design guide uses Link for a
  web resource. Keep the button only if it opens inside the app.
- The current step has three dots as its icon. Use Spinner while it works, and a question mark
  or a word when it waits for a choice.
- At a small width the two columns must stack, with Advice above the steps, because it holds
  the main decision.

### Game stopped ([picture](game-stopped.jpg))

- Do not build this with Dialog or AlertDialog: those cover the whole window, and here the
  console and inspector stay usable. Use a card inside the 3D panel, move focus to it, and
  announce it.
- The 3D panel can be small. The card needs to scroll or become a bar when it does not fit at
  200% text.

### Game menus ([picture](game-menus.jpg))

- World, 15 degrees, Perspective, Lit, Camera speed and the 3D axes do not apply to a flat
  menu. The design guide says to hide an inapplicable action or disable it with a reason. Show
  the tools for menus: line up, snap in pixels, screen size.
- The selected box shows two handles only. Show all of them, and allow moving with the arrow
  keys.

### Add ons ([picture](add-ons.jpg))

- The filters In this project, Physics, Animation, Sound and Menus show no selected state. The
  design guide requires a lasting one. Use ToggleGroup.
- Add from Git needs an ellipsis, because it asks for an address. Add needs one too if it first
  shows who made the add-on, as the text below the table promises.
- At 200% text the five columns do not fit. Pin the name and the action column, and let the
  others scroll.
