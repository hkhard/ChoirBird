//! COND-20: wake-up push on Android (FCM). `WakeService.kt` passes the
//! FCM token and wake-ups here. A wake can start the process without the
//! UI, so the node's data directory comes from Kotlin too (the same
//! `<dataDir>/library` the app uses).

use jni::objects::{JClass, JString};
use jni::JNIEnv;

#[no_mangle]
pub extern "system" fn Java_se_nikielhard_choirbird_WakeService_nativeToken(
    mut env: JNIEnv,
    _class: JClass,
    token: JString,
) {
    if let Ok(t) = env.get_string(&token) {
        let t: String = t.into();
        log::info!("push: fcm token");
        crate::p2p::set_push_token("fcm", &t);
    }
}

#[no_mangle]
pub extern "system" fn Java_se_nikielhard_choirbird_WakeService_nativeWake(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
) {
    let Ok(d) = env.get_string(&data_dir) else {
        return;
    };
    let d: String = d.into();
    crate::p2p::set_user_dir(std::path::PathBuf::from(d).join("library"));
    // FCM gives onMessageReceived about 20 s; serve on our own thread.
    std::thread::spawn(crate::p2p::wake);
}
