#![windows_subsystem = "windows"]

mod background;
mod skin;

use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::SetWindowSubclass;
use windows_sys::Win32::System::SystemServices::SS_OWNERDRAW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const START: usize = 101;
const CANCEL: usize = 102;
const BACKGROUND: usize = 103;
const MINIMIZE: usize = 104;
const CLOSE: usize = 105;
const UNIT: usize = 106;
const CLOCK: usize = 107;
const TIME_INPUT: usize = 108;
const ACTION: u32 = WM_APP + 1;
const TICK: usize = 1;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            if w & 0xffff == UNIT && w >> 16 == CBN_SELCHANGE as usize {
                InvalidateRect(l as HWND, null(), 0);
            } else if w >> 16 == 0 {
                PostMessageW(hwnd, ACTION, w & 0xffff, 0);
            }
        }
        WM_PAINT => {
            if let Some(skin) = skin::Skin::get(hwnd) {
                skin.paint(hwnd);
            } else {
                return DefWindowProcW(hwnd, msg, w, l);
            }
        }
        WM_DRAWITEM => {
            if let Some(skin) = skin::Skin::get(hwnd) {
                skin.draw_item(hwnd, &*(l as *const DRAWITEMSTRUCT));
                return 1;
            }
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            if let Some(skin) = skin::Skin::get(hwnd) {
                SetBkColor(w as HDC, 0x372d2d);
                SetTextColor(w as HDC, 0xffffff);
                return skin.field_brush as isize;
            }
        }
        WM_NCHITTEST => {
            let mut pt = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            ScreenToClient(hwnd, &mut pt);
            if (0..32).contains(&pt.y) && (0..380).contains(&pt.x) {
                return HTCAPTION as isize;
            }
            return HTCLIENT as isize;
        }
        WM_SETCURSOR if matches!(GetDlgCtrlID(w as HWND) as usize, START | CANCEL | BACKGROUND | CLOSE | MINIMIZE) => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

unsafe fn child(parent: HWND, class: &str, text: &str, style: u32, id: usize, rect: [i32; 4]) -> HWND {
    let [x, y, width, height] = rect;
    let hwnd = CreateWindowExW(
        0, wide(class).as_ptr(), wide(text).as_ptr(), WS_CHILD | style,
        x, y, width, height, parent, id as HMENU, GetModuleHandleW(null()), null(),
    );
    SendMessageW(hwnd, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as usize, 0);
    hwnd
}

struct Ui {
    window: HWND,
    setup: [HWND; 5],
    number: HWND,
    unit: HWND,
    clock: HWND,
    cancel: HWND,
}

impl Ui {
    unsafe fn create(window: HWND, skin: &skin::Skin) -> Self {
        let button = |text, id, rect| child(window, "BUTTON", text, WS_TABSTOP | BS_OWNERDRAW as u32, id, rect);
        ShowWindow(button("─", MINIMIZE, [380, 0, 35, 32]), SW_SHOW);
        ShowWindow(button("✕", CLOSE, [415, 0, 35, 32]), SW_SHOW);
        let number = child(window, "EDIT", "60", WS_TABSTOP | ES_NUMBER as u32, TIME_INPUT, [156, 201, 35, 19]);
        SendMessageW(number, WM_SETFONT, skin.edit_font as usize, 0);
        SendMessageW(number, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, 0);
        let spin = child(window, "msctls_updown32", "", UDS_ARROWKEYS | UDS_SETBUDDYINT | UDS_NOTHOUSANDS, 0, [192, 200, 16, 21]);
        SendMessageW(spin, UDM_SETBUDDY, number as usize, 0);
        SendMessageW(spin, UDM_SETRANGE32, 1, 86400);
        SendMessageW(spin, UDM_SETPOS32, 0, 60);
        SetWindowSubclass(spin, Some(skin::field_proc), 1, 0);
        let unit = child(window, "COMBOBOX", "", WS_TABSTOP | CBS_DROPDOWNLIST as u32, UNIT, [213, 199, 82, 88]);
        SendMessageW(unit, WM_SETFONT, skin.combo_font as usize, 0);
        SendMessageW(unit, CB_SETITEMHEIGHT, usize::MAX, 15);
        SetWindowSubclass(unit, Some(skin::field_proc), 1, 0);
        for name in ["секунд", "минут"] {
            SendMessageW(unit, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
        }
        SendMessageW(unit, CB_SETCURSEL, 0, 0);
        let start = button("СТАРТ", START, [154, 225, 68, 26]);
        let bg = button("Фон", BACKGROUND, [226, 225, 69, 26]);
        let clock = child(window, "STATIC", "", SS_OWNERDRAW, CLOCK, [50, 197, 350, 32]);
        let cancel = button("ОТМЕНА (Esc)", CANCEL, [165, 235, 120, 24]);
        for control in [start, bg, cancel] {
            SetWindowSubclass(control, Some(skin::button_proc), 1, 0);
        }
        Self { window, setup: [number, spin, unit, start, bg], number, unit, clock, cancel }
    }

    unsafe fn show_countdown(&self, running: bool) {
        if let Some(skin) = skin::Skin::get(self.window) {
            skin.compose(self.window, running);
        }
        for hwnd in self.setup {
            ShowWindow(hwnd, if running { SW_HIDE } else { SW_SHOW });
        }
        for hwnd in [self.clock, self.cancel] {
            ShowWindow(hwnd, if running { SW_SHOW } else { SW_HIDE });
        }
        if IsIconic(self.window) == 0 {
            SetFocus(if running { self.cancel } else { self.number });
        }
    }

    unsafe fn duration(&self) -> Option<Duration> {
        let mut text = [0; 32];
        let n = GetWindowTextW(self.number, text.as_mut_ptr(), text.len() as i32);
        let value: u64 = String::from_utf16_lossy(&text[..n as usize]).parse().ok()?;
        if !(1..=86400).contains(&value) {
            return None;
        }
        let minutes = SendMessageW(self.unit, CB_GETCURSEL, 0, 0) == 1;
        Some(Duration::from_secs(value * if minutes { 60 } else { 1 }))
    }

    unsafe fn display(&self, remaining: Duration) {
        let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
        let hours = secs / 3600;
        let min_sec = format!("{:02}:{:02}", secs / 60 % 60, secs % 60);
        let label = if hours > 0 { format!("{hours:02}:{min_sec}") } else { min_sec };
        SetWindowTextW(self.clock, wide(&label).as_ptr());
        InvalidateRect(self.clock, null(), 0);
    }
}

enum State {
    Ready,
    Countdown(Instant),
}

unsafe fn schedule_tick(window: HWND, remaining: Duration) -> bool {
    // The displayed value rounds up; its next change is at the next whole
    // second remaining. Round the wait up too, so it cannot fire early.
    let fraction = remaining.subsec_nanos();
    let delay = if fraction == 0 { 1000 } else { fraction.div_ceil(1_000_000) };
    SetTimer(window, TICK, delay, None) != 0
}

unsafe fn run() {
    let instance = GetModuleHandleW(null());
    let class = wide("MonitorOffWindow");
    let wc = WNDCLASSW {
        cbWndExtra: std::mem::size_of::<isize>() as i32,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hIcon: LoadIconW(instance, 1usize as _),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 {
        return;
    }
    let window = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_APPWINDOW, class.as_ptr(), wide("Monitor Off").as_ptr(),
        WS_POPUP | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
        (GetSystemMetrics(SM_CXSCREEN) - 450) / 2, (GetSystemMetrics(SM_CYSCREEN) - 270) / 2,
        450, 270, null_mut(), null_mut(), instance, null(),
    );
    if window.is_null() {
        return;
    }
    let mut background = background::Background::new(window);
    let skin = Box::new(skin::Skin::new(window));
    SetWindowLongPtrW(window, 0, &*skin as *const skin::Skin as isize);
    InitCommonControlsEx(&INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_UPDOWN_CLASS,
    });
    let ui = Ui::create(window, &skin);
    ui.show_countdown(false);
    ShowWindow(window, SW_SHOW);
    let mut state = State::Ready;
    let mut msg: MSG = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        let escape = msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE as usize;
        if escape || (msg.hwnd == window && msg.message == ACTION && msg.wParam == CANCEL) {
            if matches!(state, State::Countdown(_)) {
                KillTimer(window, TICK);
                state = State::Ready;
                ui.show_countdown(false);
            }
        } else if msg.hwnd == window && msg.message == ACTION {
            match msg.wParam {
                CLOSE => { DestroyWindow(window); }
                MINIMIZE => { ShowWindow(window, SW_MINIMIZE); }
                START if matches!(state, State::Ready) => {
                    if let Some(duration) = ui.duration() {
                        let deadline = Instant::now() + duration;
                        if schedule_tick(window, duration) {
                            state = State::Countdown(deadline);
                            ui.display(duration);
                            ui.show_countdown(true);
                        }
                    } else {
                        MessageBoxW(window, wide("Введите число от 1 до 86400.").as_ptr(), wide("Monitor Off").as_ptr(), MB_OK);
                    }
                }
                BACKGROUND if matches!(state, State::Ready) => {
                    background.choose(window);
                    skin.compose(window, false);
                    for child in ui.setup {
                        InvalidateRect(child, null(), 0);
                    }
                }
                _ => {}
            }
        } else if msg.hwnd == window && msg.message == WM_TIMER && msg.wParam == TICK {
            KillTimer(window, TICK);
            if let State::Countdown(deadline) = state {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2);
                    DestroyWindow(window);
                } else if schedule_tick(window, remaining) {
                    ui.display(remaining);
                } else {
                    state = State::Ready;
                    ui.show_countdown(false);
                }
            }
        } else if IsDialogMessageW(window, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn main() {
    // All window handles and GDI+ resources live on this UI thread.
    unsafe { run() }
}
