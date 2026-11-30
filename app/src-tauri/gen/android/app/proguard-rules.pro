# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile
# MainActivity's insets bridge is called from JavaScript only (ChoirBirdInsets.get()).
-keepclassmembers class se.nikielhard.choirbird.MainActivity$InsetsBridge {
    @android.webkit.JavascriptInterface <methods>;
}

# Our Tauri plugins are found and called by reflection (class, @Command and
# @ActivityCallback methods by name): without this R8 renamed them and the
# release build's scanner failed with a NullPointerException.
-keep @app.tauri.annotation.TauriPlugin class se.nikielhard.choirbird.** { *; }
-keepclassmembers class * {
    @app.tauri.annotation.Command <methods>;
    @app.tauri.annotation.ActivityCallback <methods>;
    @app.tauri.annotation.PermissionCallback <methods>;
}

# ML Kit's document scanner looks up its internals by reflection; R8 left
# MlKitContext without its components and getClient() threw a
# NullPointerException in the release build (debug was fine).
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_** { *; }
