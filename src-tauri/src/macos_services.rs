//! Finder Services ("Optimize with ReVault" in Finder's right-click menu),
//! declared by `NSServices` in `Info.plist`. Finder calls the selector named
//! by each entry's `NSMessage` on the provider registered here.

use crate::commands::open::queue;
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{define_class, msg_send, ClassType, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSPasteboard, NSUpdateDynamicServices};
use objc2_foundation::{NSArray, NSString, NSURL};
use revault_core::open::{from_paths, OpenAction};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use tauri::AppHandle;

static APP: OnceLock<AppHandle> = OnceLock::new();

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RevaultServiceProvider"]
    struct ServiceProvider;

    // Selector shape fixed by AppKit: `<NSMessage>:userData:error:`.
    impl ServiceProvider {
        #[unsafe(method(optimize:userData:error:))]
        fn optimize(&self, pboard: &NSPasteboard, _data: Option<&NSString>, _err: *mut c_void) {
            deliver(pboard, OpenAction::Optimize);
        }

        #[unsafe(method(privacy:userData:error:))]
        fn privacy(&self, pboard: &NSPasteboard, _data: Option<&NSString>, _err: *mut c_void) {
            deliver(pboard, OpenAction::Privacy);
        }

        #[unsafe(method(dedupe:userData:error:))]
        fn dedupe(&self, pboard: &NSPasteboard, _data: Option<&NSString>, _err: *mut c_void) {
            deliver(pboard, OpenAction::Dedupe);
        }
    }
);

fn deliver(pboard: &NSPasteboard, action: OpenAction) {
    let Some(app) = APP.get() else { return };
    let classes = NSArray::from_slice(&[NSURL::class()]);
    // SAFETY: the class array holds NSURL only, so every returned object is an NSURL.
    let Some(urls) = (unsafe { pboard.readObjectsForClasses_options(&classes, None) }) else {
        return;
    };
    let paths = urls.iter().filter_map(|obj| {
        let url = obj.downcast::<NSURL>().ok()?;
        url.path().map(|p| PathBuf::from(p.to_string()))
    });
    queue(app, from_paths(action, paths));
}

/// Registers the provider. Call first thing in `setup`: Finder may deliver a
/// queued request (the service that launched the app) as soon as it exists.
pub fn register(app: &AppHandle) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let _ = APP.set(app.clone());
    let provider = ServiceProvider::alloc(mtm).set_ivars(());
    // SAFETY: NSObject's designated initializer on a freshly allocated instance.
    let provider: Retained<ServiceProvider> = unsafe { msg_send![super(provider), init] };
    let nsapp = NSApplication::sharedApplication(mtm);
    // SAFETY: the provider implements the selectors Info.plist names.
    unsafe { nsapp.setServicesProvider(Some(&provider)) };
    // Leaked on purpose: the provider must outlive every service request.
    std::mem::forget(provider);
    NSUpdateDynamicServices();
}
