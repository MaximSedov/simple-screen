use crate::{
    editor::bitmap::{header, Bitmap},
    AppResult,
};
use std::{
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    slice,
};
use winapi::{
    shared::windef::HWND,
    um::{winbase::*, wingdi::BITMAPINFOHEADER, winuser::*},
};

pub fn screenshot_name() -> String {
    let mut time = unsafe { zeroed() };
    unsafe { winapi::um::sysinfoapi::GetLocalTime(&mut time) };
    format!(
        "{}_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}-{:03}.png",
        crate::preferences::tr("Снимок"),
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
        time.wMilliseconds
    )
}

pub fn choose_path(
    owner: HWND,
    filename: Option<&str>,
    folder: Option<&Path>,
) -> windows::core::Result<Option<PathBuf>> {
    use crate::preferences::tr;
    use windows::{
        core::{w, HRESULT, HSTRING, PCWSTR},
        Win32::{
            Foundation::{ERROR_CANCELLED, HWND as WindowHandle},
            System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
            UI::Shell::{
                Common::COMDLG_FILTERSPEC, FOLDERID_Downloads, FileOpenDialog, FileSaveDialog,
                IFileDialog, IShellItem, SHCreateItemFromParsingName, SHGetKnownFolderItem,
                FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
                FOS_PICKFOLDERS, KF_FLAG_CREATE, SIGDN_FILESYSPATH,
            },
        },
    };
    unsafe {
        let class = if filename.is_some() {
            FileSaveDialog
        } else {
            FileOpenDialog
        };
        let dialog: IFileDialog = CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?;
        let mut options =
            dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_PATHMUSTEXIST;
        if let Some(name) = filename {
            options |= FOS_OVERWRITEPROMPT;
            let label = HSTRING::from(tr("Изображение PNG (*.png)"));
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(label.as_ptr()),
                pszSpec: w!("*.png"),
            }])?;
            dialog.SetDefaultExtension(w!("png"))?;
            dialog.SetFileName(&HSTRING::from(name))?;
            dialog.SetTitle(&HSTRING::from(tr("Сохранить снимок")))?;
        } else {
            options |= FOS_PICKFOLDERS;
            dialog.SetTitle(&HSTRING::from(tr("Папка для снимков")))?;
        }
        dialog.SetOptions(options)?;
        let start_folder: IShellItem = match folder.filter(|p| p.is_dir()) {
            Some(path) => SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?,
            None => SHGetKnownFolderItem(&FOLDERID_Downloads, KF_FLAG_CREATE, None)?,
        };
        dialog.SetFolder(&start_folder)?;
        match dialog.Show(Some(WindowHandle(owner.cast()))) {
            Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => Ok(None),
            Err(e) => Err(e),
            Ok(()) => {
                let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = OsString::from_wide(name.as_wide());
                CoTaskMemFree(Some(name.0.cast()));
                Ok(Some(PathBuf::from(path)))
            }
        }
    }
}
pub fn save(path: &Path, image: &Bitmap) -> AppResult<()> {
    let dir = path.parent().ok_or("Недопустимый путь к файлу")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    image.png(tmp.as_file_mut())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
// CF_DIB uses bottom-up BGR scanlines aligned to four bytes. A 24-bit DIB
// also avoids exposing the undefined alpha channel left by Windows text drawing.
fn dib_stride(image: &Bitmap) -> usize {
    (image.w as usize * 3).next_multiple_of(4)
}

fn write_dib_rows(image: &Bitmap, output: &mut [u8]) {
    let rows = image.bytes().rchunks_exact(image.w as usize * 4);
    for (row, dst) in rows.zip(output.chunks_exact_mut(dib_stride(image))) {
        for (src, pixel) in row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst.as_chunks_mut::<3>().0)
        {
            pixel.copy_from_slice(&src[..3]);
        }
    }
}

pub fn copy(owner: HWND, image: &Bitmap) -> AppResult<()> {
    let offset = size_of::<BITMAPINFOHEADER>();
    let size = dib_stride(image) * image.h as usize;
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, offset + size);
        if mem.is_null() {
            return Err("Недостаточно памяти для буфера обмена".into());
        }
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            GlobalFree(mem);
            return Err("Не удалось подготовить буфер обмена".into());
        }
        let mut info = header(image.w, image.h);
        info.biBitCount = 24;
        info.biSizeImage = size as u32;
        p.cast::<BITMAPINFOHEADER>().write(info);
        write_dib_rows(image, slice::from_raw_parts_mut(p.add(offset), size));
        GlobalUnlock(mem);
        if OpenClipboard(owner) == 0 {
            GlobalFree(mem);
            return Err("Буфер обмена занят. Попробуйте ещё раз.".into());
        }
        let ok = EmptyClipboard() != 0 && !SetClipboardData(CF_DIB, mem as _).is_null();
        CloseClipboard();
        if !ok {
            GlobalFree(mem);
            return Err("Windows не удалось скопировать снимок".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_rows_are_bottom_up_bgr_with_dword_padding() {
        let mut img = Bitmap::new(2, 2).unwrap();
        img.bytes_mut()
            .copy_from_slice(&[0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0]);
        let mut data = vec![0; dib_stride(&img) * 2];
        write_dib_rows(&img, &mut data);
        assert_eq!(data, [255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 255, 0, 0, 0]);
    }
}
