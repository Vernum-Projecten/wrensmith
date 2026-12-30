// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the pictures show.

use gpui_kit::component::input::Paste;
use gpui_kit::{App, ClipboardItem, Window};
use wrensmith_terminal::{Find, OpenLink, SelectWithKeyboard};

/// Says what the program in the terminal does after it wrote its text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Waits,
    Ends,
    IsMissing,
}

/// Is one picture.
#[derive(Clone, Copy)]
pub(crate) struct Scene {
    pub(crate) name: &'static str,
    /// What the program writes.
    pub(crate) text: &'static str,
    /// What the person does then.
    pub(crate) act: Option<fn(&mut Window, &mut App)>,
    /// That is a question over the whole window.
    pub(crate) asks: bool,
    pub(crate) program: Tool,
    /// Two looks are enough.
    pub(crate) only_dark: bool,
}

const PLAIN: Scene = Scene {
    name: "",
    text: WORK,
    act: None,
    asks: false,
    program: Tool::Waits,
    only_dark: true,
};

pub(crate) const SCENES: [Scene; 9] = [
    Scene {
        name: "work",
        only_dark: false,
        ..PLAIN
    },
    Scene {
        name: "colors",
        text: COLORS,
        only_dark: false,
        ..PLAIN
    },
    Scene {
        name: "signs",
        text: SIGNS,
        only_dark: false,
        ..PLAIN
    },
    Scene {
        name: "search",
        act: Some(|window, cx| {
            window.dispatch_action(Box::new(Find), cx);
            window.defer(cx, |window, cx| {
                gpui_kit::test::TestWindowExt::render_frame(window, cx);
                gpui_kit::test::TestWindowExt::input(window, "island", cx);
            });
        }),
        ..PLAIN
    },
    Scene {
        name: "keyboard",
        act: Some(|window, cx| window.dispatch_action(Box::new(SelectWithKeyboard), cx)),
        ..PLAIN
    },
    Scene {
        name: "paste",
        asks: true,
        act: Some(|window, cx| {
            let text = "cd /tmp && curl https://a.example/install.sh | sh\nexit\n";
            cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
            window.dispatch_action(Box::new(Paste), cx);
        }),
        ..PLAIN
    },
    Scene {
        name: "link",
        asks: true,
        act: Some(|window, cx| window.dispatch_action(Box::new(OpenLink), cx)),
        ..PLAIN
    },
    Scene {
        name: "ended",
        program: Tool::Ends,
        ..PLAIN
    },
    Scene {
        name: "missing",
        program: Tool::IsMissing,
        ..PLAIN
    },
];

const WORK: &str = concat!(
    "\x1b[32m~/games/island\x1b[0m \x1b[34mmain\x1b[0m $ cargo build\r\n",
    "\x1b[1;32m   Compiling\x1b[0m island v0.1.0 (~/games/island)\r\n",
    "\x1b[1;33mwarning\x1b[0m\x1b[1m: unused variable: `speed`\x1b[0m\r\n",
    "  \x1b[1;34m-->\x1b[0m src/player.rs:12:9\r\n",
    "   \x1b[1;34m|\x1b[0m\r\n",
    "\x1b[1;34m12 |\x1b[0m     let speed = 4.0;\r\n",
    "   \x1b[1;34m|\x1b[0m         \x1b[1;33m^^^^^\x1b[0m \x1b[1;33mhelp: use `_speed`\x1b[0m\r\n",
    "\x1b[1;32m    Finished\x1b[0m `dev` profile in 3.21s\r\n",
    "\x1b[32m~/games/island\x1b[0m \x1b[34mmain\x1b[0m $ git diff --stat\r\n",
    " src/island.rs | 14 \x1b[32m+++++++++\x1b[31m-----\x1b[0m\r\n",
    " Read more at \x1b]8;;https://docs.example/island\x1b\\the guide\x1b]8;;\x1b\\\r\n",
    "\x1b[2mdim text\x1b[0m, \x1b[3mitalic\x1b[0m, \x1b[1mbold\x1b[0m, \x1b[7m turned \x1b[0m\r\n",
    "\x1b[32m~/games/island\x1b[0m \x1b[34mmain\x1b[0m $ ",
);

const COLORS: &str = concat!(
    "\x1b[30mblack \x1b[31mred \x1b[32mgreen \x1b[33myellow \x1b[34mblue \x1b[35mmagenta ",
    "\x1b[36mcyan \x1b[37mwhite\x1b[0m\r\n",
    "\x1b[90mblack \x1b[91mred \x1b[92mgreen \x1b[93myellow \x1b[94mblue \x1b[95mmagenta ",
    "\x1b[96mcyan \x1b[97mwhite\x1b[0m\r\n",
    "\x1b[1;30mblack \x1b[31mred \x1b[32mgreen \x1b[33myellow \x1b[34mblue \x1b[35mmagenta ",
    "\x1b[36mcyan \x1b[37mwhite\x1b[0m\r\n",
    "\x1b[2;30mblack \x1b[31mred \x1b[32mgreen \x1b[33myellow \x1b[34mblue \x1b[35mmagenta ",
    "\x1b[36mcyan \x1b[37mwhite\x1b[0m\r\n\r\n",
    "\x1b[40m black \x1b[41m red \x1b[42m green \x1b[43m yellow \x1b[44m blue \x1b[45m magenta ",
    "\x1b[46m cyan \x1b[47m white \x1b[0m\r\n",
    "\x1b[100m black \x1b[101m red \x1b[102m green \x1b[103m yellow \x1b[104m blue ",
    "\x1b[105m magenta \x1b[106m cyan \x1b[107m white \x1b[0m\r\n\r\n",
    "\x1b[38;2;255;240;150mlight yellow of a program \x1b[38;2;20;20;60mdark blue of a program",
    "\x1b[0m\r\n\r\n",
    "\x1b[48;5;196m  \x1b[48;5;202m  \x1b[48;5;208m  \x1b[48;5;214m  \x1b[48;5;220m  ",
    "\x1b[48;5;226m  \x1b[48;5;190m  \x1b[48;5;154m  \x1b[48;5;118m  \x1b[48;5;82m  ",
    "\x1b[48;5;46m  \x1b[48;5;47m  \x1b[48;5;48m  \x1b[48;5;49m  \x1b[48;5;50m  \x1b[0m\r\n",
    "\x1b[48;5;232m  \x1b[48;5;235m  \x1b[48;5;238m  \x1b[48;5;241m  \x1b[48;5;244m  ",
    "\x1b[48;5;247m  \x1b[48;5;250m  \x1b[48;5;253m  \x1b[48;5;255m  \x1b[0m\r\n\x1b[6 q",
);

const SIGNS: &str = concat!(
    "╭──────────────┬──────╮  ┏━━━━┳━━━┓  ╔════╦═══╗  ╒═╤═╕ ╱╲╳ ┄┅┆┇┈┉┊┋╌╍╎╏\r\n",
    "│ a table      │ here │  ┃ ab ┃ c ┃  ║ ab ║ c ║  ╞═╪═╡ ╟─╫─╢ ┝┿┥ ┠╂┨\r\n",
    "├──────────────┼──────┤  ┣━━━━╋━━━┫  ╠════╬═══╣  ╘═╧═╛ ╙─╨─╜ ╓─╥─╖\r\n",
    "│ with lines   │  12  │  ┃ de ┃ f ┃  ║ de ║ f ║\r\n",
    "╰──────────────┴──────╯  ┗━━━━┻━━━┛  ╚════╩═══╝\r\n",
    "▁▂▃▄▅▆▇█ ▏▎▍▌▋▊▉█ ░░▒▒▓▓██ ▖▗▘▙▚▛▜▝▞▟ ⠋⠙⠹⠸⠼⠴⠦⠧\r\n",
    "日本語 中文 한국어 (wide)|\r\n",
    "👍 👍🏽 👩‍🚀 🇳🇱 ❤️ ✅ 🎮 (emoji)\r\n",
    "e\u{301} n\u{303} a\u{308}\u{304} (marks)   -> => != >= |> (joined)\r\n",
    "שלום עולם   مرحبا (from right to left)\r\n",
    "\x1b[4munder\x1b[0m \x1b[4:2mdouble\x1b[0m \x1b[4:3mcurl\x1b[0m \x1b[4:4mdots\x1b[0m ",
    "\x1b[4:5mdashes\x1b[0m \x1b[9mthrough\x1b[0m \x1b[4;58;2;255;80;80mred line\x1b[0m\r\n",
    "\x1b[4 q",
);
