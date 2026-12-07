package com.nostuva.app

import android.content.Intent
import android.graphics.BitmapFactory
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import androidx.webkit.ProfileStore
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.net.ServerSocket
import java.util.Collections
import java.util.UUID
import java.util.concurrent.Executors

@RunWith(AndroidJUnit4::class)
class LinkCaptureTest {
  private val instrumentation = InstrumentationRegistry.getInstrumentation()
  private val networkEvidence = JSONObject()

  private class Site(private val redirectTo: String? = null) : AutoCloseable {
    val server = ServerSocket(0, 50, java.net.InetAddress.getByName("127.0.0.1"))
    val requests = Collections.synchronizedList(mutableListOf<Pair<String, List<String>>>())
    val accepts = java.util.concurrent.atomic.AtomicInteger()
    val sockets = Collections.synchronizedList(mutableListOf<java.net.Socket>())
    val executor = Executors.newCachedThreadPool()
    val base get() = "http://127.0.0.1:${server.localPort}"
    init {
      executor.submit {
        while (!server.isClosed) {
          try {
            val socket = server.accept()
            accepts.incrementAndGet()
            synchronized(sockets) { if (server.isClosed) socket.close() else sockets.add(socket) }
            if (socket.isClosed) continue
            executor.submit {
              socket.use {
                val reader = it.getInputStream().bufferedReader()
                val path = reader.readLine()?.split(" ")?.getOrNull(1) ?: return@use
                val headers = mutableListOf<String>()
                while (true) { val line = reader.readLine(); if (line.isNullOrEmpty()) break; headers.add(line) }
                requests.add(path to headers)
                val body = """<!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1"><style>body{margin:0;background:#247ba0;color:white;font:28px sans-serif}h1{margin:0;padding:32px;background:#ff9933}p{padding:24px}</style></head><body><h1>Nostuva native capture</h1><p>Readable page text at both sizes</p><script>document.cookie='captureCookie=secret; SameSite=Lax'; fetch('/probe?w='+innerWidth+'&h='+innerHeight+'&tauri='+typeof window.__TAURI_INTERNALS__+'&insets='+typeof window.NostuvaInsets+'&launch='+typeof window.NostuvaLaunch+'&documents='+typeof window.NostuvaDocuments); window.open('/popup');</script></body></html>"""
                val bytes = if (redirectTo == null) body.toByteArray() else ByteArray(0)
                val response = if (redirectTo == null) "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: ${bytes.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                  else "HTTP/1.1 302 Found\r\nLocation: $redirectTo\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                it.getOutputStream().write(response.toByteArray())
                it.getOutputStream().write(bytes)
              }
            }
          } catch (_: Exception) { break }
        }
      }
    }
    override fun close() {
      server.close()
      synchronized(sockets) { sockets.forEach { it.close() } }
      executor.shutdownNow()
      assertTrue(executor.awaitTermination(2, java.util.concurrent.TimeUnit.SECONDS))
    }
  }

  private fun activity(): MainActivity {
    var resumed: MainActivity? = null
    instrumentation.runOnMainSync {
      resumed = ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED).filterIsInstance<MainActivity>().firstOrNull()
      resumed?.let { LinkCapture.resume(it) }
    }
    resumed?.let { return it }
    val intent = Intent(instrumentation.targetContext, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    val activity = instrumentation.startActivitySync(intent) as MainActivity
    val deadline = System.currentTimeMillis() + 15000
    while (!activity.hasWindowFocus() && System.currentTimeMillis() < deadline) Thread.sleep(100)
    assertTrue(activity.hasWindowFocus())
    return activity
  }

  private fun capture(activity: MainActivity, url: String, width: Int, height: Int, loaded: ((android.webkit.WebView) -> Unit)? = null): ByteArray {
    val id = UUID.randomUUID().toString()
    try {
      LinkCapture.begin(activity, id, url, width, height)
      val deadline = System.currentTimeMillis() + 35000
      var status: JSONObject
      var inspected = false
      do {
        Thread.sleep(100)
        status = JSONObject(LinkCapture.status(id))
        if (!inspected && loaded != null) instrumentation.runOnMainSync {
          val view = activity.window.decorView.findViewWithTag<android.webkit.WebView>("nostuva-link-capture")
          if (view != null && view.progress == 100 && view.url?.startsWith("https://example.com/") == true) {
            inspected = true
            loaded(view)
          }
        }
      } while (status.getString("state") in listOf("loading", "missing", "cleaning") && System.currentTimeMillis() < deadline)
      assertEquals(status.toString(), "ready", status.getString("state"))
      if (loaded != null) assertTrue(inspected)
      assertEquals(width, status.getJSONObject("geometry").getInt("width"))
      assertEquals(height, status.getJSONObject("geometry").getInt("height"))
      assertFalse(status.getJSONObject("geometry").getBoolean("isolatedWorldBridgeAvailable"))
      return requireNotNull(LinkCapture.pixels(id)).clone()
    } finally { LinkCapture.cancel(id); instrumentation.waitForIdleSync() }
  }

  private fun bothSizesAreIsolatedAndHaveRealPixels() {
    val activity = activity()
    try {
      for ((width, height) in listOf(390 to 844, 1440 to 900)) {
        val bytes = capture(activity, "https://example.com/?nostuva-native=$width", width, height)
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
        try {
          assertEquals(width, bitmap.width)
          assertEquals(height, bitmap.height)
          val colors = mutableSetOf<Int>()
          for (x in 0 until width step 10) for (y in 0 until height step 10) colors.add(bitmap.getPixel(x, y))
          assertTrue(colors.size > 5)
        } finally { bitmap.recycle() }
        val directory = File(instrumentation.targetContext.cacheDir, "link-capture-evidence").apply { mkdirs() }
        File(directory, "android-$width.png").writeBytes(bytes)
        instrumentation.runOnMainSync {
          assertFalse(ProfileStore.getInstance().getOrCreateProfile("nostuva-link-capture").cookieManager.hasCookies())
        }
      }
    } finally { instrumentation.waitForIdleSync() }
  }

  private fun backgroundAndCancellationReleaseTheProfile() {
    val activity = activity()
    val id = UUID.randomUUID().toString()
    try {
      Site().use { site ->
        LinkCapture.begin(activity, id, "https://example.com/", 390, 844)
        instrumentation.waitForIdleSync()
        instrumentation.runOnMainSync { LinkCapture.pause(activity) }
        val deadline = System.currentTimeMillis() + 4000
        while (JSONObject(LinkCapture.status(id)).getString("state") == "cleaning" && System.currentTimeMillis() < deadline) Thread.sleep(20)
        assertEquals("background", JSONObject(LinkCapture.status(id)).getString("error"))
        assertNull(LinkCapture.pixels(id))
        instrumentation.runOnMainSync {
          assertFalse(ProfileStore.getInstance().getOrCreateProfile("nostuva-link-capture").cookieManager.hasCookies())
        }
      }
    } finally {
      LinkCapture.cancel(id)
      instrumentation.runOnMainSync { LinkCapture.resume(activity) }
    }
  }
  private fun privateAddressesAreRejectedBeforeAnyRequest() {
    val activity = activity()
    Site().use { site ->
      val id = UUID.randomUUID().toString()
      try {
        LinkCapture.begin(activity, id, "${site.base}/must-not-load", 390, 844)
        val deadline = System.currentTimeMillis() + 15000
        var status: JSONObject
        do { Thread.sleep(50); status = JSONObject(LinkCapture.status(id)) }
        while (status.getString("state") in listOf("missing", "loading", "cleaning") && System.currentTimeMillis() < deadline)
        assertEquals(status.toString(), "failed", status.getString("state"))
        assertEquals(status.toString(), "private_address_blocked", status.getString("error"))
        recordNetworkAdmission("initialPrivateUrl", site)
        assertEquals(0, site.accepts.get())
        assertTrue(site.requests.isEmpty())
        assertNull(LinkCapture.pixels(id))
      } finally { LinkCapture.cancel(id); instrumentation.waitForIdleSync() }
    }
  }

  private fun publicAddressPolicyMatchesTheSharedRanges() {
    for (address in listOf("0.1.2.3", "10.0.0.1", "100.64.0.1", "127.0.0.1", "169.254.1.1", "172.16.0.1", "192.0.0.9", "192.0.2.1", "192.88.99.1", "192.168.0.1", "198.18.0.1", "198.51.100.1", "203.0.113.1", "224.0.0.1", "240.0.0.1", "::1", "::", "fc00::1", "fe80::1", "64:ff9b::a00:1", "2001::1", "2001:db8::1", "2002::1", "3fff::1")) {
      assertFalse(address, LinkCaptureNetwork.publicAddress(java.net.InetAddress.getByName(address)))
    }
    for (address in listOf("1.1.1.1", "8.8.8.8", "100.128.0.1", "172.32.0.1", "192.0.1.1", "2606:4700:4700::1111", "2001:4860:4860::8888", "64:ff9b::808:808")) {
      assertTrue(address, LinkCaptureNetwork.publicAddress(java.net.InetAddress.getByName(address)))
    }
    assertFalse(LinkCaptureNetwork.publicUrl("http://localhost/"))
    assertFalse(LinkCaptureNetwork.publicUrl("http://test.localhost/"))
    assertFalse(LinkCaptureNetwork.publicUrl("http://[::ffff:8.8.8.8]/"))
  }

  private fun cookiesDoNotSurviveTheCaptureAndPopupsStayBlocked() {
    val activity = activity()
    for (index in 0..1) {
      val reply = java.util.concurrent.atomic.AtomicReference<String>()
      capture(activity, "https://example.com/?nostuva-cookie=$index", 390, 844) { view ->
        view.evaluateJavascript("(()=>{const oldCookie=document.cookie.includes('nostuvaCaptureTest=marker');document.cookie='nostuvaCaptureTest=marker; SameSite=Lax';return JSON.stringify({oldCookie,popup:window.open('https://example.com/?nostuva-popup')===null})})()") { reply.set(it) }
      }
      assertNotNull(reply.get())
      val value = JSONObject(org.json.JSONTokener(reply.get()).nextValue() as String)
      assertFalse(value.getBoolean("oldCookie"))
      assertTrue(value.getBoolean("popup"))
      assertTrue(activity.hasWindowFocus())
    }
  }

  private fun awaitResult(id: String): JSONObject {
    val deadline = System.currentTimeMillis() + 35000
    var status: JSONObject
    do { Thread.sleep(50); status = JSONObject(LinkCapture.status(id)) }
    while (status.getString("state") in listOf("missing", "loading", "cleaning") && System.currentTimeMillis() < deadline)
    return status
  }

  private fun topLevelRedirectToLoopbackIsRefusedAndConnectionsAreMeasured() {
    val activity = activity()
    Site().use { site ->
      val id = UUID.randomUUID().toString()
      try {
        LinkCapture.begin(activity, id, "https://example.com/?nostuva-redirect", 390, 844)
        val deadline = System.currentTimeMillis() + 25000
        var redirected = false
        while (!redirected && System.currentTimeMillis() < deadline) {
          instrumentation.runOnMainSync {
            val view = activity.window.decorView.findViewWithTag<android.webkit.WebView>("nostuva-link-capture")
            if (view != null && view.progress == 100 && view.url?.startsWith("https://example.com/") == true) {
              redirected = true
              view.evaluateJavascript("location.href='${site.base}/forbidden'", null)
            }
          }
          Thread.sleep(50)
        }
        assertTrue(redirected)
        val status = awaitResult(id)
        assertEquals(status.toString(), "private_address_blocked", status.getString("error"))
        Thread.sleep(250)
        recordNetworkAdmission("publicPageRedirectToPrivateUrl", site)
        assertEquals(0, site.accepts.get())
        assertTrue(site.requests.isEmpty())
        assertNull(LinkCapture.pixels(id))
      } finally { LinkCapture.cancel(id); instrumentation.waitForIdleSync() }
    }
  }

  private class PermittedSourceClient(private val delegate: android.webkit.WebViewClient, private val source: String) : android.webkit.WebViewClient() {
    override fun shouldInterceptRequest(view: android.webkit.WebView, request: android.webkit.WebResourceRequest): android.webkit.WebResourceResponse? =
      if (request.isForMainFrame && request.url.toString() == source) null else delegate.shouldInterceptRequest(view, request)
    override fun shouldOverrideUrlLoading(view: android.webkit.WebView, request: android.webkit.WebResourceRequest) = delegate.shouldOverrideUrlLoading(view, request)
    override fun shouldOverrideUrlLoading(view: android.webkit.WebView, url: String) = delegate.shouldOverrideUrlLoading(view, url)
    override fun onPageStarted(view: android.webkit.WebView, url: String, favicon: android.graphics.Bitmap?) = delegate.onPageStarted(view, url, favicon)
    override fun onPageFinished(view: android.webkit.WebView, url: String) = delegate.onPageFinished(view, url)
    override fun onReceivedError(view: android.webkit.WebView, request: android.webkit.WebResourceRequest, error: android.webkit.WebResourceError) = delegate.onReceivedError(view, request, error)
    override fun onReceivedHttpError(view: android.webkit.WebView, request: android.webkit.WebResourceRequest, response: android.webkit.WebResourceResponse) = delegate.onReceivedHttpError(view, request, response)
    override fun onReceivedHttpAuthRequest(view: android.webkit.WebView, handler: android.webkit.HttpAuthHandler, host: String, realm: String) = delegate.onReceivedHttpAuthRequest(view, handler, host, realm)
    override fun onRenderProcessGone(view: android.webkit.WebView, detail: android.webkit.RenderProcessGoneDetail) = delegate.onRenderProcessGone(view, detail)
  }

  private fun assertEveryProductionCallbackIsForwarded(delegate: android.webkit.WebViewClient, wrapper: PermittedSourceClient) {
    val base = android.webkit.WebViewClient::class.java.methods
    for (method in delegate.javaClass.declaredMethods) {
      if (base.any { it.name == method.name && it.parameterTypes.contentEquals(method.parameterTypes) }) {
        assertNotNull(wrapper.javaClass.getDeclaredMethod(method.name, *method.parameterTypes))
      }
    }
  }

  private fun permittedHttpRedirectToLoopbackIsRefusedBeforeConnecting() {
    val activity = activity()
    Site().use { target ->
      Site("${target.base}/forbidden-http302").use { source ->
        val id = UUID.randomUUID().toString()
        val fixture = "${source.base}/fixture302"
        try {
          LinkCapture.begin(activity, id, "https://example.com/?nostuva-http302", 390, 844)
          val deadline = System.currentTimeMillis() + 25000
          var loaded = false
          while (!loaded && System.currentTimeMillis() < deadline) {
            instrumentation.runOnMainSync {
              val view = activity.window.decorView.findViewWithTag<android.webkit.WebView>("nostuva-link-capture")
              if (view != null && view.progress == 100 && view.url?.startsWith("https://example.com/") == true) {
                val delegate = androidx.webkit.WebViewCompat.getWebViewClient(view)
                val wrapper = PermittedSourceClient(delegate, fixture)
                assertEveryProductionCallbackIsForwarded(delegate, wrapper)
                view.webViewClient = wrapper
                loaded = true
                view.loadUrl(fixture)
              }
            }
            Thread.sleep(50)
          }
          assertTrue(loaded)
          val status = awaitResult(id)
          Thread.sleep(250)
          recordNetworkAdmission("testPermittedLocalSource302Origin", source)
          recordNetworkAdmission("testPermittedLocalSource302ToPrivate", target)
          assertEquals(status.toString(), "private_address_blocked", status.getString("error"))
          assertTrue(source.accepts.get() >= 1)
          assertEquals(1, source.requests.size)
          assertEquals("/fixture302", source.requests.single().first)
          assertEquals(0, target.accepts.get())
          assertTrue(target.requests.isEmpty())
          assertNull(LinkCapture.pixels(id))
        } finally { LinkCapture.cancel(id); instrumentation.waitForIdleSync() }
      }
    }
  }

  private fun recordNetworkAdmission(name: String, site: Site) {
    networkEvidence.put(name, JSONObject().put("tcpAccepts", site.accepts.get()).put("httpRequests", site.requests.size))
    val directory = File(instrumentation.targetContext.cacheDir, "link-capture-evidence").apply { mkdirs() }
    File(directory, "android-network-admission.json").writeText(networkEvidence.toString(2))
  }

  private fun downloadsReturnNoPixels() {
    val activity = activity()
    val id = UUID.randomUUID().toString()
    try {
      LinkCapture.begin(activity, id, "https://httpbin.org/response-headers?Content-Type=application%2Foctet-stream&Content-Disposition=attachment%3B%20filename%3Dnostuva-test.bin", 390, 844)
      val status = awaitResult(id)
      assertEquals(status.toString(), "download_blocked", status.getString("error"))
      assertNull(LinkCapture.pixels(id))
    } finally { LinkCapture.cancel(id); instrumentation.waitForIdleSync() }
  }

  private fun javascriptDialogsNeverTakeFocus() {
    val activity = activity()
    val reply = java.util.concurrent.atomic.AtomicReference<String>()
    capture(activity, "https://example.com/?nostuva-dialogs", 390, 844) { view ->
      view.evaluateJavascript("(()=>{alert('untrusted alert');const confirmation=confirm('untrusted confirm');const promptValue=prompt('untrusted prompt','');window.onbeforeunload=()=> 'untrusted leave';return JSON.stringify({confirmation,promptValue})})()") { reply.set(it) }
      assertTrue(activity.hasWindowFocus())
      if (android.os.Build.VERSION.SDK_INT >= 29) {
        fun webViews(node: android.view.View): List<android.webkit.WebView> =
          if (node is android.webkit.WebView) listOf(node)
          else if (node is android.view.ViewGroup) (0 until node.childCount).flatMap { webViews(node.getChildAt(it)) }
          else emptyList()
        val main = webViews(activity.window.decorView).first { it !== view }
        assertNotNull(main.webViewRenderProcess)
        assertNotNull(view.webViewRenderProcess)
        assertNotEquals(main.webViewRenderProcess, view.webViewRenderProcess)
      }
    }
    val value = JSONObject(org.json.JSONTokener(requireNotNull(reply.get())).nextValue() as String)
    assertFalse(value.getBoolean("confirmation"))
    assertTrue(value.isNull("promptValue"))
    assertTrue(activity.hasWindowFocus())
  }

  private fun overlappingRequestsFailFastAndExplicitCancellationCleansUp() {
    val activity = activity()
    val first = UUID.randomUUID().toString()
    val second = UUID.randomUUID().toString()
    try {
      LinkCapture.begin(activity, first, "https://example.com/?nostuva-cancel", 390, 844)
      LinkCapture.begin(activity, second, "https://example.com/?nostuva-busy", 390, 844)
      val status = awaitResult(second)
      assertEquals(status.toString(), "busy", status.getString("error"))
      LinkCapture.cancel(first)
      val deadline = System.currentTimeMillis() + 10000
      while (JSONObject(LinkCapture.status(first)).getString("state") != "missing" && System.currentTimeMillis() < deadline) Thread.sleep(20)
      assertEquals("missing", JSONObject(LinkCapture.status(first)).getString("state"))
    } finally { LinkCapture.cancel(first); LinkCapture.cancel(second); instrumentation.waitForIdleSync() }
  }

  private fun pagePermissionsNeverShowUi() {
    val activity = activity()
    val reply = java.util.concurrent.atomic.AtomicReference<String>()
    capture(activity, "https://example.com/?nostuva-permissions", 390, 844) { view ->
      val script = """(()=>{const check=(run)=>Promise.race([Promise.resolve().then(run).then(value=>{value?.getTracks?.().forEach(track=>track.stop());return 'allowed'},()=>'denied'),new Promise(resolve=>setTimeout(()=>resolve('pending'),600))]);Promise.all([navigator.mediaDevices?.getUserMedia?check(()=>navigator.mediaDevices.getUserMedia({audio:true,video:true})):'unsupported',navigator.geolocation?check(()=>new Promise((resolve,reject)=>navigator.geolocation.getCurrentPosition(resolve,reject,{timeout:500}))):'unsupported',typeof Notification==='function'?Notification.requestPermission().then(value=>value==='granted'?'allowed':'denied'):'unsupported',navigator.clipboard?.readText?check(()=>navigator.clipboard.readText()):'unsupported',navigator.clipboard?.writeText?check(()=>navigator.clipboard.writeText('untrusted capture marker')):'unsupported']).then(results=>{document.documentElement.dataset.capturePermissions=JSON.stringify(results)})})()"""
      view.evaluateJavascript(script, null)
      val handler = android.os.Handler(android.os.Looper.getMainLooper())
      val read = object : Runnable {
        override fun run() {
          view.evaluateJavascript("document.documentElement.dataset.capturePermissions ?? null") { value ->
            if (value == "null") handler.postDelayed(this, 50) else reply.set(value)
          }
        }
      }
      handler.postDelayed(read, 100)
    }
    val values = org.json.JSONArray(org.json.JSONTokener(requireNotNull(reply.get())).nextValue() as String)
    assertEquals(5, values.length())
    for (index in 0 until values.length()) assertTrue(values.toString(), values.getString(index) in listOf("denied", "unsupported"))
    assertTrue(activity.hasWindowFocus())
  }

  private fun hostilePageCannotBorrowEvaluationActivation() {
    val activity = activity()
    val clipboard = activity.getSystemService(android.content.ClipboardManager::class.java)
    val marker = "nostuva-capture-baseline-${UUID.randomUUID()}"
    instrumentation.runOnMainSync { clipboard.setPrimaryClip(android.content.ClipData.newPlainText("Nostuva test", marker)) }
    val observed = java.util.concurrent.atomic.AtomicReference<JSONObject>()
    try {
      capture(activity, "https://example.com/?nostuva-hostile-evaluation", 390, 844) { view ->
        val world = androidx.webkit.WebViewCompat.getExecutionWorld(view, "nostuva-hostile-test-observer")
        androidx.webkit.WebViewCompat.addWebMessageListener(view, "CaptureHostileEvidence", setOf("*"), world) { _, message, _, mainFrame, _ ->
          if (mainFrame && message.type == androidx.webkit.WebMessageCompat.TYPE_STRING) observed.set(JSONObject(message.data!!))
        }
        androidx.webkit.WebViewCompat.addJavaScriptOnEvent(
          view,
          "setInterval(()=>CaptureHostileEvidence.postMessage(JSON.stringify({attempts:Number(document.documentElement.dataset.captureAttacks||0),bridge:document.documentElement.dataset.captureBridge,appBridges:JSON.parse(document.documentElement.dataset.captureAppBridges||'[]')})),50)",
          androidx.webkit.WebViewCompat.INJECTION_EVENT_DOCUMENT_END,
          setOf("*"),
          world,
        )
        val hostile = """(()=>{
          const root=document.documentElement;
          root.dataset.captureBridge=typeof window.NostuvaCaptureMeasurements;
          root.dataset.captureAppBridges=JSON.stringify(['__TAURI_INTERNALS__','NostuvaInsets','NostuvaLaunch','NostuvaDocuments','NostuvaMediaLocation'].map(name=>typeof window[name]));
          window.NostuvaCaptureMeasurements?.postMessage('ready');
          const box=document.createElement('textarea');box.value='hostile-capture-clipboard';box.style.cssText='position:fixed;left:-9999px';document.body.append(box);
          const attempt=()=>{root.dataset.captureAttacks=String(Number(root.dataset.captureAttacks||0)+1);navigator.clipboard?.writeText('hostile-capture-clipboard').catch(()=>{});try{box.select();document.execCommand('copy')}catch{};window.open('https://example.com/?forbidden-popup')};
          new MutationObserver(attempt).observe(root,{attributes:true,attributeFilter:['data-hostile-tick']});
          setInterval(()=>root.toggleAttribute('data-hostile-tick'),10);
          const stringify=JSON.stringify;JSON.stringify=function(...values){attempt();return stringify.apply(this,values)};
          for(const name of ['innerWidth','innerHeight','devicePixelRatio'])Object.defineProperty(window,name,{get(){attempt();return 1},configurable:true});
          Object.defineProperty(document,'contentType',{get(){attempt();return 'application/pdf'},configurable:true});
        })()"""
        androidx.webkit.WebViewCompat.addJavaScriptOnEvent(
          view, hostile, androidx.webkit.WebViewCompat.INJECTION_EVENT_DOCUMENT_END, setOf("*"),
          androidx.webkit.WebViewCompat.getExecutionWorld(view, androidx.webkit.JavaScriptExecutionWorld.PAGE_WORLD_NAME),
        )
        view.reload()
      }
      assertTrue(requireNotNull(observed.get()).getInt("attempts") > 0)
      assertEquals("undefined", requireNotNull(observed.get()).getString("bridge"))
      val bridges = requireNotNull(observed.get()).getJSONArray("appBridges")
      assertEquals(5, bridges.length())
      for (index in 0 until bridges.length()) assertEquals("undefined", bridges.getString(index))
      instrumentation.runOnMainSync {
        assertEquals(marker, clipboard.primaryClip?.getItemAt(0)?.text?.toString())
        assertTrue(activity.hasWindowFocus())
      }
    } finally { instrumentation.runOnMainSync { clipboard.setPrimaryClip(android.content.ClipData.newPlainText("Nostuva test", "")) } }
  }

  @Test
  fun nativeCaptureAcceptance() {
    publicAddressPolicyMatchesTheSharedRanges()
    privateAddressesAreRejectedBeforeAnyRequest()
    bothSizesAreIsolatedAndHaveRealPixels()
    cookiesDoNotSurviveTheCaptureAndPopupsStayBlocked()
    topLevelRedirectToLoopbackIsRefusedAndConnectionsAreMeasured()
    permittedHttpRedirectToLoopbackIsRefusedBeforeConnecting()
    downloadsReturnNoPixels()
    javascriptDialogsNeverTakeFocus()
    pagePermissionsNeverShowUi()
    hostilePageCannotBorrowEvaluationActivation()
    overlappingRequestsFailFastAndExplicitCancellationCleansUp()
    backgroundAndCancellationReleaseTheProfile()
  }
}
