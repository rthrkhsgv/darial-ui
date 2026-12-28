//! Рабочий стол глазами Windows: что на нём лежит, как выглядит и что с этим можно делать.
use crate::tiles::Art;
use crate::win::{class_of, is_desktop};
use image::RgbaImage;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::Common::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Место вещи в оболочке. Освобождается вместе с ней.
pub struct Id(*mut ITEMIDLIST);
impl Id {
    pub fn get(&self) -> *const ITEMIDLIST {
        self.0
    }
}
impl Clone for Id {
    fn clone(&self) -> Id {
        Id(unsafe { ILClone(self.0) })
    }
}
impl Drop for Id {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) }
    }
}

#[derive(Clone)]
pub struct Item {
    pub id: Id,
    /// Путь или номер вроде `::{645FF040-…}`.
    pub key: String,
    pub name: String,
    pub folder: bool,
    /// На него можно что-нибудь бросить.
    pub takes: bool,
    pub rename: bool,
}

pub fn folder() -> Result<IShellFolder> {
    unsafe { SHGetDesktopFolder() }
}
pub fn name_of(f: &IShellFolder, id: *const ITEMIDLIST, how: SHGDNF) -> Option<String> {
    unsafe {
        let mut r = STRRET::default();
        f.GetDisplayNameOf(id, how, &mut r).ok()?;
        let mut p = PWSTR::null();
        StrRetToStrW(&mut r, Some(id), &mut p).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
/// Папки, чьё содержимое и есть рабочий стол: своя и общая для всех.
fn homes() -> Vec<String> {
    [FOLDERID_Desktop, FOLDERID_PublicDesktop]
        .iter()
        .filter_map(|id| unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s.map(|s| s.to_lowercase())
        })
        .collect()
}
/// «Этот компьютер», корзина и прочее показываются, только если их включил пользователь.
fn wanted(key: &str, homes: &[String]) -> bool {
    let class = match key.strip_prefix("::") {
        Some(c) => c,
        None => {
            let low = key.to_lowercase();
            let (dir, file) = low.rsplit_once('\\').unwrap_or(("", &low));
            if homes.iter().any(|h| h == dir) {
                return file != "desktop.ini" && file != "thumbs.db";
            }
            // Папка пользователя называет себя путём.
            match std::env::var("USERPROFILE") {
                Ok(u) if u.eq_ignore_ascii_case(key) => "{59031a47-3f72-44a7-89c5-5595fe6b30ee}",
                _ => return false,
            }
        }
    };
    let class = class.split('\\').next().unwrap_or(class);
    let mut v = 1u32;
    let mut n = 4u32;
    let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel");
    let known = unsafe { RegGetValueW(HKEY_CURRENT_USER, path, &HSTRING::from(class), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) } == ERROR_SUCCESS;
    // Корзина видна, пока её не спрятали; остальное наоборот.
    if known {
        v == 0
    } else {
        class.eq_ignore_ascii_case("{645FF040-5081-101B-9F08-00AA002F954E}")
    }
}

pub fn list(f: &IShellFolder) -> Vec<Item> {
    let mut out = vec![];
    let homes = homes();
    unsafe {
        let mut e = None;
        let what = (SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0) as u32;
        if f.EnumObjects(HWND::default(), what, &mut e).is_err() {
            return out;
        }
        let Some(e) = e else { return out };
        loop {
            let (mut one, mut n) = ([std::ptr::null_mut(); 1], 0);
            if e.Next(&mut one, Some(&mut n)) != S_OK || n == 0 {
                break;
            }
            let id = Id(one[0]);
            let Some(key) = name_of(f, id.get(), SHGDN_FORPARSING) else { continue };
            if !wanted(&key, &homes) {
                continue;
            }
            let Some(name) = name_of(f, id.get(), SHGDN_NORMAL) else { continue };
            let mut a = (SFGAO_FOLDER.0 | SFGAO_STREAM.0 | SFGAO_DROPTARGET.0 | SFGAO_CANRENAME.0 | SFGAO_HIDDEN.0 | SFGAO_LINK.0) as u32;
            let _ = f.GetAttributesOf(&[id.get()], &mut a);
            let is = |x: u32| a & x != 0;
            if is(SFGAO_HIDDEN.0 as u32) {
                continue;
            }
            // Архив тоже «папка», но выглядеть должен архивом.
            let folder = is(SFGAO_FOLDER.0 as u32) && !is(SFGAO_STREAM.0 as u32) && !key.starts_with("::") && std::path::Path::new(&key).is_dir();
            out.push(Item { folder, takes: is(SFGAO_DROPTARGET.0 as u32), rename: is(SFGAO_CANRENAME.0 as u32), id, key, name });
        }
    }
    // Папки, потом остальное, внутри по имени: так же раскладывает и сама Windows.
    out.sort_by_cached_key(|i| (!i.key.starts_with("::"), !i.folder, i.name.to_lowercase()));
    out
}

/// Следить за папками самим: оболочка рассказывает не обо всём, что делают другие программы.
pub fn watch(tell: impl Fn() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        use windows::Win32::Storage::FileSystem::*;
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
        let all: Vec<HANDLE> = homes().iter().filter_map(|h| FindFirstChangeNotificationW(&HSTRING::from(h), false, what).ok()).collect();
        while !all.is_empty() {
            let n = WaitForMultipleObjects(&all, false, INFINITE).0 as usize;
            if n >= all.len() || FindNextChangeNotification(all[n]).is_err() {
                return;
            }
            tell();
        }
    });
}

/// Есть ли у папки собственный значок, который выбрал пользователь.
fn dressed(path: &str) -> bool {
    std::fs::read(std::path::Path::new(path).join("desktop.ini")).is_ok_and(|b| {
        let text: String = b.iter().filter(|c| **c != 0).map(|c| (*c as char).to_ascii_lowercase()).collect();
        text.contains("iconresource") || text.contains("iconfile")
    })
}
/// Долго: читает с диска, а то и из сети.
pub fn art(key: &str, folder: bool, px: i32) -> Art {
    if folder && !dressed(key) {
        return Art::Folder;
    }
    unsafe {
        let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&HSTRING::from(key), None) else { return Art::Empty };
        let get = |how: SIIGBF| {
            i.GetImage(SIZE { cx: px, cy: px }, how).ok().and_then(|b| {
                let p = pixels(b);
                let _ = DeleteObject(b.into());
                p
            })
        };
        // Пустая картинка хуже никакой.
        let good = |p: &RgbaImage| p.pixels().any(|p| p[3] > 12 && (p[0] | p[1] | p[2]) > 0);
        let end = key.rsplit('.').next().unwrap_or("").to_lowercase();
        if ["jpg", "jpeg", "png", "webp", "bmp", "gif", "heic", "mp4", "mov", "mkv", "avi"].contains(&end.as_str()) {
            if let Some(p) = get(SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK).filter(good) {
                return Art::photo(&p);
            }
        }
        get(SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).filter(good).or_else(|| listed(key)).map_or(Art::Empty, |p| Art::logo(&p))
    }
}
/// Значок из общего списка Windows: старый способ, зато работает всегда.
fn listed(key: &str) -> Option<RgbaImage> {
    unsafe {
        let mut id = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(key), None, &mut id, 0, None).ok()?;
        let id = Id(id);
        let mut i = SHFILEINFOW::default();
        if SHGetFileInfoW(PCWSTR(id.get() as _), Default::default(), Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_PIDL | SHGFI_SYSICONINDEX) == 0 {
            return None;
        }
        let mut found = None;
        for size in [SHIL_JUMBO, SHIL_EXTRALARGE, SHIL_LARGE] {
            let Ok(l) = SHGetImageList::<windows::Win32::UI::Controls::IImageList>(size as i32) else { continue };
            let Ok(icon) = l.GetIcon(i.iIcon, 1) else { continue };
            let mut n = ICONINFO::default();
            if GetIconInfo(icon, &mut n).is_ok() {
                found = pixels(n.hbmColor);
                let _ = DeleteObject(n.hbmColor.into());
                let _ = DeleteObject(n.hbmMask.into());
            }
            let _ = DestroyIcon(icon);
            if found.is_some() {
                break;
            }
        }
        found
    }
}
fn pixels(b: HBITMAP) -> Option<RgbaImage> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) == 0 || m.bmWidth <= 0 || m.bmHeight == 0 {
            return None;
        }
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut i = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut i, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if n == 0 {
            return None;
        }
        // Старые значки бывают вовсе без прозрачности: все нули означают «не сказано».
        let plain = px.chunks_exact(4).all(|p| p[3] == 0);
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2);
            match p[3] {
                _ if plain => p[3] = 255,
                0 => {}
                // Цвета приходят уже умноженными на прозрачность.
                a => p[..3].iter_mut().for_each(|c| *c = (*c as u32 * 255 / a as u32).min(255) as u8),
            }
        }
        RgbaImage::from_raw(w as u32, h as u32, px)
    }
}

/// Кто примет то, что бросят на эту вещь. Обычно отвечает рабочий стол, а если нет, то сама папка.
pub fn drop_target(f: &IShellFolder, h: HWND, i: &Item) -> Option<windows::Win32::System::Ole::IDropTarget> {
    unsafe {
        f.GetUIObjectOf(h, &[i.id.get()], None).ok().or_else(|| {
            let mut id = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(&i.key), None, &mut id, 0, None).ok()?;
            let id = Id(id);
            if i.folder {
                SHBindToObject::<_, _, IShellFolder>(None, id.get(), None).ok()?.CreateViewObject(h).ok()
            } else {
                let mut child = std::ptr::null_mut();
                let up: IShellFolder = SHBindToParent(id.get(), Some(&mut child)).ok()?;
                up.GetUIObjectOf(h, &[child as *const _], None).ok()
            }
        })
    }
}

/// Новое имя. Спрашивается у самой папки, где лежит файл. Возвращает новый путь.
pub fn set_name(h: HWND, key: &str, name: &str) -> Result<String> {
    unsafe {
        let mut id = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(key), None, &mut id, 0, None)?;
        let id = Id(id);
        let mut child = std::ptr::null_mut();
        let f: IShellFolder = SHBindToParent(id.get(), Some(&mut child))?;
        let mut new = std::ptr::null_mut();
        f.SetNameOf(Some(h), child, &HSTRING::from(name), SHGDNF(SHGDN_INFOLDER.0 | SHGDN_FOREDITING.0), Some(&mut new))?;
        let new = Id(new);
        name_of(&f, if new.get().is_null() { child } else { new.get() }, SHGDN_FORPARSING).ok_or(E_FAIL.into())
    }
}

pub fn launch(h: HWND, id: &Id) {
    unsafe {
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_IDLIST | SEE_MASK_ASYNCOK | SEE_MASK_FLAG_LOG_USAGE,
            hwnd: h,
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // Место на рабочем столе и есть полное место: выше него ничего нет.
        i.lpIDList = id.get() as _;
        let _ = ShellExecuteExW(&mut i);
    }
}

/// Где у Проводника окно с его значками.
fn icons_window() -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if matches!(class_of(h).as_str(), "Progman" | "WorkerW") {
                if let Ok(v) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None) {
                    if let Ok(i) = FindWindowExW(Some(v), None, w!("SysListView32"), None) {
                        *(l.0 as *mut Option<HWND>) = Some(i);
                        return false.into();
                    }
                }
            }
        }
        true.into()
    }
    let mut out: Option<HWND> = None;
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out
}
/// Обычные значки прячутся, но не трогаются: настройка Windows остаётся прежней.
pub fn windows_icons(on: bool) {
    if let Some(h) = icons_window() {
        // Сам человек мог попросить Windows не показывать значки.
        let mut off = 0u32;
        let mut n = 4u32;
        unsafe {
            let _ = RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
                w!("HideIcons"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut off as *mut _ as _),
                Some(&mut n),
            );
        }
        if on {
            bare(h, false);
            show(h, off != 1);
        } else {
            // Скрытому окну Проводник не может сдать новую папку и отвечает ошибкой 16389. Поэтому окно остаётся
            // на месте и работает, только от него ничего не видно.
            let done = bare(h, true);
            show(h, done);
        }
    }
}
fn show(h: HWND, on: bool) {
    unsafe {
        if (GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0) != on {
            let _ = ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE });
        }
    }
}
/// Оставить от окна пустое место или вернуть ему всю площадь. Получилось ли.
fn bare(h: HWND, on: bool) -> bool {
    unsafe {
        let probe = CreateRectRgn(0, 0, 0, 0);
        let is = GetWindowRgn(h, probe) != RGN_ERROR;
        let _ = DeleteObject(probe.into());
        if is == on {
            return true;
        }
        // Дальше эта область принадлежит Windows.
        let none = on.then(|| CreateRectRgn(0, 0, 0, 0));
        let ok = SetWindowRgn(h, none, true) != 0;
        if let (false, Some(r)) = (ok, none) {
            let _ = DeleteObject(r.into());
        }
        ok
    }
}
/// Проводник предлагает назвать новую папку в своём списке, а его не видно. Забрать это у него: сказать, предлагал ли.
pub fn take_naming() -> bool {
    const EDIT: u32 = 0x1000 + 24;
    const CANCEL: u32 = 0x1000 + 179;
    let Some(h) = icons_window() else { return false };
    let ask = |m: u32| {
        let mut out = 0usize;
        unsafe { SendMessageTimeoutW(h, m, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 500, Some(&mut out)) };
        out
    };
    let e = HWND(ask(EDIT) as _);
    if e.is_invalid() || !unsafe { IsWindow(Some(e)) }.as_bool() {
        return false;
    }
    ask(CANCEL);
    true
}
pub fn start_guard() {
    if let Ok(e) = std::env::current_exe() {
        let _ = std::process::Command::new(e).args([crate::GUARD, &std::process::id().to_string()]).spawn();
    }
}
pub fn guard(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, INFINITE);
            let _ = CloseHandle(p);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        // Могла уже запуститься новая.
        if FindWindowW(super::app::CLASS, None).is_err() {
            windows_icons(true);
        }
    }
}

/// Рабочий стол, каким его держит Проводник.
fn view() -> Result<IFolderView> {
    use windows::Win32::System::Variant::VARIANT;
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let d = all.FindWindowSW(&VARIANT::from(0i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let b: IShellBrowser = d.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        b.QueryActiveShellView()?.cast()
    }
}
/// Попросить Проводник открыть для этих вещей своё меню, каким оно бывает в Windows 11. Самим его не нарисовать.
pub fn menu(ids: &[Id], at: POINT) -> bool {
    let Some(list) = icons_window() else { return false };
    let ask = || -> Result<()> {
        unsafe {
            let v = view()?;
            for (n, id) in ids.iter().enumerate() {
                let how = SVSI_SELECT.0 | SVSI_NOTAKEFOCUS.0 | if n == 0 { SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0 } else { 0 };
                v.SelectAndPositionItems(1, &id.get(), None, how as u32)?;
            }
            let host = GetParent(list)?;
            let mut pid = 0;
            GetWindowThreadProcessId(host, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = SetForegroundWindow(GetAncestor(host, GA_ROOT));
            let at = (at.y as u16 as u32) << 16 | at.x as u16 as u32;
            PostMessageW(Some(host), WM_CONTEXTMENU, WPARAM(list.0 as usize), LPARAM(at as i32 as isize))
        }
    };
    !ids.is_empty() && ask().is_ok()
}
/// В списке Проводника ничего не должно оставаться выделенным: этого не видно, а меню пустого места и Delete достались
/// бы выделенному.
pub fn unselect() {
    const NEXT: u32 = 0x1000 + 12;
    const SELECTED: u32 = 0x1000 + 50;
    let Some(list) = icons_window() else { return };
    let ask = |m: u32, w: usize, l: isize| {
        let mut out = 0usize;
        unsafe { SendMessageTimeoutW(list, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 300, Some(&mut out)) };
        out
    };
    let any = || ask(SELECTED, 0, 0) > 0;
    if !any() {
        return;
    }
    let Ok(v) = view() else { return };
    unsafe {
        // Оба способа описаны, но через границу программ проходят не везде; остаётся снимать по одной.
        let _ = v.SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32);
        if any() {
            let _ = v.cast::<IShellView>().and_then(|v| v.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32));
        }
        for _ in 0..50 {
            let n = ask(NEXT, usize::MAX, 2) as i32;
            if !any() || n < 0 || v.SelectItem(n, SVSI_DESELECT.0 as u32).is_err() {
                break;
            }
        }
    }
}
/// Открыто ли сейчас меню Проводника, новое или старое.
pub fn menu_open() -> bool {
    struct Look(u32, bool);
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(l.0 as *mut Look);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == look.0 && IsWindowVisible(h).as_bool() && matches!(class_of(h).as_str(), "#32768" | "Microsoft.UI.Content.PopupWindowSiteBridge" | "Xaml_WindowedPopupClass") {
                look.1 = true;
            }
            (!look.1).into()
        }
    }
    let Some(list) = icons_window() else { return false };
    let mut look = Look(0, false);
    unsafe {
        GetWindowThreadProcessId(list, Some(&mut look.0));
        let _ = EnumWindows(Some(each), LPARAM(&mut look as *mut _ as isize));
    }
    look.1
}

/// Где значки стояли у самой Windows: чтобы ничего не искать заново.
pub fn old_places(f: &IShellFolder, items: &[Item]) -> Vec<Option<(i32, i32)>> {
    let read = || -> Result<Vec<Option<(i32, i32)>>> {
        unsafe {
            let v = view()?;
            let own = icons_window();
            let _ = f;
            Ok(items
                .iter()
                .map(|i| {
                    let mut p = v.GetItemPosition(i.id.get()).ok()?;
                    if let Some(o) = own {
                        let _ = ClientToScreen(o, &mut p);
                    }
                    Some((p.x, p.y))
                })
                .collect())
        }
    };
    read().unwrap_or_else(|_| vec![None; items.len()])
}

/// Что под этой точкой, если не считать нас самих и прозрачных окон поверх всего.
pub fn desktop_under(at: POINT) -> bool {
    struct Look {
        at: POINT,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(l.0 as *mut Look);
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || class_of(h).starts_with("SmoothDesk") {
                return true.into();
            }
            if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
                return true.into();
            }
            let mut hidden = 0u32;
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut hidden as *mut _ as _, 4);
            let mut r = RECT::default();
            if hidden != 0 || GetWindowRect(h, &mut r).is_err() || !PtInRect(&r, look.at).as_bool() {
                return true.into();
            }
            // Окно может быть во весь экран, а занимать только свои островки.
            let shape = CreateRectRgn(0, 0, 0, 0);
            let kind = GetWindowRgn(h, shape);
            let inside = kind == RGN_ERROR || PtInRegion(shape, look.at.x - r.left, look.at.y - r.top).as_bool();
            let _ = DeleteObject(shape.into());
            if !inside {
                return true.into();
            }
            look.found = Some(h);
            false.into()
        }
    }
    let mut look = Look { at, found: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut look as *mut _ as isize));
    }
    look.found.is_none_or(is_desktop)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icons_that_are_not_seen_still_work() {
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP | WS_VISIBLE, 0, 0, 50, 50, None, None, None, None).unwrap();
            for _ in 0..2 {
                assert!(bare(h, true) && IsWindowVisible(h).as_bool());
                let r = CreateRectRgn(0, 0, 9, 9);
                assert!(GetWindowRgn(h, r) != RGN_ERROR && !PtInRegion(r, 5, 5).as_bool());
                let _ = DeleteObject(r.into());
            }
            assert!(bare(h, false) && bare(h, false));
            let r = CreateRectRgn(0, 0, 0, 0);
            assert_eq!(GetWindowRgn(h, r), RGN_ERROR);
            let _ = DeleteObject(r.into());
            let _ = DestroyWindow(h);
        }
    }
}
