// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::iter;
use std::path::{Path, PathBuf};

use crate::Foreign;
use crate::look::Look;
use crate::look::budget::Budget;
use wrensmith_place::ProjectRoot;

/// A file or folder that an AI tool reads by itself when it starts in the project.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AiFile {
    /// Where it is, from the folder of the project.
    pub path: Foreign<PathBuf>,
    /// Whether it can make the tool start a program. Otherwise it only holds texts for the AI,
    /// which can still mislead one.
    pub can_start_programs: bool,
}

/// Files with instructions, and nothing that a tool runs by itself.
///
/// - Claude Code: <https://code.claude.com/docs/en/memory>
/// - Codex: <https://learn.chatgpt.com/docs/agent-configuration/agents-md>
/// - Gemini CLI: <https://geminicli.com/docs/reference/configuration/>
/// - GitHub Copilot: <https://docs.github.com/en/copilot/reference/customization-cheat-sheet>
const TEXTS: [&str; 8] = [
    "AGENTS.md",
    "AGENTS.override.md",
    "CLAUDE.md",
    "CLAUDE.local.md",
    "GEMINI.md",
    ".cursorrules",
    ".github/copilot-instructions.md",
    ".github/instructions",
];

/// Files and folders beside the folder of a tool that can start programs.
///
/// - Claude Code and Copilot: `.mcp.json`, <https://code.claude.com/docs/en/mcp>
/// - Copilot: <https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference>
/// - `OpenCode`: <https://opencode.ai/docs/config/>
const PROGRAMS: [&str; 7] = [
    ".mcp.json",
    ".github/mcp.json",
    ".github/hooks",
    ".github/agents",
    ".github/skills",
    "opencode.json",
    "opencode.jsonc",
];

/// The folders of the tools. Everything in them counts, so a file that we do not know shows too.
///
/// - `.claude`: <https://code.claude.com/docs/en/claude-directory>
/// - `.codex`: <https://learn.chatgpt.com/docs/config-file/config-advanced>
/// - `.agents`: Antigravity, <https://antigravity.google/docs/hooks>, and skills of other tools
/// - `.gemini`: <https://geminicli.com/docs/reference/configuration/>
/// - `.opencode`: <https://opencode.ai/docs/plugins/>
/// - `.cursor`: <https://docs.grok.com/build/agents-window/mcp>
/// - `.github/copilot`: the page of Copilot above
const FOLDERS: [&str; 7] = [
    ".claude",
    ".codex",
    ".agents",
    ".gemini",
    ".opencode",
    ".cursor",
    ".github/copilot",
];

/// What stands in those folders and only holds texts for the AI.
const TEXTS_IN_FOLDERS: [&str; 7] = [
    "CLAUDE.md",
    "AGENTS.md",
    "GEMINI.md",
    "rules",
    "output-styles",
    "agent-memory",
    ".gitignore",
];

/// More files than this are not listed.
const MOST: usize = 2_000;

/// Lists the files for AI tools in the project and in each of its packages, and says whether these
/// are all.
pub(super) fn find(look: &Look, budget: &Budget<'_>) -> (Vec<AiFile>, bool) {
    let root = &look.root;
    let mut found = Vec::new();
    // The tools start in the folder of the project, so no package takes the room of the files there.
    let packages = look
        .packages
        .iter()
        .filter(|folder| !folder.as_os_str().is_empty());
    for folder in iter::once(&PathBuf::new()).chain(packages) {
        if !budget.step() {
            return (found, false);
        }
        for (names, can_start_programs) in [(&TEXTS[..], false), (&PROGRAMS[..], true)] {
            for name in names {
                let path = folder.join(name);
                if is_there(root, &path) {
                    found.push(AiFile {
                        path: path.into(),
                        can_start_programs,
                    });
                }
            }
        }
        for name in FOLDERS {
            let limit = MOST.saturating_sub(found.len());
            found.extend(in_folder(root, &folder.join(name), limit));
        }
        if found.len() >= MOST {
            return (found, false);
        }
    }
    found.sort();
    found.dedup();
    (found, true)
}

/// Also finds a link that leads nowhere we follow, because the tool may follow it.
fn is_there(root: &ProjectRoot, path: &Path) -> bool {
    root.folder().join(path).symlink_metadata().is_ok()
}

fn in_folder(root: &ProjectRoot, folder: &Path, limit: usize) -> Vec<AiFile> {
    if !is_there(root, folder) {
        return Vec::new();
    }
    let entries = root.resolve(folder).ok();
    let Some(entries) = entries.and_then(|folder| folder.absolute().read_dir().ok()) else {
        return vec![AiFile {
            path: folder.into(),
            can_start_programs: true,
        }];
    };
    entries
        .flatten()
        .take(limit)
        .map(|entry| {
            let name = entry.file_name();
            let is_text = TEXTS_IN_FOLDERS.iter().any(|text| name == *text);
            // NOTE: the rules of Codex say which commands it may run without a question.
            let is_text = is_text && !(folder.ends_with(".codex") && name == "rules");
            AiFile {
                path: folder.join(name).into(),
                can_start_programs: !is_text,
            }
        })
        .collect()
}
