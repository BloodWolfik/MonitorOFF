use crate::wide;
use std::ffi::{c_void, OsString};
use std::fs;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// Use the image decoders included with Windows instead of shipping codecs.
type GdiObject = *mut c_void;

#[repr(C)]
struct StartupInput {
    version: u32,
    callback: *const c_void,
    suppress_thread: i32,
    suppress_codecs: i32,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const StartupInput, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipLoadImageFromFile(name: *const u16, image: *mut GdiObject) -> i32;
    fn GdipDisposeImage(image: GdiObject) -> i32;
    fn GdipCreateFromHDC(dc: HDC, graphics: *mut GdiObject) -> i32;
    fn GdipSetInterpolationMode(graphics: GdiObject, mode: i32) -> i32;
    fn GdipDrawImageRectI(graphics: GdiObject, image: GdiObject, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipDeleteGraphics(graphics: GdiObject) -> i32;
}

pub struct Background {
    token: usize,
    image: GdiObject,
    config: Option<PathBuf>,
}

impl Background {
    unsafe fn start_decoder(&mut self) -> bool {
        if self.token != 0 {
            return true;
        }
        let input = StartupInput { version: 1, callback: null(), suppress_thread: 0, suppress_codecs: 0 };
        let mut token = 0;
        if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
            return false;
        }
        self.token = token;
        true
    }

    pub unsafe fn new(window: HWND) -> Self {
        let config = std::env::var_os("LOCALAPPDATA")
            .map(|dir| PathBuf::from(dir).join("Monitor Off").join("background.txt"));
        let saved = config.as_ref().and_then(|path| fs::read_to_string(path).ok())
            .or_else(|| fs::read_to_string(r"C:\Temp\bg_config.txt").ok());
        let mut owner = Self { token: 0, image: null_mut(), config };
        if let Some(path) = saved {
            owner.load(window, Path::new(path.trim_start_matches('\u{feff}').trim_end()));
        }
        owner
    }

    unsafe fn load(&mut self, window: HWND, path: &Path) -> bool {
        if !self.start_decoder() {
            return false;
        }
        let name: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut image = null_mut();
        if GdipLoadImageFromFile(name.as_ptr(), &mut image) != 0 {
            return false;
        }
        SetWindowLongPtrW(window, GWLP_USERDATA, image as isize);
        if !self.image.is_null() {
            GdipDisposeImage(self.image);
        }
        self.image = image;
        InvalidateRect(window, null(), 0);
        true
    }

    pub unsafe fn choose(&mut self, window: HWND) {
        let mut name = vec![0u16; 32768];
        let filter = wide("Изображения\0*.png;*.jpg;*.jpeg;*.bmp\0");
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: window,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: name.as_mut_ptr(),
            nMaxFile: name.len() as u32,
            Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
            ..zeroed()
        };
        if GetOpenFileNameW(&mut dialog) == 0 {
            return;
        }
        let end = name.iter().position(|&ch| ch == 0).unwrap_or(name.len());
        let path = PathBuf::from(OsString::from_wide(&name[..end]));
        if !self.load(window, &path) {
            MessageBoxW(window, wide("Не удалось открыть изображение.").as_ptr(), wide("Monitor Off").as_ptr(), MB_OK);
            return;
        }
        if let Some(file) = &self.config {
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent).and_then(|_| fs::write(file, path.to_string_lossy().as_bytes()));
            }
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        unsafe {
            if !self.image.is_null() {
                GdipDisposeImage(self.image);
            }
            if self.token != 0 {
                GdiplusShutdown(self.token);
            }
        }
    }
}

pub unsafe fn draw(window: HWND, dc: HDC) {
    let rect = RECT { left: 0, top: 0, right: 450, bottom: 270 };
    let brush = CreateSolidBrush(0x1e1919);
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
    let image = GetWindowLongPtrW(window, GWLP_USERDATA) as GdiObject;
    let mut graphics = null_mut();
    if !image.is_null() && GdipCreateFromHDC(dc, &mut graphics) == 0 {
        GdipSetInterpolationMode(graphics, 7); // HighQualityBicubic, as in the original
        GdipDrawImageRectI(graphics, image, -1, -1, 452, 272);
        GdipDeleteGraphics(graphics);
    }
}
