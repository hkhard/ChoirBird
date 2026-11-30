package se.nikielhard.choirbird

// LIB-12: scan paper sheet music with Google's ML Kit document scanner (edge
// detection, crop, perspective fix; runs on the device through Google Play
// services). Returns the pages as base64 JPEG to Rust (`scan.rs`), which
// writes the PDF.

import android.app.Activity
import android.util.Base64
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions
import com.google.mlkit.vision.documentscanner.GmsDocumentScanning
import com.google.mlkit.vision.documentscanner.GmsDocumentScanningResult
import android.content.Intent
import app.tauri.annotation.InvokeArg

@InvokeArg
class SaveArgs {
  lateinit var path: String
  lateinit var name: String
  var mime: String = "application/octet-stream"
}

@TauriPlugin
class ScanPlugin(private val activity: Activity) : Plugin(activity) {
  /** ML Kit's scanner needs Google Play services and a camera. */
  @Command
  fun available(invoke: Invoke) {
    val pm = activity.packageManager
    val camera = pm.hasSystemFeature(android.content.pm.PackageManager.FEATURE_CAMERA_ANY)
    val gms = GoogleApiAvailability.getInstance()
      .isGooglePlayServicesAvailable(activity) == ConnectionResult.SUCCESS
    invoke.resolve(JSObject().put("available", camera && gms))
  }

  @Command
  fun scan(invoke: Invoke) {
    try {
      startScan(invoke)
    } catch (e: Exception) {
      android.util.Log.e("ChoirBirdScan", "scanner failed to start", e)
      invoke.reject(e.message ?: e.javaClass.simpleName)
    }
  }

  private fun startScan(invoke: Invoke) {
    val options = GmsDocumentScannerOptions.Builder()
      .setGalleryImportAllowed(true)
      .setResultFormats(GmsDocumentScannerOptions.RESULT_FORMAT_JPEG)
      .setScannerMode(GmsDocumentScannerOptions.SCANNER_MODE_FULL)
      .build()
    GmsDocumentScanning.getClient(options)
      .getStartScanIntent(activity)
      .addOnSuccessListener { sender ->
        try {
          startIntentSenderForResult(invoke, IntentSenderRequest.Builder(sender).build(), "scanned")
        } catch (e: Exception) {
          android.util.Log.e("ChoirBirdScan", "scanner did not open", e)
          invoke.reject(e.message ?: e.javaClass.simpleName)
        }
      }
      .addOnFailureListener { e ->
        android.util.Log.e("ChoirBirdScan", "scanner unavailable", e)
        invoke.reject(e.message ?: "scanner unavailable")
      }
  }

  /** DATA-01: save a file where the user chooses (Google Drive, Downloads,
   *  a USB stick) with the system "Save to" screen. Files inside the app
   *  are deleted with the app, so a backup must leave it. */
  @Command
  fun saveFile(invoke: Invoke) {
    try {
      val a = invoke.parseArgs(SaveArgs::class.java)
      pendingSave = a.path
      val intent = Intent(Intent.ACTION_CREATE_DOCUMENT)
        .addCategory(Intent.CATEGORY_OPENABLE)
        .setType(a.mime)
        .putExtra(Intent.EXTRA_TITLE, a.name)
      startActivityForResult(invoke, intent, "saved")
    } catch (e: Exception) {
      android.util.Log.e("ChoirBirdSave", "save screen did not open", e)
      invoke.reject(e.message ?: e.javaClass.simpleName)
    }
  }

  private var pendingSave: String? = null

  @ActivityCallback
  private fun saved(invoke: Invoke, result: ActivityResult) {
    val src = pendingSave
    pendingSave = null
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null || src == null) {
      invoke.resolve(JSObject().put("saved", false))
      return
    }
    Thread {
      try {
        activity.contentResolver.openOutputStream(uri, "w")?.use { out ->
          java.io.File(src).inputStream().use { it.copyTo(out) }
        } ?: throw java.io.IOException("could not write the file")
        invoke.resolve(JSObject().put("saved", true))
      } catch (e: Exception) {
        android.util.Log.e("ChoirBirdSave", "save failed", e)
        invoke.reject(e.message ?: "could not save the file")
      }
    }.start()
  }

  @ActivityCallback
  private fun scanned(invoke: Invoke, result: ActivityResult) {
    val res = GmsDocumentScanningResult.fromActivityResultIntent(result.data)
    if (result.resultCode != Activity.RESULT_OK || res == null) {
      invoke.resolve(JSObject().put("pages", JSArray()))
      return
    }
    try {
      val pages = JSArray()
      for (p in res.pages ?: emptyList()) {
        val bytes = activity.contentResolver.openInputStream(p.imageUri)?.use { it.readBytes() }
          ?: continue
        pages.put(Base64.encodeToString(bytes, Base64.NO_WRAP))
      }
      invoke.resolve(JSObject().put("pages", pages))
    } catch (e: Exception) {
      invoke.reject(e.message ?: "could not read the scanned pages")
    }
  }
}
