//! Shell icons for result rows, extracted on a worker thread with its own COM apartment
//! and cached by file type, or by path where every file has its own icon.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{
    CoInitializeEx, IBindCtx, COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
};

const ICON_SIZE: i32 = 32;
/// Extensions whose files carry their own icon, so the path is the cache key.
const OWN_ICON: [&str; 8] = ["exe", "lnk", "ico", "url", "msc", "cpl", "appref-ms", "scr"];

/// Premultiplied RGBA pixels.
pub struct Icon {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Icons for one search: a path and a directory flag per result row.
pub struct Request {
    pub generation: u64,
    pub items: Vec<(String, bool)>,
}

fn cache_key(path: &str, is_dir: bool) -> String {
    let lower = path.to_lowercase();
    if is_dir || lower.starts_with("shell:") {
        return lower;
    }
    let name = lower.rsplit('\\').next().unwrap_or(&lower);
    match name.rsplit_once('.') {
        Some((_, ext)) if !OWN_ICON.contains(&ext) => format!("*.{ext}"),
        _ => lower,
    }
}

/// Turns shell BGRA pixels into premultiplied RGBA. The shell returns premultiplied
/// pixels for most icons, straight alpha for some and no alpha at all for old ones.
/// A colour channel above its alpha is impossible in premultiplied form and breaks
/// blending in the renderer, so such a bitmap is premultiplied here.
fn normalize(pixels: &mut [u8]) {
    let (chunks, _) = pixels.as_chunks_mut::<4>();
    if chunks.iter().all(|p| p[3] == 0) {
        for px in chunks.iter_mut() {
            px.swap(0, 2);
            px[3] = 255;
        }
        return;
    }
    let straight = chunks
        .iter()
        .any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]);
    for px in chunks.iter_mut() {
        px.swap(0, 2);
        if straight {
            let alpha = px[3] as u16;
            for channel in &mut px[..3] {
                *channel = (*channel as u16 * alpha / 255) as u8;
            }
        }
    }
}

fn read_bitmap(bitmap: HBITMAP) -> Option<Icon> {
    let mut info = BITMAP::default();
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut info as *mut BITMAP as *mut c_void),
        )
    };
    if read == 0 || info.bmWidth <= 0 || info.bmHeight <= 0 {
        return None;
    }
    let (width, height) = (info.bmWidth, info.bmHeight);
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // A negative height asks for top-down rows.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let lines = unsafe {
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut header,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        lines
    };
    if lines == 0 {
        return None;
    }
    normalize(&mut pixels);
    Some(Icon {
        width: width as u32,
        height: height as u32,
        rgba: pixels,
    })
}

fn extract(path: &str) -> Result<Icon, String> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>)
                .map_err(|e| format!("parsing name: {e}"))?;
        let bitmap = factory
            .GetImage(
                SIZE {
                    cx: ICON_SIZE,
                    cy: ICON_SIZE,
                },
                SIIGBF_ICONONLY,
            )
            .map_err(|e| format!("image: {e}"))?;
        let icon = read_bitmap(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        icon.ok_or_else(|| "bitmap pixels unreadable".to_string())
    }
}

fn debug_enabled() -> bool {
    std::env::var_os("SS_DEBUG").is_some()
}

/// Starts the worker. `on_ready` runs on the worker thread once per batch, with an
/// icon (or none) for every requested row. A batch that is already outdated by a newer
/// one in the queue is skipped.
pub fn spawn(on_ready: impl Fn(u64, Vec<Option<Arc<Icon>>>) + Send + 'static) -> Sender<Request> {
    let (tx, rx) = channel::<Request>();
    std::thread::spawn(move || {
        let mode = COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0);
        let _ = unsafe { CoInitializeEx(None, mode) };
        let mut cache: HashMap<String, Option<Arc<Icon>>> = HashMap::new();
        while let Ok(mut request) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                request = newer;
            }
            let icons = request
                .items
                .iter()
                .map(|(path, is_dir)| {
                    cache
                        .entry(cache_key(path, *is_dir))
                        .or_insert_with(|| match extract(path) {
                            Ok(icon) => Some(Arc::new(icon)),
                            Err(e) => {
                                if debug_enabled() {
                                    eprintln!("icon {path}: {e}");
                                }
                                None
                            }
                        })
                        .clone()
                })
                .collect();
            on_ready(request.generation, icons);
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplied_pixels_only_swap_channels() {
        let mut pixels = vec![10, 20, 30, 128];
        normalize(&mut pixels);
        assert_eq!(pixels, [30, 20, 10, 128]);
    }

    #[test]
    fn straight_alpha_is_premultiplied() {
        let mut pixels = vec![0, 0, 255, 51, 255, 255, 255, 255];
        normalize(&mut pixels);
        assert_eq!(pixels, [51, 0, 0, 51, 255, 255, 255, 255]);
        for px in pixels.chunks(4) {
            assert!(px[..3].iter().all(|&c| c <= px[3]));
        }
    }

    #[test]
    fn missing_alpha_means_opaque() {
        let mut pixels = vec![1, 2, 3, 0, 4, 5, 6, 0];
        normalize(&mut pixels);
        assert_eq!(pixels, [3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn cache_key_groups_documents_by_extension() {
        assert_eq!(cache_key(r"C:\a\Report.PDF", false), "*.pdf");
        assert_eq!(cache_key(r"C:\a\Tool.exe", false), r"c:\a\tool.exe");
        assert_eq!(cache_key(r"C:\a\b.c", true), r"c:\a\b.c");
        assert_eq!(
            cache_key(r"shell:AppsFolder\X!App", false),
            r"shell:appsfolder\x!app"
        );
        assert_eq!(cache_key(r"C:\a\Makefile", false), r"c:\a\makefile");
    }
}
