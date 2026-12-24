//! The Win32 calls `windows` marks unsafe: finding the game window, `PrintWindow` into a bitmap,
//! and the Direct3D device and capture item `Windows.Graphics.Capture` starts from. Every handle
//! is released before returning.

use std::mem::size_of;

use windows::Graphics::Capture::GraphicsCaptureItem;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Win32::Foundation::{CloseHandle, HMODULE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible,
};
use windows::core::{BOOL, Interface, PWSTR};

use crate::CaptureError;
use crate::image::Bgra;

/// Not documented by Microsoft (only `PW_CLIENTONLY` is); tested with the game, which it draws
/// even from behind other windows.
const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

pub struct GameWindow {
    hwnd: HWND,
}

unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the `Vec` that `top_windows` passes in, alive for the whole enumeration.
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    list.push(hwnd);
    true.into()
}

fn top_windows() -> Vec<HWND> {
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: `collect` only pushes onto the `Vec` behind the pointer, which outlives the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut list as *mut Vec<HWND> as isize)) };
    list
}

/// The full path of the program that owns a window.
fn exe_path(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    // SAFETY: a window handle from EnumWindows and a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    // SAFETY: query-only access to a process id; the handle is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` holds `len` UTF-16 units and the call writes at most that many.
    let name = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()
    .map(|()| String::from_utf16_lossy(&buf[..len as usize]));
    // SAFETY: the handle OpenProcess returned, closed once.
    let _ = unsafe { CloseHandle(process) };
    name
}

fn exe_name(hwnd: HWND) -> Option<String> {
    let path = exe_path(hwnd)?;
    Some(path.rsplit(['\\', '/']).next().unwrap_or(&path).to_owned())
}

/// The full path of a running `exe` that has a visible window, if one runs.
pub fn running_exe_path(exe: &str) -> Option<String> {
    top_windows()
        .into_iter()
        // SAFETY: handles from EnumWindows; a stale one just reads as not visible.
        .filter(|&h| unsafe { IsWindowVisible(h) }.as_bool())
        .filter_map(exe_path)
        .find(|p| {
            p.rsplit(['\\', '/'])
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(exe))
        })
}

fn title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the call writes at most `buf.len()` units into `buf`.
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The visible window of `exe` whose title starts with `wanted` (case ignored), checked valid
/// and not minimised.
pub fn find_game_window(exe: &str, wanted: &str) -> Result<GameWindow, CaptureError> {
    let wanted_lower = wanted.trim().to_lowercase();
    let hwnd = top_windows()
        .into_iter()
        // SAFETY: handles from EnumWindows; a stale one just reads as not visible.
        .filter(|&h| unsafe { IsWindowVisible(h) }.as_bool())
        .filter(|&h| exe_name(h).is_some_and(|n| n.eq_ignore_ascii_case(exe)))
        .find(|&h| title(h).to_lowercase().starts_with(&wanted_lower))
        .ok_or_else(|| CaptureError::NoGameWindow(wanted.trim().to_owned()))?;
    // SAFETY: both only read the window's state.
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return Err(CaptureError::NoGameWindow(wanted.trim().to_owned()));
    }
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return Err(CaptureError::Minimised);
    }
    Ok(GameWindow { hwnd })
}

/// One `PrintWindow` of the whole window into a 32-bit bitmap, read back as BGRA.
pub fn print_window(window: &GameWindow) -> Result<Bgra, CaptureError> {
    let failed = |what: &str| CaptureError::Failed(what.to_owned());
    let mut rect = RECT::default();
    // SAFETY: a valid window handle and out pointer.
    unsafe { GetWindowRect(window.hwnd, &mut rect) }
        .map_err(|e| CaptureError::Failed(e.message()))?;
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    if w <= 0 || h <= 0 {
        return Err(CaptureError::Minimised);
    }
    // SAFETY: every GDI object made here is selected out and deleted before returning, and
    // GetDIBits writes at most `w * h * 4` bytes (32 bits, top-down, as `info` says).
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        let printed = PrintWindow(window.hwnd, memory, PW_RENDERFULLCONTENT).as_bool();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let rows = GetDIBits(
            memory,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if !printed || rows != h {
            return Err(failed("PrintWindow"));
        }
        // GDI leaves the alpha byte unset.
        for px in pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        Bgra::new(w as u32, h as u32, pixels).ok_or_else(|| failed("bitmap size"))
    }
}

/// The capture item for the window and a Direct3D device for its frame pool.
pub fn capture_item(
    window: &GameWindow,
) -> windows::core::Result<(GraphicsCaptureItem, IDirect3DDevice)> {
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    // SAFETY: a valid window handle; the interop returns an owned COM object.
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(window.hwnd) }?;
    let mut d3d: Option<ID3D11Device> = None;
    // SAFETY: the out pointer is a local Option the call fills; the rest are plain values.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            None,
        )
    }?;
    let d3d =
        d3d.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_POINTER))?;
    let dxgi: IDXGIDevice = d3d.cast()?;
    // SAFETY: a live DXGI device; the call returns an owned WinRT wrapper of it.
    let device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;
    Ok((item, device))
}
