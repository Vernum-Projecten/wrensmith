// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Result, SharedString};

// The icons that the components of GPUI Kit do not use themselves. All of them together would
// make the app several megabytes larger.
icon_assets!(
    Own,
    [
        ArrowDownToLine,
        Box,
        ChartNoAxesColumnIncreasing,
        Circle,
        CircleQuestionMark,
        Clock,
        CloudSun,
        CodeXml,
        Columns2,
        Cone,
        CornerLeftUp,
        Cylinder,
        Eye,
        EyeOff,
        Focus,
        Flag,
        File,
        Folder,
        FolderX,
        Gamepad2,
        GitBranch,
        Globe,
        House,
        Image,
        Keyboard,
        Lock,
        LockOpen,
        Lightbulb,
        ListChecks,
        ListTree,
        Loader,
        Lock,
        Magnet,
        Merge,
        MousePointer2,
        Mountain,
        Move,
        MoveDiagonal,
        Palette,
        PanelTop,
        Pill,
        RefreshCw,
        RotateCcw,
        RotateCw,
        Save,
        SlidersHorizontal,
        Spline,
        Spotlight,
        SquareTerminal,
        Sun,
        Terminal,
        Torus,
        Type,
        Unlink,
        Video,
        Volume2,
        Wrench,
    ]
);

/// The icons of the app. A program that opens its windows gives them to GPUI.
#[derive(Clone, Copy, Debug, Default)]
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Own.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut icons = Own.list(path)?;
        icons.extend(Assets.list(path)?);
        Ok(icons)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use gpui_kit::AssetSource;

    use super::Icons;

    fn names(folder: &Path, names: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                self::names(&path, names);
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            for name in text.split("IconName::").skip(1) {
                let letters = name.chars().take_while(char::is_ascii_alphanumeric);
                names.push(letters.collect());
            }
        }
    }

    /// GPUI draws nothing for an icon that it cannot find, and says so nowhere.
    #[test]
    fn every_icon_in_the_code_is_in_the_app() {
        let mut found = Vec::new();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        names(&source, &mut found);
        assert!(found.len() > 20);
        for name in found.iter().filter(|name| !name.is_empty()) {
            let mut file = String::new();
            for sign in name.chars() {
                if !sign.is_ascii_lowercase() && !file.is_empty() {
                    file.push('-');
                }
                file.push(sign.to_ascii_lowercase());
            }
            let icon = Icons.load(&format!("icons/{file}.svg")).unwrap();
            assert!(icon.is_some(), "{name} is not in the list of icons");
        }
    }
}
