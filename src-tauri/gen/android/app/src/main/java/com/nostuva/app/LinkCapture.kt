package com.nostuva.app

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.os.PowerManager
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.view.MotionEvent
import android.webkit.GeolocationPermissions
import android.webkit.JsResult
import android.webkit.JsPromptResult
import android.webkit.HttpAuthHandler
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebStorageCompat
import androidx.webkit.Profile
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.net.URI
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

object LinkCapture {
  private class CaptureWebView(activity: Activity) : WebView(activity) {
    override fun dispatchTouchEvent(event: MotionEvent) = false
    override fun dispatchGenericMotionEvent(event: MotionEvent) = false
  }
  private val handler = Handler(Looper.getMainLooper())
  private val resolver = Executors.newFixedThreadPool(2)
  @Volatile private var active: Session? = null
  @Volatile private var foreground: Activity? = null
  @Volatile private var focused = false
  @Volatile private var unavailable = false
  @Volatile private var rejected: Pair<String, String>? = null
  @Volatile private var observingAvailability = false
  private val capabilities by lazy {
    WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE) &&
      WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA) &&
      WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROCESS) &&
      WebViewCompat.isMultiProcessEnabled() &&
      WebViewFeature.isFeatureSupported(WebViewFeature.JS_INJECTION_IN_FRAME_AND_WORLD) &&
      CaptureNetworkGuards.supported()
  }

  @JvmStatic external fun nativeAvailabilityChanged(available: Boolean)

  @JvmStatic fun supported(): Boolean = capabilities && CaptureNetworkGuards.supported()

  @JvmStatic fun available(): Boolean = active == null && !unavailable &&
    focused && foreground?.getSystemService(PowerManager::class.java)?.isInteractive == true

  @JvmStatic fun observeAvailability(): Boolean {
    observingAvailability = true
    handler.post { reportAvailability() }
    return available()
  }

  private fun reportAvailability() {
    if (observingAvailability) nativeAvailabilityChanged(available())
  }

  fun resume(activity: Activity) {
    foreground = activity
    focused = activity.hasWindowFocus()
    reportAvailability()
  }

  fun focusChanged(activity: Activity) {
    if (foreground === activity) {
      focused = activity.hasWindowFocus()
      reportAvailability()
    }
  }

  fun pause(activity: Activity) {
    if (foreground === activity) {
      foreground = null
      focused = false
    }
    reportAvailability()
    active?.takeIf { it.activity === activity }?.finish("background")
  }

  @JvmStatic
  fun begin(activity: Activity, id: String, url: String, width: Int, height: Int) {
    begin(activity, id, url, CaptureSequence.single(width, height))
  }

  @JvmStatic
  fun beginPair(activity: Activity, id: String, url: String) {
    begin(activity, id, url, CaptureSequence.pair())
  }

  private fun begin(activity: Activity, id: String, url: String, sequence: CaptureSequence) {
    activity.runOnUiThread {
      if (unavailable || active != null) {
        rejected = id to if (unavailable) "profile_cleanup_failed" else "busy"
        return@runOnUiThread
      }
      rejected = null
      val session = Session(activity, id, url, sequence)
      active = session
      try { session.start() } catch (error: Exception) {
        Log.e("NostuvaLinkCapture", "Could not initialize the capture view", error)
        session.finish("capture_initialization_failed")
      }
    }
  }

  @JvmStatic
  fun status(id: String): String {
    rejected?.takeIf { it.first == id }?.let {
      return JSONObject().put("state", "failed").put("error", it.second).toString()
    }
    val session = active?.takeIf { it.id == id }
    return session?.result ?: "{\"state\":\"missing\"}"
  }

  @JvmStatic
  fun pixels(id: String): ByteArray? = active?.takeIf { it.id == id }?.bytes

  @JvmStatic
  fun pairPixels(id: String, role: Int): ByteArray? = active?.takeIf { it.id == id }?.pixels(role)

  @JvmStatic
  fun cancel(id: String) {
    handler.post {
      if (rejected?.first == id) rejected = null
      active?.takeIf { it.id == id }?.let {
        it.release()
      }
    }
  }

  private fun allowedUrl(url: String): Boolean = try {
    val uri = URI(url)
    (uri.scheme.equals("http", true) || uri.scheme.equals("https", true)) &&
      !uri.host.isNullOrEmpty() && uri.rawUserInfo == null
  } catch (_: Exception) { false }

  private class Session(val activity: Activity, val id: String, val url: String, private val sequence: CaptureSequence) {
    val width: Int get() = sequence.viewport.width
    val height: Int get() = sequence.viewport.height
    @Volatile var result = "{\"state\":\"loading\"}"
    @Volatile var bytes: ByteArray? = null
    private var view: WebView? = null
    private var profile: Profile? = null
    private var measurements: CaptureMeasurements? = null
    @Volatile private var finished = false
    private var settling = false
    private var navigation = 0
    private var releaseRequested = false
    private var cleanupFailed = false
    @Volatile private var verifyingNetworkGuard = false
    @Volatile private var startupUnconfirmed = true
    private val preflightInterceptions = AtomicInteger()
    private val preflightDiagnostics = AtomicInteger()
    private val networkGuardDeadline = Runnable { if (!finished && verifyingNetworkGuard) finish("capture_network_guard_inconclusive") }
    private val resetGuard = CaptureResetGuard(handler, 8000)
    private val check = object : Runnable {
      override fun run() {
        if (finished) return
        if (!isForeground()) finish("background") else handler.postDelayed(this, 100)
      }
    }
    private val timeout = Runnable { finish("timeout") }

    private fun isForeground(): Boolean = foreground === activity &&
      !activity.isFinishing && !activity.isDestroyed && activity.hasWindowFocus() &&
      activity.getSystemService(PowerManager::class.java).isInteractive

    fun start() {
      if (!isForeground()) { finish("background"); return }
      if (!allowedUrl(url)) { finish("blocked_url"); return }
      if (!((width == 390 && height == 844) || (width == 1440 && height == 900))) { finish("invalid_size"); return }
      if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE) || !WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) { finish("profile_isolation_unavailable"); return }
      if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROCESS) || !WebViewCompat.isMultiProcessEnabled()) { finish("renderer_isolation_unavailable"); return }
      if (!WebViewFeature.isFeatureSupported(WebViewFeature.JS_INJECTION_IN_FRAME_AND_WORLD)) { finish("isolated_world_unavailable"); return }
      if (!CaptureNetworkGuards.supported()) { finish("capture_network_guard_unavailable"); return }
      val webView = createView()
      traceStartup("view_created")
      CaptureNetworkGuards.install(webView)
      traceStartup("guard_installed")
      configureSettings(webView)
      configureChrome(webView)
      configureNavigation(webView)
      measurements = CaptureMeasurements(webView)
      attach(webView)
      traceStartup("attached")
      handler.post(check)
      handler.postDelayed(timeout, 30000)
      if (CaptureNetworkGuards.verified()) {
        traceStartup("verified_cached")
        loadPage()
      }
      else {
        verifyingNetworkGuard = true
        handler.postDelayed(networkGuardDeadline, 5000)
        traceStartup("preflight_load_called")
        webView.loadUrl(CaptureNetworkGuards.PREFLIGHT_URL)
      }
    }

    private fun loadPage() {
      verifyingNetworkGuard = false
      handler.removeCallbacks(networkGuardDeadline)
      startupUnconfirmed = false
      clearProfile("before_navigation") { if (!finished) navigate(url) }
    }

    private fun failNetworkGuard() {
      CaptureNetworkGuards.reject()
      reportAvailability()
      finish("capture_network_guard_unverified")
    }

    private fun createView(): WebView {
      val store = ProfileStore.getInstance()
      val webView = CaptureWebView(activity)
      webView.tag = "nostuva-link-capture"
      view = webView
      val name = "nostuva-link-capture"
      WebViewCompat.setProfile(webView, name)
      val isolatedProfile = store.getOrCreateProfile(name)
      profile = isolatedProfile
      isolatedProfile.cookieManager.setAcceptCookie(false)
      isolatedProfile.serviceWorkerController.serviceWorkerWebSettings.apply {
        blockNetworkLoads = true
        allowContentAccess = false
        allowFileAccess = false
        cacheMode = WebSettings.LOAD_NO_CACHE
      }
      return webView
    }

    private fun configureSettings(webView: WebView) {
      webView.settings.apply {
        javaScriptEnabled = true
        domStorageEnabled = false
        databaseEnabled = false
        cacheMode = WebSettings.LOAD_NO_CACHE
        allowFileAccess = false
        allowContentAccess = false
        javaScriptCanOpenWindowsAutomatically = false
        setSupportMultipleWindows(true)
        setGeolocationEnabled(false)
        mediaPlaybackRequiresUserGesture = true
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        useWideViewPort = false
        loadWithOverviewMode = false
        if (width == 1440) userAgentString = userAgentString.replace("; wv", "").replace(Regex("Android[^)]*"), "X11; Linux x86_64").replace(" Mobile", "")
      }
    }

    private fun configureChrome(webView: WebView) {
      webView.setDownloadListener { _, _, _, _, _ -> finish("download_blocked") }
      webView.webChromeClient = object : WebChromeClient() {
        override fun onJsAlert(view: WebView, url: String, message: String, result: JsResult): Boolean { result.cancel(); return true }
        override fun onJsConfirm(view: WebView, url: String, message: String, result: JsResult): Boolean { result.cancel(); return true }
        override fun onJsPrompt(view: WebView, url: String, message: String, defaultValue: String, result: JsPromptResult): Boolean { result.cancel(); return true }
        override fun onJsBeforeUnload(view: WebView, url: String, message: String, result: JsResult): Boolean { result.cancel(); return true }
        override fun onCreateWindow(view: WebView, dialog: Boolean, gesture: Boolean, message: Message) = false
        override fun onPermissionRequest(request: PermissionRequest) { request.deny() }
        override fun onGeolocationPermissionsShowPrompt(origin: String, callback: GeolocationPermissions.Callback) { callback.invoke(origin, false, false) }
      }
    }

    private fun configureNavigation(webView: WebView) {
      webView.webViewClient = object : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
          tracePreflight(request.url.toString(), "override_request", "main=${request.isForMainFrame} redirect=${if (android.os.Build.VERSION.SDK_INT >= 24) request.isRedirect else "unavailable"} gesture=${request.hasGesture()} method=${request.method.take(16)}")
          if (request.isForMainFrame) navigate(request.url.toString(), "shouldOverrideUrlLoading.request", "main=${request.isForMainFrame} method=${request.method.take(16)}")
          return true
        }
        override fun shouldOverrideUrlLoading(view: WebView, url: String): Boolean {
          tracePreflight(url, "override_legacy")
          navigate(url, "shouldOverrideUrlLoading.legacy")
          return true
        }
        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
          tracePreflight(url, "page_started")
          if (sequence.started) { finish("page_changed"); return }
          navigation++
          measurements?.navigated()
          settling = false
          if (!allowedUrl(url)) {
            tracePreflight(url, "page_started_rejected", "predicate=allowed_url_false")
            finish("blocked_url")
          }
        }
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
          val requestContext = rejectionContext(request.url.toString(), "main=${request.isForMainFrame} method=${request.method.take(16)}")
          tracePreflight(request.url.toString(), "intercept_request", "main=${request.isForMainFrame} method=${request.method.take(16)}")
          if (!finished && verifyingNetworkGuard && request.isForMainFrame && request.method == "GET" && request.url.toString() == CaptureNetworkGuards.PREFLIGHT_URL) {
            Log.i("NostuvaLinkCapture", "preflight_intercepted main=true exact=true count=${preflightInterceptions.incrementAndGet()}")
            return WebResourceResponse("text/html", "utf-8", ByteArrayInputStream(CaptureNetworkGuards.PREFLIGHT_HTML.toByteArray(Charsets.UTF_8)))
          }
          var rejectedBy = "finished"
          if (!finished) {
            rejectedBy = "foreground"
            if (foreground === activity) {
              rejectedBy = "public_url_false"
              if (LinkCaptureNetwork.publicUrl(request.url.toString())) return null
            }
          }
          tracePreflight(request.url.toString(), "intercept_rejected", "predicate=$rejectedBy main=${request.isForMainFrame} method=${request.method.take(16)}")
          if (request.isForMainFrame) handler.post {
            Log.i("NostuvaLinkCapture", "preflight_diagnostic site=intercept predicate=$rejectedBy$requestContext")
            finish("private_address_blocked")
          }
          return WebResourceResponse("text/plain", "utf-8", ByteArrayInputStream(ByteArray(0)))
        }
        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
          if (request.isForMainFrame) {
            if (verifyingNetworkGuard) finish("capture_network_guard_inconclusive") else finish("load_failed")
          }
        }
        override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
          if (request.isForMainFrame) {
            if (verifyingNetworkGuard) finish("capture_network_guard_inconclusive") else finish("http_error")
          }
        }
        override fun onReceivedHttpAuthRequest(view: WebView, handler: HttpAuthHandler, host: String, realm: String) { handler.cancel() }
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean { finish("renderer_gone"); return true }
        override fun onPageFinished(view: WebView, url: String) {
          tracePreflight(url, "page_finished", "settling=$settling")
          if (finished || settling) return
          if (verifyingNetworkGuard) {
            if (url != CaptureNetworkGuards.PREFLIGHT_URL) {
              tracePreflight(url, "preflight_rejected", "predicate=wrong_finished_url")
              finish("capture_network_guard_inconclusive")
              return
            }
            CaptureNetworkGuards.inspect(view) { result ->
              if (!finished && verifyingNetworkGuard) {
                if (!isForeground()) finish("background")
                else when (CaptureNetworkGuards.accept(result)) {
                  true -> loadPage()
                  false -> failNetworkGuard()
                  null -> finish("capture_network_guard_inconclusive")
                }
              }
            }
            return
          }
          if (!allowedUrl(url)) { finish("blocked_url"); return }
          settling = true
          val expectedNavigation = navigation
          handler.postDelayed({ if (!finished && settling && navigation == expectedNavigation) snapshot() }, 1500)
        }
      }
    }

    private fun attach(webView: WebView) {
      webView.alpha = 0f
      webView.isFocusable = false
      webView.isFocusableInTouchMode = false
      webView.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
      (activity.window.decorView as ViewGroup).addView(webView)
      resize(webView)
    }

    private fun resize(webView: WebView) {
      val density = activity.resources.displayMetrics.density
      val nativeWidth = kotlin.math.ceil(width * density.toDouble()).toInt()
      val nativeHeight = kotlin.math.ceil(height * density.toDouble()).toInt()
      webView.layoutParams = FrameLayout.LayoutParams(nativeWidth, nativeHeight)
      webView.measure(View.MeasureSpec.makeMeasureSpec(nativeWidth, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(nativeHeight, View.MeasureSpec.EXACTLY))
      webView.layout(0, 0, nativeWidth, nativeHeight)
    }

    private fun traceStartup(step: String) {
      if (startupUnconfirmed) Log.i("NostuvaLinkCapture", "preflight_diagnostic startup step=$step phase=$verifyingNetworkGuard finished=$finished")
    }

    private fun addressContext(url: String): String {
      val exact = url == CaptureNetworkGuards.PREFLIGHT_URL
      val address = if (exact) "" else try {
        val parsed = URI(url)
        " scheme=${parsed.scheme?.take(16)} host=${parsed.host?.take(253)}"
      } catch (_: Exception) { " scheme=invalid host=invalid" }
      return "exact=$exact$address"
    }

    private fun rejectionContext(url: String, facts: String): String {
      if (!startupUnconfirmed) return ""
      return " request_startup=true phase=$verifyingNetworkGuard finished=$finished ${addressContext(url)} $facts"
    }

    private fun tracePreflight(url: String, event: String, facts: String = "") {
      if (!startupUnconfirmed || preflightDiagnostics.incrementAndGet() > 64) return
      Log.i("NostuvaLinkCapture", "preflight_diagnostic event=$event ${addressContext(url)} phase=$verifyingNetworkGuard finished=$finished $facts")
    }

    private fun navigate(url: String) { navigate(url, "loadPage") }

    private fun navigate(url: String, caller: String) { navigate(url, caller, "main=unknown method=unknown") }

    private fun navigate(url: String, caller: String, requestFacts: String) {
      if (sequence.started) { finish("page_changed"); return }
      val requestContext = rejectionContext(url, requestFacts)
      tracePreflight(url, "navigate_begin", "caller=$caller")
      val expectedNavigation = ++navigation
      settling = false
      if (!allowedUrl(url)) {
        tracePreflight(url, "navigate_rejected", "caller=$caller predicate=allowed_url_false")
        finish("blocked_url")
        return
      }
      resolver.execute {
        if (finished || foreground !== activity) {
          tracePreflight(url, "navigate_worker_dropped", "caller=$caller foreground=${foreground === activity}")
          return@execute
        }
        val permitted = LinkCaptureNetwork.publicUrl(url)
        tracePreflight(url, "navigate_public_url", "caller=$caller permitted=$permitted")
        handler.post {
          if (!finished && navigation == expectedNavigation) {
            if (!permitted) {
              Log.i("NostuvaLinkCapture", "preflight_diagnostic site=navigate caller=$caller predicate=public_url_false$requestContext")
              finish("private_address_blocked")
            }
            else if (!isForeground()) {
              tracePreflight(url, "navigate_rejected", "caller=$caller predicate=native_foreground_false")
              finish("background")
            }
            else view?.loadUrl(url)
          } else tracePreflight(url, "navigate_result_dropped", "caller=$caller stale=${navigation != expectedNavigation} foreground=${foreground === activity}")
        }
      }
    }

    private fun snapshot() {
      if (!isForeground()) { finish("background"); return }
      val webView = view ?: return
      val measurement = measurements ?: run { finish("isolated_world_unavailable"); return }
      val expectedNavigation = navigation
      measurement.read(completed = { encoded ->
        if (finished || navigation != expectedNavigation) return@read
        try {
          val geometry = JSONObject(org.json.JSONTokener(encoded).nextValue() as String)
          geometry.put("nativeWidth", webView.width).put("nativeHeight", webView.height)
          if (geometry.getInt("width") != width || geometry.getInt("height") != height) { finish("viewport_mismatch", geometry); return@read }
          val mime = geometry.getString("html").substringBefore(';').lowercase()
          if (mime != "text/html" && mime != "application/xhtml+xml") { finish("non_html"); return@read }
          if (!isForeground()) { finish("background"); return@read }
          val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
          try {
            val canvas = Canvas(bitmap)
            canvas.scale(width.toFloat() / webView.width, height.toFloat() / webView.height)
            webView.draw(canvas)
            val pixels = ByteArrayOutputStream().use { stream ->
              check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, stream))
              stream.toByteArray()
            }
            if (!sequence.append(pixels)) {
              resize(webView)
              handler.postDelayed({ if (!finished && navigation == expectedNavigation) snapshot() }, 1500)
              return@read
            }
            bytes = sequence.pixels(0)
          } finally { bitmap.recycle() }
          finish(null, geometry)
        } catch (_: Exception) { finish("snapshot_failed") }
      }, failed = { if (!finished && navigation == expectedNavigation) finish("measurement_failed") })
    }

    fun finish(error: String?, geometry: JSONObject? = null) {
      if (finished) return
      if (error == "background") reportAvailability()
      finished = true
      if (error != null) sequence.discard()
      handler.removeCallbacks(check)
      handler.removeCallbacks(timeout)
      handler.removeCallbacks(networkGuardDeadline)
      try { measurements?.close() } catch (error: Exception) { Log.w("NostuvaLinkCapture", "Could not remove measurement hooks", error) }
      measurements = null
      val webView = view
      view = null
      webView?.let {
        it.stopLoading()
        (it.parent as? ViewGroup)?.removeView(it)
        it.removeAllViews()
        it.destroy()
      }
      result = "{\"state\":\"cleaning\"}"
      if (cleanupFailed) complete("profile_cleanup_failed", null)
      else clearProfile("after_destroy") { complete(error, geometry) }
    }

    fun release() {
      releaseRequested = true
      sequence.discard()
      bytes?.fill(0)
      bytes = null
      finish("cancelled")
      if ((profile == null || cleanupFailed) && active === this) {
        active = null
        reportAvailability()
      }
    }

    private fun clearProfile(phase: String, onCleared: () -> Unit) {
      // Chromium cannot delete an instantiated profile until process exit, so reset the isolated profile around each capture.
      val isolated = profile
      if (isolated == null) { handler.post { onCleared() }; return }
      val started = android.os.SystemClock.elapsedRealtime()
      fun trace(stage: String) {
        Log.i("NostuvaLinkCapture", "profile_reset id=$id size=${width}x$height phase=$phase stage=$stage elapsed_ms=${android.os.SystemClock.elapsedRealtime()-started} main=${android.os.Looper.myLooper()===android.os.Looper.getMainLooper()} finished=$finished failed=$cleanupFailed")
      }
      trace("begin")
      resetGuard.run(
        operation = { done ->
          isolated.cookieManager.removeAllCookies {
            trace("cookies_callback")
            try { WebStorageCompat.deleteBrowsingData(isolated.webStorage, Runnable { trace("storage_callback"); done() }) }
            catch (error: Exception) { Log.w("NostuvaLinkCapture", "profile_reset storage exception", error); failProfileCleanup() }
          }
        },
        completed = onCleared,
        failed = { trace("deadline"); failProfileCleanup() },
      )
    }

    private fun failProfileCleanup() {
      resetGuard.cancel()
      cleanupFailed = true
      unavailable = true
      sequence.discard()
      reportAvailability()
      bytes?.fill(0)
      bytes = null
      if (finished) complete("profile_cleanup_failed", null)
      else finish("profile_cleanup_failed")
    }

    private fun complete(error: String?, geometry: JSONObject?) {
      profile = null
      if (releaseRequested) {
        if (active === this) active = null
        reportAvailability()
      }
      else if (error == null) result = JSONObject().put("state", "ready").put("geometry", geometry).toString()
      else { sequence.discard(); bytes?.fill(0); bytes = null; result = JSONObject().put("state", "failed").put("error", error).put("geometry", geometry).toString() }
    }

    fun pixels(role: Int): ByteArray? = if (finished && profile == null && !cleanupFailed) sequence.pixels(role) else null
  }
}
