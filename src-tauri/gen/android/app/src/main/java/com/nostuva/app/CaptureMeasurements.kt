package com.nostuva.app

import android.webkit.WebView
import androidx.webkit.JavaScriptExecutionException
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewOutcomeReceiver

internal class CaptureMeasurements(private val view: WebView) {
  private val world = WebViewCompat.getExecutionWorld(view, "nostuva-capture-measurements")
  private var reply: JavaScriptReplyProxy? = null
  private var closed = false
  private var generation = 0
  private val script: androidx.webkit.ScriptHandler

  init {
    WebViewCompat.addWebMessageListener(view, "NostuvaCaptureMeasurements", setOf("*"), world) { _, message, origin, mainFrame, proxy ->
      if (!closed && mainFrame && origin.scheme in listOf("http", "https") && message.type == WebMessageCompat.TYPE_STRING && message.data == "ready") reply = proxy
    }
    script = WebViewCompat.addJavaScriptOnEvent(
      view,
      "NostuvaCaptureMeasurements.postMessage('ready')",
      WebViewCompat.INJECTION_EVENT_DOCUMENT_END,
      setOf("*"),
      world,
    )
  }

  fun navigated() { generation++; reply = null }

  fun read(completed: (String) -> Unit, failed: () -> Unit) {
    val current = reply
    val expectedGeneration = generation
    if (closed || current == null) { failed(); return }
    try { current.executeJavaScript(
      "JSON.stringify({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,html:document.contentType,isolatedWorldBridgeAvailable:['__TAURI_INTERNALS__','NostuvaInsets','NostuvaLaunch','NostuvaDocuments','NostuvaMediaLocation'].some(k=>typeof window[k]!=='undefined')})",
      object : WebViewOutcomeReceiver<String, JavaScriptExecutionException> {
        override fun onResult(value: String) { if (!closed && generation == expectedGeneration && reply === current) completed(value) }
        override fun onError(error: JavaScriptExecutionException) { if (!closed && generation == expectedGeneration && reply === current) failed() }
      },
    ) } catch (_: Exception) { failed() }
  }

  fun close() {
    closed = true
    reply = null
    script.remove()
    WebViewCompat.removeWebMessageListener(view, world, "NostuvaCaptureMeasurements")
  }
}
