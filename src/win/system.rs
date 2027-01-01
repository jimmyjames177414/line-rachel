//! touches: windows, settings, programs
//! The volume, dark mode, the programs in the Start menu, and opening a program or a page.
use super::wide;
use line_core::world::{Dark, Slip};
use windows::core::PWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND, LPARAM, WPARAM};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD};
use windows::Win32::UI::Shell::{BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, ShellExecuteW, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_SHOWNORMAL, WM_SETTINGCHANGE};

fn on_own_thread<R: Send>(apartment: bool, f: impl FnOnce() -> R + Send) -> Result<R, String> {
    std::thread::scope(|s| {
        s.spawn(|| unsafe {
            let _ = CoInitializeEx(None, if apartment { COINIT_APARTMENTTHREADED } else { COINIT_MULTITHREADED });
            let r = f();
            CoUninitialize();
            r
        })
        .join()
        .map_err(|_| "a call into Windows broke".to_string())
    })
}

fn speaker<R: Send>(f: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<R> + Send) -> Result<R, String> {
    on_own_thread(false, || unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        f(&v)
    })?
    .map_err(|e| format!("the speaker did not answer: {}", e.message()))
}
pub fn volume() -> Result<u8, String> {
    speaker(|v| unsafe { v.GetMasterVolumeLevelScalar() }).map(|x| (x * 100.0).round() as u8)
}
pub fn set_volume(p: u8) -> Result<(), String> {
    speaker(move |v| unsafe { v.SetMasterVolumeLevelScalar(p.min(100) as f32 / 100.0, std::ptr::null()) })
}
pub fn muted() -> Result<bool, String> {
    speaker(|v| unsafe { v.GetMute() }).map(|b| b.as_bool())
}
pub fn set_muted(on: bool) -> Result<(), String> {
    speaker(move |v| unsafe { v.SetMute(on, std::ptr::null()) })
}

const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const PROGRAMS: &str = "AppsUseLightTheme";
const TASKBAR: &str = "SystemUsesLightTheme";
pub fn dark() -> Result<Dark, String> {
    let read = |name| {
        let mut v = 1u32;
        let mut n = 4u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(THEME).ptr(), wide(name).ptr(), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n)) };
        // Where nobody ever chose, there is nothing, and Windows is light.
        if r != ERROR_FILE_NOT_FOUND {
            r.ok().map_err(|e| format!("the setting can't be read: {}", e.message()))?;
        }
        Ok::<_, String>(v == 0)
    };
    Ok(Dark { programs: read(PROGRAMS)?, taskbar: read(TASKBAR)? })
}
pub fn set_dark(to: Dark) -> Result<(), String> {
    for (name, dark) in [(PROGRAMS, to.programs), (TASKBAR, to.taskbar)] {
        let v = u32::from(!dark);
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(THEME).ptr(), wide(name).ptr(), REG_DWORD.0, Some(&v as *const _ as *const _), 4) }
            .ok()
            .map_err(|e| format!("the setting can't be changed: {}", e.message()))?;
    }
    let what = wide("ImmersiveColorSet");
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.ptr().0 as isize), SMTO_ABORTIFHUNG, 300, None);
    }
    Ok(())
}

unsafe fn shown(i: &IShellItem, how: SIGDN) -> Option<String> {
    let p: PWSTR = i.GetDisplayName(how).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// The Start menu's own list without this app: name, and what Windows calls it.
pub fn apps() -> Vec<(String, String)> {
    on_own_thread(true, || unsafe {
        let mut out = vec![];
        let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(wide("shell:AppsFolder").ptr(), None) else { return out };
        let Ok(list) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut one = [None];
            let mut n = 0;
            if list.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = one[0].take() else { break };
            if let (Some(name), Some(id)) = (shown(&i, SIGDN_NORMALDISPLAY), shown(&i, SIGDN_PARENTRELATIVEPARSING)) {
                out.push((name, id));
            }
        }
        out.retain(|(name, _)| name != super::APP);
        out
    })
    .unwrap_or_default()
}

fn open(what: &str) -> Result<(), Slip> {
    let what = what.to_string();
    let r = on_own_thread(true, move || unsafe { ShellExecuteW(Some(HWND::default()), wide("open").ptr(), wide(&what).ptr(), None, None, SW_SHOWNORMAL).0 as usize }).map_err(Slip::Failed)?;
    if r > 32 {
        Ok(())
    } else {
        Err(Slip::Failed("Windows could not open it".into()))
    }
}
pub fn open_app(id: &str) -> Result<(), Slip> {
    open(&format!("shell:AppsFolder\\{id}"))
}
/// Only addresses that passed the gate come here; it is checked once more all the same.
pub fn open_page(url: &str) -> Result<(), Slip> {
    if !line_core::gate::normal_address(url) {
        return Err(Slip::Failed("that isn't a normal web address".into()));
    }
    open(url)
}

pub fn time_of_day() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let (h, half) = (if t.wHour % 12 == 0 { 12 } else { t.wHour % 12 }, if t.wHour < 12 { "AM" } else { "PM" });
    format!("{h}:{:02} {half}", t.wMinute)
}
