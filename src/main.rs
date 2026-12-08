#![windows_subsystem = "windows"]

use std::ffi::OsStr;
use std::fs;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect, GetStockObject, GetSysColor,
    InvalidateRect, SelectObject, SetBkColor, SetBkMode, SetTextColor, StretchBlt, TextOutW,
    HBITMAP, HDC, HFONT, HGDIOBJ, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    WC_COMBOBOXW, WC_EDITW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows_sys::Win32::UI::Shell::{GetOpenFileNameW, OPENFILENAMEW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetSystemMetrics, GetWindowTextW, LoadImageW, MessageBoxW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetTimer, SetWindowTextW, ShowWindow, TranslateMessage,
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, CS_HREDRAW, CS_VREDRAW,
    ES_AUTOHSCROLL, ES_NUMBER, HMENU, HWND_BROADCAST, IDOK, IMAGE_BITMAP, LR_LOADFROMFILE,
    MB_ICONERROR, MB_OK, MSG, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, SC_MONITORPOWER, SM_CXSCREEN,
    SM_CYSCREEN, SW_HIDE, SW_MINIMIZE, SW_SHOW, VK_ESCAPE, WM_COMMAND, WM_CREATE, WM_DESTROY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_NCLBUTTONDOWN, WM_PAINT, WM_SYSCOMMAND, WM_TIMER, WNDCLASSEXW,
    WS_CHILD, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};

const WIN_W: i32 = 450;
const WIN_H: i32 = 270;

const HTCAPTION: usize = 2;
const MONITOR_ON: isize = -1;
const MONITOR_OFF: isize = 2;

const TIMER_ID: usize = 1;

// ID контролов
const ID_EDIT_TIME: isize = 101;
const ID_COMBO_UNIT: isize = 102;
const ID_BTN_START: isize = 103;
const ID_BTN_BG: isize = 104;
const ID_BTN_CANCEL: isize = 105;
const ID_BTN_MIN: isize = 106;
const ID_BTN_CLOSE: isize = 107;

const CONFIG_DIR: &str = r"C:\Temp";
const CONFIG_FILE: &str = r"C:\Temp\bg_config.txt";

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide_buf(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as COLORREF) | ((g as COLORREF) << 8) | ((b as COLORREF) << 16)
}

unsafe fn set_monitor_power(turn_off: bool) {
    let state = if turn_off { MONITOR_OFF } else { MONITOR_ON };
    SendMessageW(
        HWND_BROADCAST,
        WM_SYSCOMMAND,
        SC_MONITORPOWER as WPARAM,
        state as LPARAM,
    );
}

unsafe fn get_cursor_pos() -> (i32, i32) {
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    (pt.x, pt.y)
}

struct AppState {
    bg_bmp: HBITMAP,
    bg_w: i32,
    bg_h: i32,

    running: bool,
    deadline: Option<Instant>,
    remaining_secs: u64,

    font_ui: HFONT,
    font_bold: HFONT,
    font_timer: HFONT,

    brush_bg: windows_sys::Win32::Graphics::Gdi::HBRUSH,
    brush_panel: windows_sys::Win32::Graphics::Gdi::HBRUSH,
    brush_accent: windows_sys::Win32::Graphics::Gdi::HBRUSH,
    brush_btn: windows_sys::Win32::Graphics::Gdi::HBRUSH,

    hwnd_edit: HWND,
    hwnd_combo: HWND,
    hwnd_btn_start: HWND,
    hwnd_btn_bg: HWND,
    hwnd_btn_cancel: HWND,
    hwnd_btn_min: HWND,
    hwnd_btn_close: HWND,
}

impl AppState {
    unsafe fn new() -> Self {
        let font_ui = CreateFontW(
            -14,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            to_wide("Segoe UI").as_ptr(),
        );
        let font_bold = CreateFontW(
            -15,
            0,
            0,
            0,
            700,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            to_wide("Segoe UI").as_ptr(),
        );
        let font_timer = CreateFontW(
            -32,
            0,
            0,
            0,
            700,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            to_wide("Segoe UI").as_ptr(),
        );

        Self {
            bg_bmp: null_mut(),
            bg_w: 0,
            bg_h: 0,
            running: false,
            deadline: None,
            remaining_secs: 0,
            font_ui,
            font_bold,
            font_timer,
            brush_bg: CreateSolidBrush(rgb(25, 25, 30)),
            brush_panel: CreateSolidBrush(rgb(35, 35, 42)),
            brush_accent: CreateSolidBrush(rgb(190, 45, 55)),
            brush_btn: CreateSolidBrush(rgb(55, 55, 65)),
            hwnd_edit: null_mut(),
            hwnd_combo: null_mut(),
            hwnd_btn_start: null_mut(),
            hwnd_btn_bg: null_mut(),
            hwnd_btn_cancel: null_mut(),
            hwnd_btn_min: null_mut(),
            hwnd_btn_close: null_mut(),
        }
    }

    unsafe fn clear_bg(&mut self) {
        if !self.bg_bmp.is_null() {
            DeleteObject(self.bg_bmp as HGDIOBJ);
            self.bg_bmp = null_mut();
            self.bg_w = 0;
            self.bg_h = 0;
        }
    }

    unsafe fn load_bmp(&mut self, path: &str) -> bool {
        let wide = to_wide(path);
        let handle = LoadImageW(
            null_mut(),
            wide.as_ptr(),
            IMAGE_BITMAP,
            0,
            0,
            LR_LOADFROMFILE,
        );
        if handle.is_null() {
            return false;
        }

        // Узнаём размеры bitmap через временный DC
        let hdc_screen = windows_sys::Win32::Graphics::Gdi::GetDC(null_mut());
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let old = SelectObject(hdc_mem, handle);

        let mut bm: windows_sys::Win32::Graphics::Gdi::BITMAP = zeroed();
        let ok = windows_sys::Win32::Graphics::Gdi::GetObjectW(
            handle,
            size_of::<windows_sys::Win32::Graphics::Gdi::BITMAP>() as i32,
            &mut bm as *mut _ as *mut _,
        ) != 0;

        SelectObject(hdc_mem, old);
        DeleteDC(hdc_mem);
        windows_sys::Win32::Graphics::Gdi::ReleaseDC(null_mut(), hdc_screen);

        if !ok || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            DeleteObject(handle);
            return false;
        }

        self.clear_bg();
        self.bg_bmp = handle as HBITMAP;
        self.bg_w = bm.bmWidth;
        self.bg_h = bm.bmHeight;
        true
    }

    unsafe fn update_visibility(&self) {
        let show_settings = if self.running { SW_HIDE } else { SW_SHOW };
        let show_timer = if self.running { SW_SHOW } else { SW_HIDE };

        ShowWindow(self.hwnd_edit, show_settings);
        ShowWindow(self.hwnd_combo, show_settings);
        ShowWindow(self.hwnd_btn_start, show_settings);
        ShowWindow(self.hwnd_btn_bg, show_settings);
        ShowWindow(self.hwnd_btn_cancel, show_timer);
    }
}

unsafe fn draw_text_centered(hdc: HDC, text: &str, rect: &mut RECT, color: COLORREF, font: HFONT) {
    let old_font = SelectObject(hdc, font as HGDIOBJ);
    let old_color = SetTextColor(hdc, color);
    let old_mode = SetBkMode(hdc, TRANSPARENT as i32);

    let wide = to_wide(text);
    // Длина без завершающего 0
    let len = wide.len().saturating_sub(1) as i32;
    windows_sys::Win32::Graphics::Gdi::DrawTextW(
        hdc,
        wide.as_ptr(),
        len,
        rect,
        windows_sys::Win32::Graphics::Gdi::DT_CENTER
            | windows_sys::Win32::Graphics::Gdi::DT_VCENTER
            | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE,
    );

    SetBkMode(hdc, old_mode);
    SetTextColor(hdc, old_color);
    SelectObject(hdc, old_font);
}

unsafe fn draw_text_left(hdc: HDC, text: &str, x: i32, y: i32, color: COLORREF, font: HFONT) {
    let old_font = SelectObject(hdc, font as HGDIOBJ);
    let old_color = SetTextColor(hdc, color);
    let old_mode = SetBkMode(hdc, TRANSPARENT as i32);

    let wide = to_wide(text);
    let len = wide.len().saturating_sub(1) as i32;
    TextOutW(hdc, x, y, wide.as_ptr(), len);

    SetBkMode(hdc, old_mode);
    SetTextColor(hdc, old_color);
    SelectObject(hdc, old_font);
}

unsafe fn pick_bmp_file(hwnd: HWND) -> Option<String> {
    let mut file_buf = vec![0u16; 260];
    let mut filter = to_wide("Bitmap Images (*.bmp)\0*.bmp\0All Files (*.*)\0*.*\0");
    let mut title = to_wide("Выберите фоновое изображение (.bmp)");

    let mut ofn: OPENFILENAMEW = zeroed();
    ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_mut_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrTitle = title.as_mut_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;

    if GetOpenFileNameW(&mut ofn) != 0 {
        let path = from_wide_buf(&file_buf);
        if !path.is_empty() {
            return Some(path);
        }
    }
    None
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let state = Box::new(AppState::new());
            let state_ptr = Box::into_raw(state);
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                state_ptr as isize,
            );

            let st = &mut *state_ptr;
            let hinst = GetModuleHandleW(null()) as windows_sys::Win32::Foundation::HINSTANCE;

            // Кнопки заголовка
            st.hwnd_btn_min = CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide("—").as_ptr(),
                WS_CHILD | WS_VISIBLE,
                WIN_W - 70,
                0,
                35,
                32,
                hwnd,
                ID_BTN_MIN as HMENU,
                hinst,
                null(),
            );
            st.hwnd_btn_close = CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide("✕").as_ptr(),
                WS_CHILD | WS_VISIBLE,
                WIN_W - 35,
                0,
                35,
                32,
                hwnd,
                ID_BTN_CLOSE as HMENU,
                hinst,
                null(),
            );

            // Поле ввода времени
            st.hwnd_edit = CreateWindowExW(
                0,
                WC_EDITW,
                to_wide("60").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_NUMBER | ES_AUTOHSCROLL,
                132,
                167,
                60,
                22,
                hwnd,
                ID_EDIT_TIME as HMENU,
                hinst,
                null(),
            );
            SendMessageW(
                st.hwnd_edit,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                st.font_ui as WPARAM,
                1,
            );

            // Выпадающий список единиц измерения
            st.hwnd_combo = CreateWindowExW(
                0,
                WC_COMBOBOXW,
                null(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | CBS_DROPDOWNLIST as u32,
                196,
                167,
                88,
                100,
                hwnd,
                ID_COMBO_UNIT as HMENU,
                hinst,
                null(),
            );
            SendMessageW(
                st.hwnd_combo,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                st.font_ui as WPARAM,
                1,
            );
            SendMessageW(
                st.hwnd_combo,
                CB_ADDSTRING,
                0,
                to_wide("секунд").as_ptr() as LPARAM,
            );
            SendMessageW(
                st.hwnd_combo,
                CB_ADDSTRING,
                0,
                to_wide("минут").as_ptr() as LPARAM,
            );
            SendMessageW(st.hwnd_combo, CB_SETCURSEL, 0, 0);

            // Кнопка СТАРТ
            st.hwnd_btn_start = CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide("СТАРТ").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                132,
                194,
                74,
                26,
                hwnd,
                ID_BTN_START as HMENU,
                hinst,
                null(),
            );
            SendMessageW(
                st.hwnd_btn_start,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                st.font_bold as WPARAM,
                1,
            );

            // Кнопка Фон
            st.hwnd_btn_bg = CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide("Фон").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                210,
                194,
                74,
                26,
                hwnd,
                ID_BTN_BG as HMENU,
                hinst,
                null(),
            );
            SendMessageW(
                st.hwnd_btn_bg,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                st.font_ui as WPARAM,
                1,
            );

            // Кнопка ОТМЕНА (Esc)
            st.hwnd_btn_cancel = CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide("ОТМЕНА (Esc)").as_ptr(),
                WS_CHILD | WS_TABSTOP,
                165,
                205,
                120,
                24,
                hwnd,
                ID_BTN_CANCEL as HMENU,
                hinst,
                null(),
            );
            SendMessageW(
                st.hwnd_btn_cancel,
                windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                st.font_bold as WPARAM,
                1,
            );

            // Загрузка сохранённого пути фона
            if let Ok(saved) = fs::read_to_string(CONFIG_FILE) {
                let p = saved.trim();
                if !p.is_empty() {
                    st.load_bmp(p);
                }
            }

            st.update_visibility();
            0
        }

        WM_LBUTTONDOWN => {
            let y = ((lparam as u32) >> 16) as i16 as i32;
            if y <= 32 {
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
            }
            0
        }

        WM_KEYDOWN => {
            if wparam == VK_ESCAPE as WPARAM {
                let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                ) as *mut AppState;
                if !ptr.is_null() {
                    let st = &mut *ptr;
                    if st.running {
                        st.running = false;
                        st.deadline = None;
                        windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, TIMER_ID);
                        st.update_visibility();
                        InvalidateRect(hwnd, null(), 1);
                    }
                }
            }
            0
        }

        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as isize;
            let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            ) as *mut AppState;
            if ptr.is_null() {
                return 0;
            }
            let st = &mut *ptr;

            match id {
                ID_BTN_MIN => {
                    ShowWindow(hwnd, SW_MINIMIZE);
                }
                ID_BTN_CLOSE => {
                    DestroyWindow(hwnd);
                }
                ID_BTN_BG => {
                    if let Some(path) = pick_bmp_file(hwnd) {
                        if st.load_bmp(&path) {
                            let _ = fs::create_dir_all(CONFIG_DIR);
                            let _ = fs::write(CONFIG_FILE, &path);
                            InvalidateRect(hwnd, null(), 1);
                        } else {
                            MessageBoxW(
                                hwnd,
                                to_wide("Не удалось загрузить .bmp файл.").as_ptr(),
                                to_wide("Monitor Off").as_ptr(),
                                MB_OK | MB_ICONERROR,
                            );
                        }
                    }
                }
                ID_BTN_START => {
                    let mut buf = [0u16; 16];
                    GetWindowTextW(st.hwnd_edit, buf.as_mut_ptr(), buf.len() as i32);
                    let val: u64 = from_wide_buf(&buf).trim().parse().unwrap_or(0);
                    let unit_idx = SendMessageW(st.hwnd_combo, CB_GETCURSEL, 0, 0);
                    let mult = if unit_idx == 1 { 60 } else { 1 };
                    let total_secs = val.saturating_mul(mult).clamp(1, 86400 * 60);

                    st.running = true;
                    st.remaining_secs = total_secs;
                    st.deadline = Some(Instant::now() + Duration::from_secs(total_secs));
                    st.update_visibility();
                    SetTimer(hwnd, TIMER_ID, 200, None);
                    InvalidateRect(hwnd, null(), 1);
                }
                ID_BTN_CANCEL => {
                    st.running = false;
                    st.deadline = None;
                    windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, TIMER_ID);
                    st.update_visibility();
                    InvalidateRect(hwnd, null(), 1);
                }
                _ => {}
            }
            0
        }

        WM_TIMER => {
            if wparam == TIMER_ID {
                let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                ) as *mut AppState;
                if ptr.is_null() {
                    return 0;
                }
                let st = &mut *ptr;

                if let Some(target) = st.deadline {
                    let now = Instant::now();
                    if now >= target {
                        st.running = false;
                        st.deadline = None;
                        windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, TIMER_ID);
                        ShowWindow(hwnd, SW_HIDE);

                        thread::spawn(move || {
                            set_monitor_power(true);
                            let start_pos = get_cursor_pos();
                            loop {
                                thread::sleep(Duration::from_millis(200));
                                if get_cursor_pos() != start_pos {
                                    break;
                                }
                            }
                            set_monitor_power(false);
                            PostQuitMessage(0);
                        });
                    } else {
                        let new_rem = target.saturating_duration_since(now).as_secs();
                        if new_rem != st.remaining_secs {
                            st.remaining_secs = new_rem;
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                }
            }
            0
        }

        WM_PAINT => {
            let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            ) as *mut AppState;
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);

            let mut client: RECT = zeroed();
            GetClientRect(hwnd, &mut client);
            let w = client.right - client.left;
            let h = client.bottom - client.top;

            // Двойная буферизация через memory DC
            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(mem_dc, mem_bmp as HGDIOBJ);

            if !ptr.is_null() {
                let st = &*ptr;

                if !st.bg_bmp.is_null() && st.bg_w > 0 && st.bg_h > 0 {
                    let src_dc = CreateCompatibleDC(hdc);
                    let old_src = SelectObject(src_dc, st.bg_bmp as HGDIOBJ);
                    StretchBlt(
                        mem_dc,
                        0,
                        0,
                        w,
                        h,
                        src_dc,
                        0,
                        0,
                        st.bg_w,
                        st.bg_h,
                        SRCCOPY,
                    );
                    SelectObject(src_dc, old_src);
                    DeleteDC(src_dc);
                } else {
                    FillRect(mem_dc, &client, st.brush_bg);
                }

                // Тонкая рамка окна
                let pen = CreatePen(PS_SOLID, 1, rgb(0, 0, 0));
                let old_pen = SelectObject(mem_dc, pen as HGDIOBJ);
                let old_brush = SelectObject(mem_dc, GetStockObject(5)); // NULL_BRUSH
                windows_sys::Win32::Graphics::Gdi::Rectangle(mem_dc, 0, 0, w, h);
                SelectObject(mem_dc, old_brush);
                SelectObject(mem_dc, old_pen);
                DeleteObject(pen as HGDIOBJ);

                // Заголовок
                draw_text_left(mem_dc, "Monitor Off", 12, 8, rgb(255, 255, 255), st.font_bold);

                if !st.running {
                    let mut panel_rect = RECT {
                        left: 122,
                        top: 138,
                        right: 328,
                        bottom: 230,
                    };
                    FillRect(mem_dc, &panel_rect, st.brush_panel);

                    let mut title_rect = RECT {
                        left: 122,
                        top: 142,
                        right: 328,
                        bottom: 164,
                    };
                    draw_text_centered(
                        mem_dc,
                        "Укажите время выключения",
                        &mut title_rect,
                        rgb(255, 255, 255),
                        st.font_bold,
                    );
                } else {
                    let mut lbl_rect = RECT {
                        left: 50,
                        top: 145,
                        right: 400,
                        bottom: 165,
                    };
                    draw_text_centered(
                        mem_dc,
                        "Выключение монитора через:",
                        &mut lbl_rect,
                        rgb(255, 255, 255),
                        st.font_bold,
                    );

                    let rem = st.remaining_secs;
                    let hours = rem / 3600;
                    let mins = (rem % 3600) / 60;
                    let secs = rem % 60;
                    let time_str = if hours > 0 {
                        format!("{hours:02}:{mins:02}:{secs:02}")
                    } else {
                        format!("{mins:02}:{secs:02}")
                    };

                    let mut val_rect = RECT {
                        left: 50,
                        top: 166,
                        right: 400,
                        bottom: 202,
                    };
                    draw_text_centered(
                        mem_dc,
                        &time_str,
                        &mut val_rect,
                        rgb(255, 80, 80),
                        st.font_timer,
                    );
                }
            }

            BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(mem_bmp as HGDIOBJ);
            DeleteDC(mem_dc);

            EndPaint(hwnd, &ps);
            0
        }

        WM_DESTROY => {
            let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            ) as *mut AppState;
            if !ptr.is_null() {
                let mut st = Box::from_raw(ptr);
                st.clear_bg();
                DeleteObject(st.font_ui as HGDIOBJ);
                DeleteObject(st.font_bold as HGDIOBJ);
                DeleteObject(st.font_timer as HGDIOBJ);
                DeleteObject(st.brush_bg as HGDIOBJ);
                DeleteObject(st.brush_panel as HGDIOBJ);
                DeleteObject(st.brush_accent as HGDIOBJ);
                DeleteObject(st.brush_btn as HGDIOBJ);
            }
            PostQuitMessage(0);
            0
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        let hinst = GetModuleHandleW(null()) as windows_sys::Win32::Foundation::HINSTANCE;
        let class_name = to_wide("MonitorOffGdiWindow");

        let icon = LoadImageW(
            hinst,
            1 as *const u16,
            windows_sys::Win32::UI::WindowsAndMessaging::IMAGE_ICON,
            0,
            0,
            0,
        );

        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinst;
        wc.hIcon = icon;
        wc.hIconSm = icon;
        wc.hCursor = windows_sys::Win32::UI::WindowsAndMessaging::LoadCursorW(
            null_mut(),
            windows_sys::Win32::UI::WindowsAndMessaging::IDC_ARROW,
        );
        wc.hbrBackground = GetSysColor(5) as windows_sys::Win32::Graphics::Gdi::HBRUSH;
        wc.lpszClassName = class_name.as_ptr();

        RegisterClassExW(&wc);

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let x = (screen_w - WIN_W) / 2;
        let y = (screen_h - WIN_H) / 2;

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            class_name.as_ptr(),
            to_wide("Monitor Off").as_ptr(),
            WS_POPUP | WS_VISIBLE,
            x,
            y,
            WIN_W,
            WIN_H,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );

        if hwnd.is_null() {
            return;
        }

        ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowTextW(hwnd, to_wide("Monitor Off").as_ptr());

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = IDOK;
    }
}
