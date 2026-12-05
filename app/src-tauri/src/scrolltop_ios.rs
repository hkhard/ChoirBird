//! iOS: a tap on the status bar scrolls the visible list (or score) to the
//! top, like every iOS app.
//!
//! The web view's own scroll view never scrolls: the page is fixed and
//! scrolls inside its panes. So the web view stops answering the tap and a
//! screen-sized sentinel scroll view behind the page takes it. UIKit then asks the
//! sentinel's delegate (`scrollViewShouldScrollToTop:`), which tells the
//! page (`cb-scroll-top` event, handled in `lib/scrollTop.ts`) and keeps
//! the sentinel itself where it is.

use objc2::ffi::class_addMethod;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Imp, Sel};
use objc2::{msg_send, sel};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use std::sync::atomic::{AtomicPtr, Ordering};

/// The WKWebView (retained for the app's life).
static WEBVIEW: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());

const JS: &str = "window.dispatchEvent(new Event('cb-scroll-top'))";

extern "C-unwind" fn should_scroll_to_top(
    _this: *mut AnyObject,
    _sel: Sel,
    _sv: *mut AnyObject,
) -> Bool {
    log::info!("status-bar tap");
    let wv = WEBVIEW.load(Ordering::Acquire);
    if !wv.is_null() {
        unsafe {
            let js = objc2_foundation::NSString::from_str(JS);
            let nil: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![wv, evaluateJavaScript: &*js, completionHandler: nil];
        }
    }
    Bool::NO
}

fn delegate_class() -> Option<&'static AnyClass> {
    if let Some(c) = AnyClass::get(c"CBScrollTopSentinel") {
        return Some(c);
    }
    let b = ClassBuilder::new(c"CBScrollTopSentinel", objc2::class!(NSObject))?;
    let cls = b.register();
    unsafe {
        class_addMethod(
            cls as *const AnyClass as *mut AnyClass,
            sel!(scrollViewShouldScrollToTop:),
            std::mem::transmute::<extern "C-unwind" fn(_, _, _) -> Bool, Imp>(should_scroll_to_top),
            c"B@:@".as_ptr(),
        );
    }
    Some(cls)
}

/// Installs the sentinel behind `webview` (a WKWebView). Main thread only.
///
/// As cordova-plugin-statusbar does: a screen-sized scroll view, scrolled
/// down, at the back of the web view's superview, so touches still reach
/// the page while UIKit finds it for the status-bar tap.
pub fn install(webview: *mut AnyObject) {
    if webview.is_null() || !WEBVIEW.load(Ordering::Acquire).is_null() {
        return;
    }
    let Some(cls) = delegate_class() else { return };
    unsafe {
        let parent: *mut AnyObject = msg_send![webview, superview];
        if parent.is_null() {
            log::warn!("status-bar tap: the web view has no superview yet");
            return;
        }
        let _: *mut AnyObject = msg_send![webview, retain];
        WEBVIEW.store(webview, Ordering::Release);
        // Only one scroll view on screen may answer, or none does.
        let own: *mut AnyObject = msg_send![webview, scrollView];
        if !own.is_null() {
            let _: () = msg_send![own, setScrollsToTop: false];
        }
        let delegate: *mut AnyObject = msg_send![cls, new]; // kept for the app's life
        let bounds: CGRect = msg_send![parent, bounds];
        let h = bounds.size.height.max(1.0);
        let sv: *mut AnyObject = msg_send![objc2::class!(UIScrollView), alloc];
        let sv: *mut AnyObject = msg_send![sv, initWithFrame: bounds];
        if sv.is_null() {
            return;
        }
        let _: () = msg_send![sv, setAutoresizingMask: 18usize]; // flexible width + height
        let _: () = msg_send![sv, setShowsVerticalScrollIndicator: false];
        let _: () = msg_send![sv, setScrollsToTop: true];
        let _: () = msg_send![sv, setContentSize: CGSize::new(bounds.size.width, h * 2.0)];
        let _: () = msg_send![sv, setContentOffset: CGPoint::new(0.0, h)];
        let _: () = msg_send![sv, setDelegate: delegate];
        let _: () = msg_send![parent, insertSubview: sv, atIndex: 0isize];
        log::info!("status-bar tap: sentinel installed");
    }
}
