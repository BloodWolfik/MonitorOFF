use crate::{background, wide, BACKGROUND, CANCEL, CLOCK, START, UNIT};
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED, WM_MOUSELEAVE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE};
use windows_sys::Win32::UI::Shell::DefSubclassProc;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// Windows decodes PNG-backed icon resources directly. The layers carry only the
// original WinForms decoration; input and hit testing use real window handles.
unsafe fn layer(png: &'static [u8], width: i32, height: i32) -> HICON {
    CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x30000, width, height, 0)
}

unsafe fn font(height: i32, weight: u32) -> HFONT {
    CreateFontW(height, 0, 0, 0, weight as i32, 0, 0, 0, DEFAULT_CHARSET as u32,
        0, 0, DEFAULT_QUALITY as u32, 0, wide("Segoe UI").as_ptr())
}

pub struct Skin {
    canvas: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    setup: HICON,
    timer: HICON,
    setup_default: HICON,
    timer_default: HICON,
    minutes: HICON,
    pub edit_font: HFONT,
    pub combo_font: HFONT,
    pub field_brush: HBRUSH,
    clock_font: HFONT,
    button_font: HFONT,
    cancel_font: HFONT,
}

impl Skin {
    pub unsafe fn new(window: HWND) -> Self {
        let screen = GetDC(window);
        let canvas = CreateCompatibleDC(screen);
        // The extra 32 rows hold the eleven original clock glyphs.
        let bitmap = CreateCompatibleBitmap(screen, 450, 302);
        ReleaseDC(window, screen);
        let previous = SelectObject(canvas, bitmap);
        let digits = layer(include_bytes!("../assets/digits.png"), 167, 32);
        DrawIconEx(canvas, 0, 270, digits, 167, 32, 0, null_mut(), DI_NORMAL);
        DestroyIcon(digits);
        Self {
            canvas, bitmap, previous,
            setup: layer(include_bytes!("../assets/setup.png"), 450, 270),
            timer: layer(include_bytes!("../assets/countdown.png"), 450, 270),
            setup_default: layer(include_bytes!("../assets/setup-default.png"), 450, 270),
            timer_default: layer(include_bytes!("../assets/countdown-default.png"), 450, 270),
            minutes: layer(include_bytes!("../assets/minutes.png"), 82, 21),
            edit_font: font(-11, FW_NORMAL),
            combo_font: font(-11, FW_NORMAL),
            clock_font: font(-27, FW_BOLD),
            button_font: font(-11, FW_BOLD),
            cancel_font: font(-10, FW_BOLD),
            field_brush: CreateSolidBrush(0x372d2d),
        }
    }

    pub unsafe fn get(window: HWND) -> Option<&'static Self> {
        // The boxed Skin outlives the window; slot zero is reserved by WNDCLASS.
        (GetWindowLongPtrW(window, 0) as *const Self).as_ref()
    }

    pub unsafe fn compose(&self, window: HWND, running: bool) {
        let overlay = match (GetWindowLongPtrW(window, GWLP_USERDATA) != 0, running) {
            (false, false) => self.setup_default,
            (false, true) => self.timer_default,
            (true, running) => {
                background::draw(window, self.canvas);
                if running { self.timer } else { self.setup }
            }
        };
        DrawIconEx(self.canvas, 0, 0, overlay, 450, 270, 0, null_mut(), DI_NORMAL);
        InvalidateRect(window, null(), 0);
    }

    pub unsafe fn paint(&self, window: HWND) {
        let mut paint = zeroed();
        let dc = BeginPaint(window, &mut paint);
        let rect = paint.rcPaint;
        BitBlt(dc, rect.left, rect.top, rect.right-rect.left, rect.bottom-rect.top,
            self.canvas, rect.left, rect.top, SRCCOPY);
        EndPaint(window, &paint);
    }

    unsafe fn control(&self, window: HWND, child: HWND, dc: HDC) {
        let mut origin = POINT { x: 0, y: 0 };
        MapWindowPoints(child, window, &mut origin, 1);
        let mut rect = zeroed();
        GetClientRect(child, &mut rect);
        BitBlt(dc, 0, 0, rect.right, rect.bottom, self.canvas, origin.x, origin.y, SRCCOPY);
        if GetDlgCtrlID(child) == UNIT as i32 && SendMessageW(child, CB_GETCURSEL, 0, 0) == 1 {
            DrawIconEx(dc, 0, 0, self.minutes, 82, 21, 0, null_mut(), DI_NORMAL);
        }
    }

    pub unsafe fn draw_item(&self, window: HWND, item: &DRAWITEMSTRUCT) {
        self.control(window, item.hwndItem, item.hDC);
        if item.CtlID as usize == CLOCK {
            let mut text = [0; 32];
            let len = GetWindowTextW(item.hwndItem, text.as_mut_ptr(), 32);
            if GetWindowLongPtrW(window, GWLP_USERDATA) == 0 {
                let mut x = if len >= 8 { 118 - (len - 8) * 8 } else { 138 };
                for &ch in &text[..len as usize] {
                    let (source, width) = if ch == b':' as u16 {
                        (160, 7)
                    } else {
                        (16 * (ch as i32 - b'0' as i32), 16)
                    };
                    BitBlt(item.hDC, x, 0, width, 32, self.canvas, source, 270, SRCCOPY);
                    x += width;
                }
                return;
            }
            let old = SelectObject(item.hDC, self.clock_font);
            SetBkMode(item.hDC, TRANSPARENT as i32);
            SetTextColor(item.hDC, 0x5050ff);
            let mut rect = item.rcItem;
            OffsetRect(&mut rect, -1, 2);
            DrawTextW(item.hDC, text.as_ptr(), len, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(item.hDC, old);
            return;
        }
        let id = item.CtlID as usize;
        if matches!(id, START | BACKGROUND | CANCEL) {
            let pressed = item.itemState & ODS_SELECTED != 0;
            let mut cursor = zeroed();
            if !pressed && (GetCursorPos(&mut cursor) == 0 || WindowFromPoint(cursor) != item.hwndItem) {
                return;
            }
            let (fill, ink, font) = match id {
                START => (if pressed { 0x8883cd } else { 0x4236e4 }, 0xffffff, self.button_font),
                BACKGROUND => (if pressed { 0x958686 } else { 0x4e4242 }, 0xe6dcdc, self.combo_font),
                _ => (if pressed { 0x917575 } else { 0x302424 }, 0xffffff, self.cancel_font),
            };
            let brush = CreateSolidBrush(fill);
            FillRect(item.hDC, &item.rcItem, brush);
            DeleteObject(brush);
            let old = SelectObject(item.hDC, font);
            SetBkMode(item.hDC, OPAQUE as i32);
            SetBkColor(item.hDC, fill);
            SetTextColor(item.hDC, ink);
            let mut text = [0; 32];
            let n = GetWindowTextW(item.hwndItem, text.as_mut_ptr(), 32);
            let mut rect = item.rcItem;
            DrawTextW(item.hDC, text.as_ptr(), n, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(item.hDC, old);
        }
    }

}

impl Drop for Skin {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.canvas, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.canvas);
            for object in [self.edit_font, self.combo_font, self.clock_font, self.button_font, self.cancel_font, self.field_brush] {
                DeleteObject(object);
            }
            for icon in [self.setup, self.timer, self.setup_default, self.timer_default, self.minutes] {
                DestroyIcon(icon);
            }
        }
    }
}

pub unsafe extern "system" fn button_proc(child: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        let mut tracking = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE,
            hwndTrack: child, dwHoverTime: 0,
        };
        TrackMouseEvent(&mut tracking);
        InvalidateRect(child, null(), 0);
    } else if msg == WM_MOUSELEAVE {
        InvalidateRect(child, null(), 0);
    }
    DefSubclassProc(child, msg, w, l)
}

pub unsafe extern "system" fn field_proc(child: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_PAINT {
        let window = GetParent(child);
        if let Some(skin) = Skin::get(window) {
            let mut paint = zeroed();
            let dc = BeginPaint(child, &mut paint);
            skin.control(window, child, dc);
            EndPaint(child, &paint);
            return 0;
        }
    }
    DefSubclassProc(child, msg, w, l)
}
