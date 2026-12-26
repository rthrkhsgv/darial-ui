//! Перетаскивание между нами и другими программами.
use super::app;
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

thread_local! {
    /// Тащили наружу, а отпустили снова над рабочим столом.
    pub static BACK: Cell<bool> = const { Cell::new(false) };
}

#[implement(IDropSource)]
pub struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if esc.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if keys.0 & MK_LBUTTON.0 != 0 {
            return S_OK;
        }
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        // Свои же файлы рабочий стол принял бы за новые и стал копировать.
        if super::shell::desktop_under(p) {
            BACK.set(true);
            return DRAGDROP_S_CANCEL;
        }
        DRAGDROP_S_DROP
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Плитка принимает то, что бросают на неё из Проводника и других программ.
#[implement(IDropTarget)]
pub struct Target {
    pub win: isize,
    pub to: RefCell<Option<IDropTarget>>,
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let to = app::target_of(self.win);
        self.to.replace(to.clone());
        match to {
            Some(t) => unsafe { t.DragEnter(data.as_ref(), keys, *at, effect) },
            None => {
                unsafe { *effect = DROPEFFECT_NONE };
                Ok(())
            }
        }
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let to = self.to.borrow().clone();
        match to {
            Some(t) => unsafe { t.DragOver(keys, *at, effect) },
            None => {
                unsafe { *effect = DROPEFFECT_NONE };
                Ok(())
            }
        }
    }
    fn DragLeave(&self) -> Result<()> {
        app::target_left(self.win);
        let to = self.to.take();
        to.map_or(Ok(()), |t| unsafe { t.DragLeave() })
    }
    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        app::target_left(self.win);
        let to = self.to.take();
        to.map_or(Ok(()), |t| unsafe { t.Drop(data.as_ref(), keys, *at, effect) })
    }
}
