//! Native Win32 framebuffer window host for MOSAIC Browser Engine.
//! Uses raw user32/gdi32 FFI with zero external browser/GUI dependencies.

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use crate::browser::Browser;
use crate::render::framebuffer::Framebuffer;

type Hwnd = *mut c_void;
type Hdc = *mut c_void;
type Hinstance = *mut c_void;
type Hicon = *mut c_void;
type Hcursor = *mut c_void;
type Hbrush = *mut c_void;
type Hmenu = *mut c_void;
type Lresult = isize;
type Wparam = usize;
type Lparam = isize;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF0000;
const WS_VISIBLE: u32 = 0x10000000;
const CW_USEDEFAULT: i32 = -2147483648;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_MOUSEWHEEL: u32 = 0x020A;

const VK_BACK: usize = 0x08;
const VK_RETURN: usize = 0x0D;
const VK_PRIOR: usize = 0x21;
const VK_NEXT: usize = 0x22;
const VK_UP: usize = 0x26;
const VK_DOWN: usize = 0x28;
const VK_F5: usize = 0x74;

const IDC_ARROW: usize = 32512;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC0020;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: Wparam,
    l_param: Lparam,
    time: u32,
    pt: Point,
}

#[repr(C)]
struct RectWin {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct PaintStruct {
    hdc: Hdc,
    f_erase: i32,
    rc_paint: RectWin,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Hicon,
    h_cursor: Hcursor,
    hbr_background: Hbrush,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: Hicon,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [u32; 1],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: Hwnd,
        h_menu: Hmenu,
        h_instance: Hinstance,
        lp_param: *mut c_void,
    ) -> Hwnd;
    fn LoadCursorW(h_instance: Hinstance, lp_cursor_name: *const u16) -> Hcursor;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: Wparam, l_param: Lparam) -> Lresult;
    fn GetMessageW(lp_msg: *mut Msg, hwnd: Hwnd, w_msg_filter_min: u32, w_msg_filter_max: u32) -> i32;
    fn TranslateMessage(lp_msg: *const Msg) -> i32;
    fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
    fn PostQuitMessage(n_exit_code: i32);
    fn BeginPaint(hwnd: Hwnd, lp_paint: *mut PaintStruct) -> Hdc;
    fn EndPaint(hwnd: Hwnd, lp_paint: *const PaintStruct) -> i32;
    fn InvalidateRect(hwnd: Hwnd, lp_rect: *const RectWin, b_erase: i32) -> i32;
    fn GetWindowLongPtrW(hwnd: Hwnd, n_index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
}

#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(
        hdc: Hdc,
        x_dest: i32,
        y_dest: i32,
        dest_width: i32,
        dest_height: i32,
        x_src: i32,
        y_src: i32,
        src_width: i32,
        src_height: i32,
        lp_bits: *const c_void,
        lpbmi: *const BitmapInfo,
        i_usage: u32,
        rop: u32,
    ) -> i32;
}

const GWLP_USERDATA: i32 = -21;

struct AppState {
    browser: Browser,
    fb: Framebuffer,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn run_window(browser: Browser, width: i32, height: i32) -> Result<(), String> {
    let mut state = Box::new(AppState {
        fb: Framebuffer::new(width as usize, height as usize),
        browser,
    });
    state.browser.render(&mut state.fb);

    unsafe {
        let h_instance = GetModuleHandleW(null());
        let class_name = to_wide("MosaicBrowserWndClass");
        let title = to_wide("MOSAIC OS Browser Engine");

        let wc = WndClassExW {
            cb_size: size_of::<WndClassExW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance,
            h_icon: null_mut(),
            h_cursor: LoadCursorW(null_mut(), IDC_ARROW as *const u16),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: null_mut(),
        };

        if RegisterClassExW(&wc) == 0 {
            return Err("Failed to register Win32 window class".to_string());
        }

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width + 16,
            height + 39,
            null_mut(),
            null_mut(),
            h_instance,
            null_mut(),
        );

        if hwnd.is_null() {
            return Err("Failed to create Win32 window".to_string());
        }

        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        InvalidateRect(hwnd, null(), 0);

        let mut msg: Msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
        if !ptr.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
        }
    }

    Ok(())
}

extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, w_param: Wparam, l_param: Lparam) -> Lresult {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
        if !ptr.is_null() {
            let state = &mut *ptr;
            match msg {
                WM_SIZE => {
                    let w = (l_param & 0xFFFF) as i32;
                    let h = ((l_param >> 16) & 0xFFFF) as i32;
                    if w > 0 && h > 0 {
                        state.fb.resize(w as usize, h as usize);
                        state.browser.resize(w, h);
                        state.browser.render(&mut state.fb);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                WM_LBUTTONDOWN => {
                    let x = (l_param & 0xFFFF) as i16 as i32;
                    let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                    let w = state.fb.width as i32;
                    state.browser.handle_click(x, y, w);
                    state.browser.render(&mut state.fb);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                WM_MOUSEWHEEL => {
                    let delta = ((w_param >> 16) as u16) as i16 as i32;
                    let scroll = if delta > 0 { -48 } else { 48 };
                    state.browser.scroll_by(scroll);
                    state.browser.render(&mut state.fb);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                WM_KEYDOWN => {
                    match w_param {
                        VK_BACK => state.browser.handle_backspace(),
                        VK_RETURN => state.browser.handle_enter(),
                        VK_UP => state.browser.scroll_by(-32),
                        VK_DOWN => state.browser.scroll_by(32),
                        VK_PRIOR => state.browser.scroll_by(-240),
                        VK_NEXT => state.browser.scroll_by(240),
                        VK_F5 => state.browser.reload(),
                        _ => {}
                    }
                    state.browser.render(&mut state.fb);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                WM_CHAR => {
                    if let Some(ch) = char::from_u32(w_param as u32) {
                        state.browser.handle_char(ch);
                        state.browser.render(&mut state.fb);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                WM_PAINT => {
                    let mut ps: PaintStruct = zeroed();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let w = state.fb.width as i32;
                    let h = state.fb.height as i32;
                    let bmi = BitmapInfo {
                        bmi_header: BitmapInfoHeader {
                            bi_size: size_of::<BitmapInfoHeader>() as u32,
                            bi_width: w,
                            bi_height: -h, // top-down
                            bi_planes: 1,
                            bi_bit_count: 32,
                            bi_compression: 0,
                            bi_size_image: 0,
                            bi_x_pels_per_meter: 0,
                            bi_y_pels_per_meter: 0,
                            bi_clr_used: 0,
                            bi_clr_important: 0,
                        },
                        bmi_colors: [0],
                    };
                    StretchDIBits(
                        hdc,
                        0,
                        0,
                        w,
                        h,
                        0,
                        0,
                        w,
                        h,
                        state.fb.pixels.as_ptr() as *const c_void,
                        &bmi,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                    EndPaint(hwnd, &ps);
                    return 0;
                }
                _ => {}
            }
        }

        if msg == WM_DESTROY {
            PostQuitMessage(0);
            return 0;
        }
        DefWindowProcW(hwnd, msg, w_param, l_param)
    }
}
