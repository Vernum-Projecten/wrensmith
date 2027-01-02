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
        Blend,
        Bot,
        Box,
        Braces,
        CaseSensitive,
        ChartNoAxesColumnIncreasing,
        ChessKnight,
        Circle,
        CircleQuestionMark,
        Clock,
        CloudSun,
        CodeXml,
        Columns2,
        Component,
        Cone,
        CornerLeftUp,
        Crosshair,
        Cylinder,
        Eye,
        EyeOff,
        File,
        FileBox,
        FileLock,
        FileText,
        Film,
        Flag,
        Focus,
        Folder,
        FolderX,
        Gamepad2,
        GitBranch,
        Globe,
        Grid3x3,
        House,
        Image,
        Keyboard,
        Lightbulb,
        ListChecks,
        ListTree,
        Loader,
        Lock,
        LockOpen,
        Magnet,
        Merge,
        MousePointer2,
        Move,
        MoveDiagonal,
        Package,
        Palette,
        PanelTop,
        Pill,
        RefreshCw,
        RotateCcw,
        RotateCw,
        Save,
        Scale,
        SlidersHorizontal,
        Pipette,
        Spline,
        Spotlight,
        Square,
        SquareDashed,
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

/// A drawing of ours, for what Lucide has no icon for.
#[derive(Clone, Copy, Debug)]
pub(crate) enum OwnIcon {
    Rust,
    Scene,
    FolderAssets,
    AreaLight,
}

impl OwnIcon {
    const ALL: [Self; 4] = [Self::Rust, Self::Scene, Self::FolderAssets, Self::AreaLight];

    pub(crate) const fn path(self) -> &'static str {
        match self {
            Self::Rust => "icons/own/rust.svg",
            Self::Scene => "icons/own/scene.svg",
            Self::FolderAssets => "icons/own/folder-assets.svg",
            Self::AreaLight => "icons/own/area-light.svg",
        }
    }

    const fn drawing(self) -> &'static [u8] {
        match self {
            Self::Rust => include_bytes!("../../icons/rust.svg"),
            Self::Scene => include_bytes!("../../icons/scene.svg"),
            Self::FolderAssets => include_bytes!("../../icons/folder-assets.svg"),
            Self::AreaLight => include_bytes!("../../icons/area-light.svg"),
        }
    }
}

/// The icons of the app. A program that opens its windows gives them to GPUI.
#[derive(Clone, Copy, Debug, Default)]
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(own) = OwnIcon::ALL.into_iter().find(|own| own.path() == path) {
            return Ok(Some(Cow::Borrowed(own.drawing())));
        }
        match Own.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut icons = Own.list(path)?;
        let own = OwnIcon::ALL.map(OwnIcon::path).into_iter();
        icons.extend(
            own.filter(|own| own.starts_with(path))
                .map(SharedString::from),
        );
        icons.extend(Assets.list(path)?);
        Ok(icons)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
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
        // The name of an icon is that of its file without the dashes.
        let files = Icons.list("icons/").unwrap();
        let files: BTreeSet<String> = files
            .iter()
            .filter_map(|file| Path::new(file.as_ref()).file_stem()?.to_str())
            .map(|file| file.replace('-', ""))
            .collect();
        assert!(
            !files.contains("accessibility"),
            "the app holds only its own"
        );
        for name in found.iter().filter(|name| !name.is_empty()) {
            let is_there = files.contains(&name.to_ascii_lowercase());
            assert!(is_there, "{name} is not in the list of icons");
        }
    }
}
