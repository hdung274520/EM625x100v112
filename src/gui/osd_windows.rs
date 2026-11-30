//! A click-through DPI box in the bottom-right corner of the primary screen.

use std::cell::RefCell;
use std::ptr;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use nplayaim::palette::Palette;
use nplayaim::protocol::Rgb;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    DrawTextW, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, HWND_TOPMOST,
    LWA_ALPHA, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SPI_GETWORKAREA, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, SystemParametersInfoW, WM_PAINT,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

use super::platform::wide;

/// Text to show and the colors to show it in.
pub type Message = (String, Palette);

const VISIBLE: Duration = Duration::from_millis(2500);
const CLASS: &str = "NplayAimOsd";

thread_local! {
    /// What the window procedure paints.
    static CONTENT: RefCell<Message> = RefCell::default();
}

/// Shows each received text for a moment. `fallback` is used where no window can be created.
pub fn run(messages: Receiver<Message>, fallback: impl Fn(&str)) {
    let class = wide(CLASS);
    // SAFETY: `class` outlives the registration call, which copies it.
    unsafe {
        let definition = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(ptr::null()),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&definition);
    }
    while let Ok(message) = messages.recv() {
        if !show(message.clone(), &messages) {
            fallback(&message.0);
        }
    }
}

/// Keeps the box up, redrawing for new texts, until none arrives for a while.
fn show(first: Message, messages: &Receiver<Message>) -> bool {
    let class = wide(CLASS);
    // SAFETY: all pointers passed below point to live locals or are null where the API allows it;
    // the window is created, used and destroyed on this thread.
    unsafe {
        let scale = |v: i32| v * GetDpiForSystem() as i32 / 96;
        let (width, height) = (scale(210), scale(70));
        let mut area: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            area.right - width - scale(24),
            area.bottom - height - scale(24),
            width,
            height,
            ptr::null_mut(),
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        );
        if window.is_null() {
            return false;
        }
        SetLayeredWindowAttributes(window, 0, 245, LWA_ALPHA);
        let mut next = Some(first);
        let mut until = Instant::now();
        loop {
            if let Some(message) = next.take() {
                CONTENT.set(message);
                let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
                let (x, y) = (
                    area.right - width - scale(24),
                    area.bottom - height - scale(24),
                );
                SetWindowPos(window, HWND_TOPMOST, x, y, width, height, flags);
                InvalidateRect(window, ptr::null(), 1);
                UpdateWindow(window);
                until = Instant::now() + VISIBLE;
            }
            // A window's thread must keep taking its messages.
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
            match messages.recv_timeout(Duration::from_millis(50)) {
                Ok(message) => next = Some(message),
                Err(RecvTimeoutError::Timeout) if Instant::now() < until => {}
                Err(_) => break,
            }
        }
        DestroyWindow(window);
    }
    true
}

/// 0x00BBGGRR
fn colorref([r, g, b]: Rgb) -> u32 {
    u32::from_le_bytes([r, g, b, 0])
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message != WM_PAINT {
        // SAFETY: forwards exactly what the system passed in.
        return unsafe { DefWindowProcW(window, message, w, l) };
    }
    CONTENT.with_borrow(|(text, colors)| {
        // SAFETY: standard paint sequence; every GDI object created here is deleted here, after
        // the previous one has been selected back.
        unsafe {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(window, &mut paint);
            let mut area: RECT = std::mem::zeroed();
            GetClientRect(window, &mut area);
            let fill = |rect: &RECT, color| {
                let brush = CreateSolidBrush(colorref(color));
                FillRect(dc, rect, brush);
                DeleteObject(brush);
            };
            fill(&area, colors.card);
            let stripe = RECT {
                right: area.bottom / 12,
                ..area
            };
            fill(&stripe, colors.accent);
            let face = wide("Segoe UI");
            let font = CreateFontW(
                -area.bottom * 9 / 20,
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
                face.as_ptr(),
            );
            let previous = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, colorref(colors.text));
            let mut text = wide(text);
            let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
            DrawTextW(dc, text.as_mut_ptr(), -1, &mut area, flags);
            SelectObject(dc, previous);
            DeleteObject(font);
            EndPaint(window, &paint);
        }
    });
    0
}
