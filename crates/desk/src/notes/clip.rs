//! Картинки в буфере обмена.
use super::store::picture;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

const TEXT: u32 = 13;
const DIB: u32 = 8;
const FILES: u32 = 15;

/// Что вставить: готовый файл и его вид.
pub type Photo = (Vec<u8>, String);

fn png() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}
fn has(f: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(f).is_ok() }
}
/// Есть ли картинка, которую вставили бы вместо текста.
pub fn photo_waits() -> bool {
    !has(TEXT) && (has(png()) || has(DIB) || has(FILES))
}

pub fn files(drop: HDROP) -> Vec<PathBuf> {
    unsafe {
        (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|n| {
                let mut b = vec![0u16; DragQueryFileW(drop, n, None) as usize + 1];
                let len = DragQueryFileW(drop, n, Some(&mut b)) as usize;
                PathBuf::from(String::from_utf16_lossy(&b[..len]))
            })
            .collect()
    }
}
pub fn from_files(all: Vec<PathBuf>) -> Vec<Photo> {
    let one = |p: PathBuf| {
        let kind = p.extension()?.to_string_lossy().to_lowercase();
        // Файл, который не открывается, превратился бы в пустое место.
        let b = std::fs::read(&p).ok().filter(|_| picture(&p))?;
        image::load_from_memory(&b).ok()?;
        Some((b, kind))
    };
    all.into_iter().filter_map(one).collect()
}

pub fn photos(owner: HWND) -> Vec<Photo> {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return vec![];
        }
        let bytes = |f: u32| -> Option<Vec<u8>> {
            let g = HGLOBAL(GetClipboardData(f).ok()?.0);
            let p = GlobalLock(g) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
            let _ = GlobalUnlock(g);
            Some(v)
        };
        // PNG хранит прозрачность, поэтому лучше обычной картинки.
        let png = bytes(png()).filter(|b| image::load_from_memory(b).is_ok()).map(|b| (b, "png".to_string()));
        let one = png.or_else(|| Some((encode(&from_dib(&bytes(DIB)?)?)?, "png".into())));
        let paths = if one.is_none() { GetClipboardData(FILES).map(|h| files(HDROP(h.0))).unwrap_or_default() } else { vec![] };
        let _ = CloseClipboard();
        one.map_or_else(|| from_files(paths), |p| vec![p])
    }
}
fn encode(i: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut b = std::io::Cursor::new(vec![]);
    i.write_to(&mut b, image::ImageFormat::Png).ok()?;
    Some(b.into_inner())
}

/// В буфере лежит файл BMP без первых 14 байт.
fn from_dib(d: &[u8]) -> Option<image::RgbaImage> {
    let int = |at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
    let head = int(0)?;
    let bits = u16::from_le_bytes(d.get(14..16)?.try_into().ok()?);
    let (how, colours) = (int(16)?, int(32)?);
    let masks = if how == 3 && head == 40 { 12 } else { 0 };
    let table = if bits <= 8 {
        if colours == 0 {
            1 << bits
        } else {
            colours.min(256)
        }
    } else {
        colours.min(256)
    } * 4;
    let start = 14 + head + masks + table;
    let mut f = b"BM".to_vec();
    f.extend((14 + d.len() as u32).to_le_bytes());
    f.extend([0; 4]);
    f.extend(start.to_le_bytes());
    f.extend(d);
    let mut i = image::load_from_memory_with_format(&f, image::ImageFormat::Bmp).ok()?.to_rgba8();
    // Многие программы оставляют прозрачность нулевой, хотя картинка видна.
    if i.pixels().all(|p| p[3] == 0) {
        i.pixels_mut().for_each(|p| p[3] = 255);
    }
    Some(i)
}
fn to_dib(i: &image::RgbaImage) -> Vec<u8> {
    let mut d = vec![];
    d.extend(40u32.to_le_bytes());
    d.extend(i.width().to_le_bytes());
    d.extend(i.height().to_le_bytes());
    d.extend(1u16.to_le_bytes());
    d.extend(32u16.to_le_bytes());
    d.extend([0; 24]);
    // Снизу вверх.
    for y in (0..i.height()).rev() {
        for x in 0..i.width() {
            let p = i.get_pixel(x, y);
            d.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    d
}

pub fn copy(owner: HWND, file: &std::path::Path) -> Option<()> {
    let i = image::load_from_memory(&std::fs::read(file).ok()?).ok()?.to_rgba8();
    let all = [(png(), encode(&i)?), (DIB, to_dib(&i))];
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let _ = EmptyClipboard();
        for (f, b) in all {
            if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, b.len()) {
                let p = GlobalLock(g) as *mut u8;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
                    let _ = GlobalUnlock(g);
                    let _ = SetClipboardData(f, Some(HANDLE(g.0)));
                }
            }
        }
        let _ = CloseClipboard();
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_goes_there_and_back() {
        let i = image::RgbaImage::from_fn(5, 3, |x, y| image::Rgba([x as u8 * 40, y as u8 * 70, 9, 255]));
        assert_eq!(from_dib(&to_dib(&i)).unwrap(), i);
        // Без прозрачности: так копирует Paint.
        let bare = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 0]));
        assert_eq!(from_dib(&to_dib(&bare)).unwrap().get_pixel(1, 1).0, [1, 2, 3, 255]);
        assert!(from_dib(&[]).is_none() && from_dib(&[40, 0, 0, 0, 1]).is_none());
        // 24 бита, как у снимка экрана.
        let mut d = vec![];
        for n in [40u32, 1, 1, 1 | 24 << 16, 0, 4, 0, 0, 0, 0] {
            d.extend(n.to_le_bytes());
        }
        d.extend([3, 2, 1, 0]);
        assert_eq!(from_dib(&d).unwrap().get_pixel(0, 0).0, [1, 2, 3, 255]);
    }
}
