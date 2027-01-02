// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::rc::Rc;

use windows::Win32::UI::Shell::{
    IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, PCWSTR, Ref, Result, implement};

/// The answer of Microsoft for "stop this", `E_ABORT`.
const STOP: HRESULT = HRESULT(0x8000_4004_u32.cast_signed());

/// Hears of each file before it goes, and stops Windows when that would delete it for good.
#[implement(IFileOperationProgressSink)]
pub(super) struct OnlyToTheTrash(Rc<Cell<Seen>>);

/// What is wrong, as far as it heard.
#[derive(Clone, Copy)]
pub(super) enum Seen {
    Nothing,
    /// It stopped Windows, and the file stays.
    NoTrash,
    /// Windows said before that the file goes to the Recycle Bin, and it is not there.
    GoneForGood,
}

impl OnlyToTheTrash {
    pub(super) const fn new(seen: Rc<Cell<Seen>>) -> Self {
        Self(seen)
    }
}

impl IFileOperationProgressSink_Impl for OnlyToTheTrash_Impl {
    /// <https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperationprogresssink-predeleteitem>
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
        let to_the_trash = TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned();
        if flags & to_the_trash == 0 {
            self.0.set(Seen::NoTrash);
            return Err(STOP.into());
        }
        Ok(())
    }

    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }

    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }

    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }

    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }

    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }

    /// Without a new item the file is deleted for good.
    ///
    /// <https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperationprogresssink-postdeleteitem>
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        deleted: HRESULT,
        in_the_trash: Ref<IShellItem>,
    ) -> Result<()> {
        if deleted.is_ok() && in_the_trash.is_null() {
            self.0.set(Seen::GoneForGood);
        }
        Ok(())
    }

    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }

    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }

    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }

    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }

    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}
