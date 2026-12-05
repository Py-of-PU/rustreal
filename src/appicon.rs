//! Application icon from `assets/rustreal.png`.

pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/rustreal.png");

/// Window icon for Windows/Linux; macOS takes the icon from the app bundle.
pub fn window_icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(APP_ICON_PNG).ok()
}

/// On macOS, replaces the Dock icon for a process started without an .app bundle.
#[cfg(target_os = "macos")]
pub fn install_dock_icon() {
    // objc2 verifies signatures in debug builds and panics on mismatch,
    // so an icon failure must never bring the editor down.
    match std::panic::catch_unwind(|| unsafe { set_dock_icon() }) {
        Ok(Ok(())) => {}
        Ok(Err(())) => {
            #[cfg(debug_assertions)]
            eprintln!("[appicon] could not set the Dock icon");
        }
        Err(_) => {
            #[cfg(debug_assertions)]
            eprintln!("[appicon] Objective-C error while setting the Dock icon");
        }
    }
}

#[cfg(target_os = "macos")]
unsafe fn set_dock_icon() -> Result<(), ()> {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use std::ffi::c_void;

    unsafe {
        let Some(app_class) = AnyClass::get(c"NSApplication") else {
            return Err(());
        };
        let app: *mut AnyObject = msg_send![app_class, sharedApplication];
        if app.is_null() {
            return Err(());
        }
        let Some(data_class) = AnyClass::get(c"NSData") else {
            return Err(());
        };
        let data: *mut AnyObject = msg_send![
            data_class,
            dataWithBytes: APP_ICON_PNG.as_ptr() as *const c_void,
            length: APP_ICON_PNG.len()
        ];
        if data.is_null() {
            return Err(());
        }
        let Some(image_class) = AnyClass::get(c"NSImage") else {
            return Err(());
        };
        let image: *mut AnyObject = msg_send![image_class, alloc];
        let image: *mut AnyObject = msg_send![image, initWithData: data];
        if image.is_null() {
            return Err(());
        }
        let _: () = msg_send![app, setApplicationIconImage: image];
        #[cfg(debug_assertions)]
        eprintln!("[appicon] Dock icon loaded from assets/rustreal.png");
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
pub fn install_dock_icon() {}
