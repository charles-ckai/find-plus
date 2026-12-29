//! System clipboard integration for rich viewer selections.

use std::hash::{Hash, Hasher};

use find_plus_core::ClipboardBundle;
#[cfg(any(all(windows, not(feature = "test-support")), test))]
use find_plus_core::ClipboardImage;
use gpui_kit::{App, ClipboardItem};
use thiserror::Error;

/// Errors produced while writing a rich clipboard selection.
#[derive(Debug, Error)]
pub enum ClipboardWriteError {
    /// The operating-system clipboard was locked by another process.
    #[cfg(all(windows, not(feature = "test-support")))]
    #[error("clipboard is busy; try copying again")]
    Busy,
    /// A platform clipboard operation failed.
    #[cfg(all(windows, not(feature = "test-support")))]
    #[error("clipboard operation failed: {0}")]
    Platform(String),
    /// The current platform cannot place any of the selected formats.
    #[error("no compatible clipboard format is available")]
    Unsupported,
}

/// Writes a rich payload using native multi-format delivery on Windows and a
/// GPUI text/image fallback elsewhere or under test support.
pub fn write_bundle(bundle: &ClipboardBundle, cx: &mut App) -> Result<(), ClipboardWriteError> {
    if bundle_is_empty(bundle) {
        return Err(ClipboardWriteError::Unsupported);
    }
    #[cfg(all(windows, not(feature = "test-support")))]
    {
        let _ = cx;
        return windows::write_bundle(bundle);
    }
    #[cfg(not(all(windows, not(feature = "test-support"))))]
    {
        write_gpui_fallback(bundle, cx)
    }
}

fn bundle_is_empty(bundle: &ClipboardBundle) -> bool {
    bundle.plain_text().is_empty()
        && bundle.rtf().is_empty()
        && bundle.image().is_none()
        && bundle.svg().is_none()
        && bundle.html_fragment().is_empty()
}

#[cfg(all(windows, not(feature = "test-support")))]
/// Writes a native Windows clipboard payload from a background worker.
pub fn write_bundle_worker(bundle: ClipboardBundle) -> Result<(), ClipboardWriteError> {
    if bundle_is_empty(&bundle) {
        return Err(ClipboardWriteError::Unsupported);
    }
    windows::write_bundle(&bundle)
}

#[cfg(not(all(windows, not(feature = "test-support"))))]
fn write_gpui_fallback(bundle: &ClipboardBundle, cx: &mut App) -> Result<(), ClipboardWriteError> {
    if !bundle.plain_text().is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(bundle.plain_text().to_owned()));
        return Ok(());
    }
    if let Some(svg) = bundle.svg() {
        cx.write_to_clipboard(ClipboardItem::new_string(svg.to_owned()));
        return Ok(());
    }
    if let Some(image) = bundle.image() {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        image.png_bytes().hash(&mut hasher);
        let image = gpui_kit::Image {
            format: gpui_kit::ImageFormat::Png,
            bytes: image.png_bytes().to_vec(),
            id: hasher.finish(),
        };
        cx.write_to_clipboard(ClipboardItem::new_image(&image));
        return Ok(());
    }
    Err(ClipboardWriteError::Unsupported)
}

#[cfg(any(all(windows, not(feature = "test-support")), test))]
fn encode_dib(image: &ClipboardImage) -> Vec<u8> {
    let width = image.width();
    let height = image.height();
    let row_bytes = (usize::try_from(width)
        .unwrap_or(0)
        .saturating_mul(3)
        .saturating_add(3))
        & !3;
    let pixel_bytes = row_bytes.saturating_mul(usize::try_from(height).unwrap_or(0));
    let mut output = Vec::with_capacity(40 + pixel_bytes);
    output.extend_from_slice(&40_u32.to_le_bytes());
    output.extend_from_slice(&(width as i32).to_le_bytes());
    output.extend_from_slice(&(height as i32).to_le_bytes());
    output.extend_from_slice(&1_u16.to_le_bytes());
    output.extend_from_slice(&24_u16.to_le_bytes());
    output.extend_from_slice(&0_u32.to_le_bytes());
    output.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    output.extend_from_slice(&0_i32.to_le_bytes());
    output.extend_from_slice(&0_i32.to_le_bytes());
    output.extend_from_slice(&0_u32.to_le_bytes());
    output.extend_from_slice(&0_u32.to_le_bytes());

    let rgba = image.rgba();
    let stride = usize::try_from(width).unwrap_or(0).saturating_mul(4);
    for row in (0..usize::try_from(height).unwrap_or(0)).rev() {
        let mut written = 0;
        for column in 0..usize::try_from(width).unwrap_or(0) {
            let offset = row
                .saturating_mul(stride)
                .saturating_add(column.saturating_mul(4));
            let (red, green, blue) =
                rgba.get(offset..offset.saturating_add(3))
                    .map_or((255, 255, 255), |pixel| {
                        let alpha = rgba.get(offset + 3).copied().unwrap_or(255);
                        composite_over_white(pixel[0], pixel[1], pixel[2], alpha)
                    });
            output.extend_from_slice(&[blue, green, red]);
            written += 3;
        }
        while written < row_bytes {
            output.push(0);
            written += 1;
        }
    }
    output
}

#[cfg(any(all(windows, not(feature = "test-support")), test))]
fn composite_over_white(red: u8, green: u8, blue: u8, alpha: u8) -> (u8, u8, u8) {
    if alpha == 255 {
        return (red, green, blue);
    }
    let alpha = u16::from(alpha);
    let inverse = 255 - alpha;
    let blend = |channel: u8| -> u8 {
        ((u16::from(channel) * alpha + 255 * inverse + 127) / 255).min(255) as u8
    };
    (blend(red), blend(green), blend(blue))
}

#[cfg(any(all(windows, not(feature = "test-support")), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeClipboardFormat {
    UnicodeText,
    Dib,
    Png,
    Rtf,
    Svg,
    Html,
}

#[cfg(any(all(windows, not(feature = "test-support")), test))]
fn native_formats(bundle: &ClipboardBundle) -> Vec<(NativeClipboardFormat, Vec<u8>)> {
    let mut formats = Vec::new();
    if !bundle.plain_text().is_empty() {
        formats.push((
            NativeClipboardFormat::UnicodeText,
            utf16_terminated(bundle.plain_text()),
        ));
    }
    if !bundle.rtf().is_empty() {
        formats.push((
            NativeClipboardFormat::Rtf,
            null_terminated(bundle.rtf().as_bytes()),
        ));
    }
    if let Some(image) = bundle.image() {
        formats.push((NativeClipboardFormat::Dib, encode_dib(image)));
        formats.push((NativeClipboardFormat::Png, image.png_bytes().to_vec()));
    }
    if let Some(svg) = bundle.svg() {
        formats.push((NativeClipboardFormat::Svg, null_terminated(svg.as_bytes())));
    }
    if let Some(html) = bundle.cf_html() {
        formats.push((
            NativeClipboardFormat::Html,
            null_terminated(html.as_bytes()),
        ));
    }
    formats
}

#[cfg(any(all(windows, not(feature = "test-support")), test))]
fn utf16_terminated(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(any(all(windows, not(feature = "test-support")), test))]
fn null_terminated(bytes: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(bytes.len().saturating_add(1));
    output.extend_from_slice(bytes);
    output.push(0);
    output
}

#[cfg(all(windows, not(feature = "test-support")))]
mod windows {
    use std::ffi::c_void;
    use std::ptr;
    use std::thread;
    use std::time::Duration;

    use super::{ClipboardWriteError, NativeClipboardFormat, native_formats};
    use find_plus_core::ClipboardBundle;

    type Bool = i32;
    type Handle = *mut c_void;

    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(owner: Handle) -> Bool;
        fn CloseClipboard() -> Bool;
        fn EmptyClipboard() -> Bool;
        fn SetClipboardData(format: u32, memory: Handle) -> Handle;
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
        fn GlobalLock(memory: Handle) -> *mut c_void;
        fn GlobalUnlock(memory: Handle) -> Bool;
        fn GlobalFree(memory: Handle) -> Handle;
        fn GetLastError() -> u32;
    }

    struct ClipboardGuard;

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            // SAFETY: the guard exists only after a successful OpenClipboard call.
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    pub(super) fn write_bundle(bundle: &ClipboardBundle) -> Result<(), ClipboardWriteError> {
        let guard = open_clipboard()?;
        // SAFETY: the clipboard is open and owned by this thread until `guard` drops.
        if unsafe { EmptyClipboard() } == 0 {
            return Err(last_error("empty clipboard"));
        }

        write_formats(bundle)?;
        drop(guard);
        Ok(())
    }

    fn open_clipboard() -> Result<ClipboardGuard, ClipboardWriteError> {
        for attempt in 0..8 {
            // SAFETY: null owner opens the shared clipboard for this task.
            if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                return Ok(ClipboardGuard);
            }
            if attempt + 1 < 8 {
                thread::sleep(Duration::from_millis(10));
            }
        }
        Err(ClipboardWriteError::Busy)
    }

    fn write_formats(bundle: &ClipboardBundle) -> Result<(), ClipboardWriteError> {
        for (format, bytes) in native_formats(bundle) {
            let format_id = match format {
                NativeClipboardFormat::UnicodeText => CF_UNICODETEXT,
                NativeClipboardFormat::Dib => CF_DIB,
                NativeClipboardFormat::Png => register("PNG")?,
                NativeClipboardFormat::Rtf => register("Rich Text Format")?,
                NativeClipboardFormat::Svg => register("image/svg+xml")?,
                NativeClipboardFormat::Html => register("HTML Format")?,
            };
            set_bytes(format_id, &bytes)?;
        }
        Ok(())
    }

    fn register(name: &str) -> Result<u32, ClipboardWriteError> {
        let wide = name
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        // SAFETY: `wide` is a null-terminated UTF-16 string.
        let format = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
        if format == 0 {
            Err(last_error("register clipboard format"))
        } else {
            Ok(format)
        }
    }

    fn set_bytes(format: u32, bytes: &[u8]) -> Result<(), ClipboardWriteError> {
        let length = bytes.len().max(1);
        // SAFETY: a movable global block is required by SetClipboardData.
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, length) };
        if memory.is_null() {
            return Err(last_error("allocate clipboard memory"));
        }
        // SAFETY: `memory` is a live global allocation.
        let locked = unsafe { GlobalLock(memory) };
        if locked.is_null() {
            // SAFETY: the allocation was not handed to the clipboard.
            unsafe {
                let _ = GlobalFree(memory);
            }
            return Err(last_error("lock clipboard memory"));
        }
        if !bytes.is_empty() {
            // SAFETY: `locked` points to at least `bytes.len()` writable bytes,
            // and the source and destination do not overlap.
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), locked.cast::<u8>(), bytes.len());
            }
        }
        // SAFETY: `locked` came from a successful GlobalLock on `memory`.
        unsafe {
            let _ = GlobalUnlock(memory);
        }
        // SAFETY: `memory` is unlocked and ready for clipboard ownership transfer.
        let result = unsafe { SetClipboardData(format, memory) };
        if result.is_null() {
            let error = last_error("set clipboard data");
            // SAFETY: SetClipboardData failed, so ownership remained with us.
            unsafe {
                let _ = GlobalFree(memory);
            }
            Err(error)
        } else {
            Ok(())
        }
    }

    fn last_error(context: &str) -> ClipboardWriteError {
        // SAFETY: GetLastError has no preconditions.
        let code = unsafe { GetLastError() };
        ClipboardWriteError::Platform(format!("{context} (Windows error {code})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use find_plus_core::{ClipboardShape, ClipboardTextBody};

    #[test]
    fn dib_is_bottom_up_24_bit_and_row_aligned() {
        let image = ClipboardImage::from_rgba(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        )
        .expect("image");
        let dib = encode_dib(&image);
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 24);
        let row_bytes = ((2 * 3 + 3) & !3) as usize;
        assert_eq!(dib.len(), 40 + row_bytes * 2);
        // Bottom row first, BGR order, padded to four-byte alignment.
        assert_eq!(&dib[40..43], &[255, 0, 0]);
        assert_eq!(&dib[43..46], &[255, 255, 255]);
        assert_eq!(dib[46], 0);
    }

    #[test]
    fn vector_selection_publishes_editable_and_vector_native_formats_together() {
        let shape = ClipboardShape::new(0.0, 0.0, 120.0, 60.0, "M0 0 H120 V60 H0 Z")
            .text(ClipboardTextBody::styled("Editable label", "Calibri", 11.0));
        let bitmap = ClipboardImage::from_rgba(4, 4, vec![255; 4 * 4 * 4]).expect("bitmap");
        let bundle = ClipboardBundle::from_shapes(&[shape], Some(bitmap)).expect("shape bundle");

        let formats = native_formats(&bundle);
        let kinds = formats.iter().map(|(kind, _)| *kind).collect::<Vec<_>>();

        assert_eq!(
            kinds,
            vec![
                NativeClipboardFormat::UnicodeText,
                NativeClipboardFormat::Rtf,
                NativeClipboardFormat::Dib,
                NativeClipboardFormat::Png,
                NativeClipboardFormat::Svg,
                NativeClipboardFormat::Html,
            ]
        );
        assert_eq!(
            &formats[3].1[..8],
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        );
        assert!(formats[5].1.starts_with(b"Version:0.9\r\n"));
    }
}
