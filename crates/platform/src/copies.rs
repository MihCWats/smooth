//! The windows Explorer shows while files are copied, moved or deleted.
use crate::util::hwnd;
use crate::wins;
use smooth_core::tasks::done;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

/// How long Explorer may take for an answer, in milliseconds.
const PATIENCE: u32 = 1000;

/// Is it one of them? Explorer keeps old ones, but does not show them.
pub fn is_one(h: isize) -> bool {
    wins::class(hwnd(h)) == "OperationStatusWindow"
}

/// Several at once share a window, and its title only says how many there are. How far each one is stands in the
/// window, where screen readers get at it. Tells how far the last of them is, once a second, until the title says it.
pub fn follow(h: isize, tell: impl Fn(u8)) {
    let Ok((ui, wanted, tiles)) = ask() else { return };
    while unsafe { IsWindowVisible(hwnd(h)) }.as_bool() && is_one(h) && done(&wins::title(h)).is_none() {
        let last = || unsafe {
            let all = ui.ElementFromHandle(hwnd(h))?.FindAllBuildCache(TreeScope_Descendants, &tiles, &wanted)?;
            let names = (0..all.Length()?).filter_map(|i| all.GetElement(i).ok()?.CachedName().ok());
            Ok::<_, Error>(names.filter_map(|n| done(&n.to_string())).min())
        };
        if let Ok(Some(n)) = last() {
            tell(n);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
fn ask() -> Result<(IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition)> {
    unsafe {
        let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        ui.SetConnectionTimeout(PATIENCE)?;
        ui.SetTransactionTimeout(PATIENCE)?;
        let wanted = ui.CreateCacheRequest()?;
        wanted.AddProperty(UIA_NamePropertyId)?;
        let tiles = ui.CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(BSTR::from("OperationTileDialog")))?;
        Ok((ui, wanted, tiles))
    }
}
