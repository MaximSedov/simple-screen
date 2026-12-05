use crate::bitmap::{header, wide, Bitmap, Result};
use std::{
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    slice,
};
use winapi::{
    shared::windef::HWND,
    um::{commdlg::*, winbase::*, wingdi::BITMAPINFOHEADER, winuser::*},
};

pub fn choose_path(owner: HWND) -> Result<Option<PathBuf>> {
    unsafe {
        let mut path = vec![0u16; 32768];
        let name = wide(crate::preferences::tr("Снимок.png"));
        path[..name.len()].copy_from_slice(&name);
        let filter = wide(&format!(
            "{}\0*.png\0",
            crate::preferences::tr("Изображение PNG (*.png)")
        ));
        let extension = wide("png");
        let title = wide(crate::preferences::tr("Сохранить снимок"));
        let mut dlg: OPENFILENAMEW = zeroed();
        dlg.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dlg.hwndOwner = owner;
        dlg.lpstrFile = path.as_mut_ptr();
        dlg.nMaxFile = path.len() as _;
        dlg.lpstrFilter = filter.as_ptr();
        dlg.lpstrDefExt = extension.as_ptr();
        dlg.lpstrTitle = title.as_ptr();
        dlg.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;
        if GetSaveFileNameW(&mut dlg) == 0 {
            let code = CommDlgExtendedError();
            if code != 0 {
                return Err(format!(
                    "{} ({code})",
                    crate::preferences::tr("Ошибка диалога сохранения Windows")
                ));
            }
            return Ok(None);
        }
        let len = path.iter().position(|c| *c == 0).unwrap();
        Ok(Some(OsString::from_wide(&path[..len]).into()))
    }
}
pub fn save(path: &Path, image: &Bitmap) -> Result<()> {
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

pub fn copy(owner: HWND, image: &Bitmap) -> Result<()> {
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
