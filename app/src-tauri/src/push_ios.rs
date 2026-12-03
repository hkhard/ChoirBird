//! COND-20: wake-up push on iOS. Registers for remote notifications and
//! answers silent pushes ("content-available") by bringing the
//! peer-to-peer node back online for about 25 s, so a member can fetch a
//! set from this phone while ChoirBird is in the background. The push holds
//! only ids (choir, set), never score content.
//!
//! The app delegate belongs to tao, so the three delegate methods are added
//! at run time and the delegate is set again so UIKit notices them.
//! Needs the `aps-environment` entitlement and `UIBackgroundModes:
//! remote-notification` (project.yml).

use block2::{Block, RcBlock};
use objc2::ffi::class_addMethod;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{msg_send, sel};

/// "apns-sandbox" when the build carries a development provisioning
/// profile (Xcode installs), else "apns" (TestFlight, App Store).
fn platform() -> &'static str {
    let profile = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("embedded.mobileprovision")))
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let dev = profile
        .split("<key>aps-environment</key>")
        .nth(1)
        .map(|rest| {
            rest.trim_start()
                .starts_with("<string>development</string>")
        })
        .unwrap_or(false);
    if dev {
        "apns-sandbox"
    } else {
        "apns"
    }
}

extern "C-unwind" fn did_register(
    _this: *mut AnyObject,
    _sel: Sel,
    _app: *mut AnyObject,
    token: *mut AnyObject,
) {
    if token.is_null() {
        return;
    }
    let bytes: &[u8] = unsafe {
        let len: usize = msg_send![token, length];
        let ptr: *const u8 = msg_send![token, bytes];
        if ptr.is_null() || len == 0 {
            return;
        }
        std::slice::from_raw_parts(ptr, len)
    };
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let p = platform();
    log::info!("push: registered ({p})");
    crate::p2p::set_push_token(p, &hex);
}

extern "C-unwind" fn did_fail(
    _this: *mut AnyObject,
    _sel: Sel,
    _app: *mut AnyObject,
    _err: *mut AnyObject,
) {
    log::warn!("push: registration failed");
}

/// Completion handler, called once from the serving thread.
struct Done(RcBlock<dyn Fn(usize)>);
// SAFETY: the handler is a copied (heap) block; UIKit allows calling it
// from any thread, and it is called exactly once.
unsafe impl Send for Done {}

extern "C-unwind" fn did_receive(
    _this: *mut AnyObject,
    _sel: Sel,
    _app: *mut AnyObject,
    _info: *mut AnyObject,
    handler: *mut Block<dyn Fn(usize)>,
) {
    let done = unsafe { RcBlock::copy(handler) }.map(Done);
    std::thread::spawn(move || {
        crate::p2p::wake();
        if let Some(d) = done {
            d.0.call((0,)); // UIBackgroundFetchResultNewData
        }
    });
}

unsafe fn add(cls: *const AnyClass, sel: Sel, imp: Imp, types: &[u8]) {
    class_addMethod(cls as *mut AnyClass, sel, imp, types.as_ptr().cast());
}

/// Adds the delegate methods and registers for remote notifications. Call
/// on the main thread after launch.
pub fn install() {
    unsafe {
        let app: *mut AnyObject = msg_send![objc2::class!(UIApplication), sharedApplication];
        if app.is_null() {
            return;
        }
        let delegate: *mut AnyObject = msg_send![app, delegate];
        if delegate.is_null() {
            log::warn!("push: no app delegate");
            return;
        }
        let cls: *const AnyClass = (*delegate).class();
        add(
            cls,
            sel!(application:didRegisterForRemoteNotificationsWithDeviceToken:),
            std::mem::transmute::<extern "C-unwind" fn(_, _, _, _), Imp>(did_register),
            b"v@:@@\0",
        );
        add(
            cls,
            sel!(application:didFailToRegisterForRemoteNotificationsWithError:),
            std::mem::transmute::<extern "C-unwind" fn(_, _, _, _), Imp>(did_fail),
            b"v@:@@\0",
        );
        add(
            cls,
            sel!(application:didReceiveRemoteNotification:fetchCompletionHandler:),
            std::mem::transmute::<extern "C-unwind" fn(_, _, _, _, _), Imp>(did_receive),
            b"v@:@@@?\0",
        );
        // UIKit caches which optional methods the delegate has when it is
        // set; set it again so the new ones are seen.
        let _: () = msg_send![app, setDelegate: delegate];
        let _: () = msg_send![app, registerForRemoteNotifications];
    }
}
