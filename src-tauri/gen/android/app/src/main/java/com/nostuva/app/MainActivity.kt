package com.nostuva.app

import android.Manifest
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.util.Log
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.content.ContextCompat
import androidx.core.graphics.Insets
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import java.util.UUID

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    installSplashScreen()
    enableEdgeToEdge(statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT))
    if (savedInstanceState == null && (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) acceptLaunch(intent)
    else {
      intent.removeExtra(ReminderAlarms.EXTRA_MEMORY_ID)
      intent.removeExtra(ReminderAlarms.EXTRA_LAUNCH_REASON)
    }
    super.onCreate(savedInstanceState)
  }

  private var insetWebView: WebView? = null
  private val insetBridge = NostuvaInsets(this)
  private val launchBridge = NostuvaLaunch()
  private val systemBars = NostuvaSystemBars(this)
  private val recents = NostuvaRecents(this)
  private val clipboard = NostuvaClipboard(this)
  private val ownedDocumentPicker = OwnedDocumentPicker(this) {
    insetWebView?.evaluateJavascript("window.dispatchEvent(new Event('app:picker-background'))", null)
  }
  private val pickedDocuments = PickedDocuments(this, ownedDocumentPicker)
  private var protectedExportName: AlertDialog? = null
  private var tilt: NostuvaTilt? = null

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    insetWebView = webView
    webView.setBackgroundColor(ContextCompat.getColor(this, R.color.nostuva_base))
    // The pages scroll inside their own elements; the WebView's native bar only shows as a stray line, also over the room's black interlude.
    webView.isVerticalScrollBarEnabled = false
    webView.isHorizontalScrollBarEnabled = false
    webView.addJavascriptInterface(insetBridge, "NostuvaInsets")
    webView.addJavascriptInterface(launchBridge, "NostuvaLaunch")
    webView.addJavascriptInterface(pickedDocuments, "NostuvaDocuments")
    webView.addJavascriptInterface(NostuvaMediaLocation(this), "NostuvaMediaLocation")
    webView.addJavascriptInterface(NostuvaCamera(this), "NostuvaCamera")
    webView.addJavascriptInterface(PermissionPrompt, "NostuvaPermissions")
    webView.addJavascriptInterface(systemBars, "NostuvaSystemBars")
    webView.addJavascriptInterface(recents, "NostuvaRecents")
    webView.addJavascriptInterface(clipboard, "NostuvaClipboard")
    webView.addJavascriptInterface(NostuvaTextMenu(webView), "NostuvaTextMenu")
    tilt = NostuvaTilt(this, webView)
    webView.addJavascriptInterface(tilt!!, "NostuvaTilt")
    ViewCompat.setOnApplyWindowInsetsListener(webView) { _, insets ->
      // Ignoring visibility keeps the safe area still while the room's black hold hides the bars.
      val safe = Insets.max(
        insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.systemBars()),
        insets.getInsets(WindowInsetsCompat.Type.displayCutout()),
      )
      val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
      insetBridge.value = """{"top":${safe.top},"right":${safe.right},"bottom":${safe.bottom},"left":${safe.left},"ime":${ime.bottom}}"""
      webView.evaluateJavascript("window.dispatchEvent(new Event('app:insets'))", null)
      insets
    }
    ViewCompat.requestApplyInsets(webView)
  }

  override fun startActivityForResult(intent: Intent, requestCode: Int, options: Bundle?) {
    ownedDocumentPicker.starting(intent, requestCode, recents.protectedContentOpen())
    try {
      super.startActivityForResult(intent, requestCode, options)
    } catch (error: RuntimeException) {
      ownedDocumentPicker.launchFailed(requestCode)
      throw error
    }
  }

  override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
    val accepted = ownedDocumentPicker.acceptResult(requestCode)
    val code = if (accepted) resultCode else android.app.Activity.RESULT_CANCELED
    val selection = if (accepted) data else null
    pickedDocuments.receive(code, selection)
    super.onActivityResult(requestCode, code, selection)
  }

  fun showProtectedExportName(dialog: AlertDialog) {
    protectedExportName?.cancel()
    protectedExportName = dialog
    ownedDocumentPicker.naming(true)
    dialog.setOnDismissListener {
      if (protectedExportName === dialog) {
        protectedExportName = null
        ownedDocumentPicker.naming(false)
      }
    }
    dialog.show()
  }

  private fun acceptLaunch(source: Intent?) {
    val reason = source?.getStringExtra(ReminderAlarms.EXTRA_LAUNCH_REASON) ?: ""
    val memoryId = source?.getStringExtra(ReminderAlarms.EXTRA_MEMORY_ID) ?: ""
    source?.removeExtra(ReminderAlarms.EXTRA_MEMORY_ID)
    source?.removeExtra(ReminderAlarms.EXTRA_LAUNCH_REASON)
    launchBridge.accept(reason, memoryId)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    acceptLaunch(intent)
    insetWebView?.post {
      insetWebView?.evaluateJavascript("window.dispatchEvent(new Event('app:reminder'))", null)
    }
  }

  override fun onPause() {
    recents.paused()
    systemBars.show()
    tilt?.pause()
    LinkCapture.pause(this)
    super.onPause()
  }

  override fun onStop() {
    ownedDocumentPicker.stopped()
    protectedExportName?.cancel()
    insetWebView?.evaluateJavascript("window.dispatchEvent(new Event('app:background'))", null)
    super.onStop()
  }

  override fun onResume() {
    super.onResume()
    ownedDocumentPicker.resumed()
    recents.resumed()
    tilt?.resume()
    LinkCapture.resume(this)
    insetWebView?.post {
      insetWebView?.evaluateJavascript("window.dispatchEvent(new Event('app:resume'))", null)
    }
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) ownedDocumentPicker.focused()
    LinkCapture.focusChanged(this)
  }

  override fun onRequestPermissionsResult(
    requestCode: Int,
    permissions: Array<out String>,
    grantResults: IntArray,
  ) {
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    PermissionPrompt.answered()
    VoiceRecorder.onPermissionResult(requestCode, grantResults)
    if (requestCode == MEDIA_LOCATION_REQUEST_CODE) {
      insetWebView?.evaluateJavascript("window.dispatchEvent(new Event('app:media-location'))", null)
    }
    if (requestCode == CAMERA_REQUEST_CODE) {
      insetWebView?.evaluateJavascript("window.dispatchEvent(new Event('app:camera-permission'))", null)
    }
  }
}

private class NostuvaInsets(private val activity: MainActivity) {
  @Volatile var value = """{"top":0,"right":0,"bottom":0,"left":0,"ime":0}"""

  @JavascriptInterface
  fun getInsets(): String = value

  // A page that lifts itself by the keyboard inset turns the window's own pan off (PAN is what an unspecified mode resolves to, and setSoftInputMode ignores a bare unspecified); before Android 11 the inset is only reported when the window adjusts.
  @JavascriptInterface
  fun keyboardPansWindow(pans: Boolean) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
    val mode =
      if (pans) WindowManager.LayoutParams.SOFT_INPUT_ADJUST_PAN
      else WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING
    activity.runOnUiThread { activity.window.setSoftInputMode(mode) }
  }
}

private class NostuvaLaunch {
  @Volatile private var value = ""
  private var memoryId = ""

  @Synchronized
  fun accept(reason: String, id: String) {
    value = reason
    memoryId = id
  }

  @Synchronized
  @JavascriptInterface
  fun takeReminder(): String {
    val id = memoryId
    memoryId = ""
    return id
  }

  @JavascriptInterface
  fun reason(): String = value
}

private const val MEDIA_LOCATION_REQUEST_CODE = 4128

private class NostuvaMediaLocation(private val activity: MainActivity) {
  @JavascriptInterface
  fun isGranted(): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.Q ||
      ContextCompat.checkSelfPermission(activity, Manifest.permission.ACCESS_MEDIA_LOCATION) ==
      PackageManager.PERMISSION_GRANTED

  @JavascriptInterface
  fun request() {
    activity.runOnUiThread {
      PermissionPrompt.request(
        activity,
        arrayOf(Manifest.permission.ACCESS_MEDIA_LOCATION),
        MEDIA_LOCATION_REQUEST_CODE,
      )
    }
  }
}

private const val CAMERA_REQUEST_CODE = 4129

private class NostuvaCamera(private val activity: MainActivity) {
  private fun needed(withSound: Boolean): Array<String> =
    listOfNotNull(Manifest.permission.CAMERA, Manifest.permission.RECORD_AUDIO.takeIf { withSound })
      .filter { ContextCompat.checkSelfPermission(activity, it) != PackageManager.PERMISSION_GRANTED }
      .toTypedArray()

  @JavascriptInterface
  fun isGranted(withSound: Boolean): Boolean = needed(withSound).isEmpty()

  @JavascriptInterface
  fun request(withSound: Boolean) {
    activity.runOnUiThread {
      PermissionPrompt.request(activity, needed(withSound), CAMERA_REQUEST_CODE)
    }
  }
}

private class NostuvaSystemBars(private val activity: MainActivity) {
  private fun controller() =
    WindowCompat.getInsetsController(activity.window, activity.window.decorView)

  @JavascriptInterface
  fun hide() {
    activity.runOnUiThread {
      controller().systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
      controller().hide(WindowInsetsCompat.Type.systemBars())
    }
  }

  @JavascriptInterface
  fun show() {
    activity.runOnUiThread { controller().show(WindowInsetsCompat.Type.systemBars()) }
  }
}

private class NostuvaRecents(private val activity: MainActivity) {
  @Volatile private var hidden = false
  @Volatile private var inBackground = false

  fun protectedContentOpen(): Boolean = hidden

  @JavascriptInterface
  fun setHidden(value: Boolean) {
    hidden = value
    // A space relocks while the app leaves the screen; showing it in recents waits until the app is back.
    if (!value && inBackground) return
    activity.runOnUiThread { apply(value) }
  }

  private fun apply(value: Boolean) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      activity.setRecentsScreenshotEnabled(!value)
    }
  }

  fun paused() {
    inBackground = true
    if (hidden && Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
      activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
  }

  fun resumed() {
    inBackground = false
    apply(hidden)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
      activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
  }
}

private class NostuvaClipboard(private val activity: MainActivity) {
  private val main = Handler(Looper.getMainLooper())
  private val expire = Runnable { clearOurs("expired") }
  private var ours: String? = null
  private val manager: ClipboardManager?
    get() = activity.getSystemService(ClipboardManager::class.java)

  @JavascriptInterface
  fun copySensitive(text: String) {
    activity.runOnUiThread {
      val clipboard = manager ?: return@runOnUiThread
      val mark = "nostuva-protected-" + UUID.randomUUID()
      val clip = ClipData.newPlainText(mark, text)
      clip.description.extras = PersistableBundle().apply {
        putBoolean(
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) ClipDescription.EXTRA_IS_SENSITIVE
          else "android.content.extra.IS_SENSITIVE",
          true,
        )
      }
      clipboard.setPrimaryClip(clip)
      ours = mark
      main.removeCallbacks(expire)
      main.postDelayed(expire, EXPIRY_MS)
    }
  }

  @JavascriptInterface
  fun clearIfOurs() {
    activity.runOnUiThread { clearOurs("asked") }
  }

  private fun clearOurs(reason: String) {
    val mark = ours
    if (mark == null) {
      Log.i(TAG, "clear $reason: nothing copied")
      return
    }
    val clipboard = manager ?: return
    // In the background Android hides the clipboard from apps, so a clear there cannot check whose clip it is.
    val shown = clipboard.primaryClipDescription?.label?.toString()
    forget()
    if (shown != null && shown != mark) {
      Log.i(TAG, "clear $reason: the clipboard holds another clip")
      return
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) clipboard.clearPrimaryClip()
    else clipboard.setPrimaryClip(ClipData.newPlainText("", ""))
    Log.i(TAG, "clear $reason: cleared (label ${if (shown == null) "hidden" else "ours"}), now ${if (clipboard.hasPrimaryClip()) "still set" else "empty"}")
  }

  private fun forget() {
    ours = null
    main.removeCallbacks(expire)
  }

  companion object {
    private const val TAG = "NostuvaClipboard"
    private const val EXPIRY_MS = 60_000L
  }
}

private class NostuvaTextMenu(private val webView: WebView) {
  @JavascriptInterface
  fun setPrivate(value: Boolean) {
    webView.post {
      webView.settings.disabledActionModeMenuItems =
        if (value) WebSettings.MENU_ITEM_PROCESS_TEXT or WebSettings.MENU_ITEM_WEB_SEARCH
        else WebSettings.MENU_ITEM_NONE
    }
  }
}
