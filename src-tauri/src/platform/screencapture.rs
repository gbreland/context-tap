use std::time::Duration;

use block2::RcBlock;
use image::RgbaImage;
use objc2::AnyThread;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{
    CGDataProvider, CGImage, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
};
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow,
};

pub fn capture_window(window_id: u32) -> Result<RgbaImage, String> {
    if window_id == 0 {
        return Err("The window id is missing.".into());
    }
    if !CGPreflightScreenCaptureAccess() {
        let _ = CGRequestScreenCaptureAccess();
    }
    let content = shareable_content()?;
    let windows = unsafe { content.windows() };
    let window = windows
        .iter()
        .find(|window| unsafe { window.windowID() } == window_id);
    let Some(window) = window else {
        return Err("ScreenCaptureKit cannot see that window.".into());
    };
    let image = screenshot(&window)?;
    rgba_image(&image)
}

fn shareable_content() -> Result<objc2::rc::Retained<SCShareableContent>, String> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let handler = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        let result = unsafe { retain_content(content, error) };
        let _ = tx.send(result);
    });
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&handler) };
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "ScreenCaptureKit did not answer.".to_string())?
}

fn screenshot(window: &SCWindow) -> Result<CFRetained<CGImage>, String> {
    let filter = unsafe { SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), window) };
    let scale = unsafe { filter.pointPixelScale() }.max(1.0);
    let rect = unsafe { filter.contentRect() };
    let width = (rect.size.width * f64::from(scale)).round().max(1.0) as usize;
    let height = (rect.size.height * f64::from(scale)).round().max(1.0) as usize;
    let config = unsafe { SCStreamConfiguration::new() };
    unsafe {
        config.setWidth(width);
        config.setHeight(height);
        config.setShowsCursor(false);
        config.setIgnoreShadowsSingleWindow(true);
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        let result = unsafe { retain_image(image, error) };
        let _ = tx.send(result);
    });
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&handler),
        );
    }
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "ScreenCaptureKit did not return an image.".to_string())?
}

unsafe fn retain_content(
    content: *mut SCShareableContent,
    error: *mut NSError,
) -> Result<objc2::rc::Retained<SCShareableContent>, String> {
    if let Some(message) = error_text(error) {
        return Err(message);
    }
    if content.is_null() {
        return Err("ScreenCaptureKit returned no windows.".into());
    }
    objc2::rc::Retained::retain(content).ok_or_else(|| "ScreenCaptureKit returned no windows.".into())
}

unsafe fn retain_image(
    image: *mut CGImage,
    error: *mut NSError,
) -> Result<CFRetained<CGImage>, String> {
    if let Some(message) = error_text(error) {
        return Err(message);
    }
    let Some(image) = std::ptr::NonNull::new(image) else {
        return Err("ScreenCaptureKit returned no image.".into());
    };
    Ok(CFRetained::retain(image))
}

unsafe fn error_text(error: *mut NSError) -> Option<String> {
    if error.is_null() {
        return None;
    }
    Some((*error).localizedDescription().to_string())
}

fn rgba_image(image: &CGImage) -> Result<RgbaImage, String> {
    let width = CGImage::width(Some(image));
    let height = CGImage::height(Some(image));
    let row = CGImage::bytes_per_row(Some(image));
    let data = CGDataProvider::data(CGImage::data_provider(Some(image)).as_deref())
        .ok_or("The capture has no pixels.")?
        .to_vec();
    if width == 0 || height == 0 || row < width * 4 {
        return Err("The capture size is empty.".into());
    }
    let mut buffer = Vec::with_capacity(width * height * 4);
    for line in data.chunks_exact(row) {
        buffer.extend_from_slice(&line[..width * 4]);
    }
    for pixel in buffer.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    RgbaImage::from_raw(width as u32, height as u32, buffer).ok_or_else(|| "The capture pixels do not match the size.".into())
}
