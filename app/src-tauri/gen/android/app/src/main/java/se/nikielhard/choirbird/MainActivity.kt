package se.nikielhard.choirbird

import android.os.Build
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  // Latest system-bar and cutout insets in CSS px, as JSON
  // {"top":..,"right":..,"bottom":..,"left":..}. The page reads it on load
  // (ChoirBirdInsets.get()) and gets every change pushed to it.
  @Volatile private var insetsJson = "{\"top\":0,\"right\":0,\"bottom\":0,\"left\":0}"

  override fun onCreate(savedInstanceState: Bundle?) {
    // Edge to edge without androidx.activity's enableEdgeToEdge(): that sets
    // Window.statusBarColor / navigationBarColor and the cutout mode, which
    // Play flags as deprecated on Android 15+. From Android 15 (SDK 35) the
    // system draws apps targeting SDK 35+ edge to edge anyway, with
    // transparent bars; below it this one non-deprecated call does the same.
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) {
      WindowCompat.setDecorFitsSystemWindows(window, false)
    }
    super.onCreate(savedInstanceState)
    // COND-20: hand the FCM token to Rust so other devices can wake this one.
    WakeService.fetchToken(this)
  }

  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(InsetsBridge(), "ChoirBirdInsets")
    // Android WebViews before about 140 report env(safe-area-inset-*) as 0,
    // so hand the real insets to the page as CSS variables (--sai-*).
    ViewCompat.setOnApplyWindowInsetsListener(webView) { v, insets ->
      val i = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
      )
      val d = v.resources.displayMetrics.density
      val json = "{\"top\":${i.top / d},\"right\":${i.right / d},\"bottom\":${i.bottom / d},\"left\":${i.left / d}}"
      if (json != insetsJson) {
        insetsJson = json
        v.post {
          (v as WebView).evaluateJavascript(
            "window.__choirbirdSetInsets && window.__choirbirdSetInsets($json)", null
          )
        }
      }
      insets
    }
    ViewCompat.requestApplyInsets(webView)
  }

  inner class InsetsBridge {
    @JavascriptInterface
    fun get(): String = insetsJson
  }
}
