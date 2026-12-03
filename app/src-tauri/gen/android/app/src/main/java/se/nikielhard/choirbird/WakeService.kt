package se.nikielhard.choirbird

import android.content.Context
import android.util.Log
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage

/**
 * COND-20: wake-up push. A silent FCM data message ("type": "wake", with
 * only choir and set ids) starts or resumes the app so its peer-to-peer
 * node serves sets for a short while. No notification is shown.
 */
class WakeService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        load()
        nativeToken(token)
    }

    override fun onMessageReceived(message: RemoteMessage) {
        if (message.data["type"] != "wake") return
        load()
        nativeWake(applicationContext.dataDir.absolutePath)
    }

    companion object {
        @Volatile private var loaded = false

        private fun load() {
            if (!loaded) {
                System.loadLibrary("cantor_app_lib")
                loaded = true
            }
        }

        /** Called at launch: hands the current FCM token to Rust. */
        fun fetchToken(context: Context) {
            try {
                FirebaseMessaging.getInstance().token.addOnSuccessListener { t ->
                    load()
                    nativeToken(t)
                }
            } catch (e: Exception) {
                // No google-services.json in this build: no wake-ups.
                Log.w("ChoirBird", "push: FCM unavailable: $e")
            }
        }

        @JvmStatic external fun nativeToken(token: String)
        @JvmStatic external fun nativeWake(dataDir: String)
    }
}
