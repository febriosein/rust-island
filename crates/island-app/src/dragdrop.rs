//! File shelf: drop target OLE di jendela hit, drag file keluar, dan panel Bagikan Windows
//! (Nearby Share).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    OleInitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, DragQueryFileW, HDROP, IDataTransferManagerInterop, ILCreateFromPathW, ILFree,
    SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
};
use windows::core::{HSTRING, Interface, Ref, implement};

use crate::window::{UiEvent, push_event};

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// Path file dari data drag (CF_HDROP). Kosong jika bukan file.
fn files_of(data: &IDataObject) -> Vec<PathBuf> {
    let mut out = Vec::new();
    unsafe {
        let Ok(mut medium) = data.GetData(&hdrop_format()) else {
            return out;
        };
        let hdrop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            let n = DragQueryFileW(hdrop, i, Some(&mut buf)) as usize;
            out.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
        }
        ReleaseStgMedium(&mut medium);
    }
    out
}

/// Shelf dimatikan di config → drop ditolak (kursor "tidak boleh").
static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

#[implement(IDropTarget)]
struct DropTarget {
    accepting: AtomicBool,
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let ok = ENABLED.load(Ordering::Relaxed)
            && data
                .as_ref()
                .is_some_and(|d| unsafe { d.QueryGetData(&hdrop_format()).is_ok() });
        self.accepting.store(ok, Ordering::Relaxed);
        unsafe { *effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        if ok {
            push_event(UiEvent::DropHover(true));
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            *effect = if self.accepting.load(Ordering::Relaxed) {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            }
        };
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if self.accepting.swap(false, Ordering::Relaxed) {
            push_event(UiEvent::DropHover(false));
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.accepting.store(false, Ordering::Relaxed);
        let files = data.as_ref().map(files_of).unwrap_or_default();
        unsafe {
            *effect = if files.is_empty() {
                DROPEFFECT_NONE
            } else {
                DROPEFFECT_COPY
            }
        };
        push_event(UiEvent::DropFiles(files));
        Ok(())
    }
}

/// Shelf untuk satu jendela: menerima file, menyeret keluar, dan membagikan.
pub struct Shelf {
    hwnd: HWND,
    share_token: Option<i64>,
    manager: Option<DataTransferManager>,
}

impl Shelf {
    pub fn register(hwnd: HWND) -> Result<Self> {
        unsafe {
            // COM sudah STA; OleInitialize menambah layanan drag-drop (S_FALSE = sudah ada).
            OleInitialize(None)?;
            let target: IDropTarget = DropTarget {
                accepting: AtomicBool::new(false),
            }
            .into();
            RegisterDragDrop(hwnd, &target)?;
        }
        Ok(Self {
            hwnd,
            share_token: None,
            manager: None,
        })
    }

    /// Seret file keluar island (blok sampai drag selesai; OLE memompa pesan sendiri).
    pub fn drag_out(&self, paths: &[PathBuf]) -> Result<()> {
        unsafe {
            let pidls: Vec<*mut ITEMIDLIST> = paths
                .iter()
                .map(|p| ILCreateFromPathW(&HSTRING::from(p.as_os_str())))
                .filter(|p| !p.is_null())
                .collect();
            if pidls.is_empty() {
                return Ok(());
            }
            let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
            let result = SHCreateShellItemArrayFromIDLists(&list).and_then(|items| {
                let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
                SHDoDragDrop(Some(self.hwnd), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
            });
            for p in pidls {
                ILFree(Some(p));
            }
            result?;
        }
        Ok(())
    }

    /// Panel Bagikan Windows untuk file shelf (Nearby Share, email, app lain). Jendelanya harus
    /// aktif lebih dulu (`IslandWindows::prepare_share`).
    pub fn share(&mut self, paths: &[PathBuf]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let title = if paths.len() == 1 {
            island_providers::files::display_name(&paths[0])
        } else {
            format!("{} file", paths.len())
        };
        let paths = paths.to_vec();
        unsafe {
            let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
            let manager: DataTransferManager = interop.GetForWindow(self.hwnd)?;
            if let (Some(m), Some(token)) = (&self.manager, self.share_token.take()) {
                let _ = m.RemoveDataRequested(token);
            }
            // Dipanggil di UI thread saat panel Bagikan meminta datanya.
            let handler =
                TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(move |_, args| {
                    if let Some(args) = args.as_ref() {
                        let data = args.Request()?.Data()?;
                        data.Properties()?.SetTitle(&HSTRING::from(title.as_str()))?;
                        data.SetStorageItems(&storage_items(&paths)?, true)?;
                    }
                    Ok(())
                });
            self.share_token = Some(manager.DataRequested(&handler)?);
            self.manager = Some(manager);
            interop.ShowShareUIForWindow(self.hwnd)?;
        }
        Ok(())
    }
}

fn storage_items(paths: &[PathBuf]) -> windows::core::Result<windows_collections::IIterable<IStorageItem>> {
    let mut items: Vec<Option<IStorageItem>> = Vec::new();
    for p in paths {
        if let Ok(file) = StorageFile::GetFileFromPathAsync(&HSTRING::from(Path::new(p).as_os_str()))
            .and_then(|op| op.join())
        {
            items.push(Some(file.cast()?));
        }
    }
    // SAFETY: StorageFile adalah objek WinRT agile (bisa dipakai dari apartment mana pun).
    Ok(unsafe { windows_collections::IIterable::<IStorageItem>::from_unchecked(items) })
}

impl Drop for Shelf {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
        }
    }
}
