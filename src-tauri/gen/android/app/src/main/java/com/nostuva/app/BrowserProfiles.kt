package com.nostuva.app

import android.os.Handler
import android.os.Looper
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.Profile
import androidx.webkit.ProfileStore
import androidx.webkit.WebStorageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

internal object BrowserProfiles {
  private class Entry(val name: String, revision: Long) {
    val use = BrowserProfileUse(revision)
    val deadline = CaptureResetGuard(Handler(Looper.getMainLooper()), 10000)
  }

  internal class Lease internal constructor(
    private val identity: BrowserProfileIdentity,
    private val token: Long,
  ) {
    fun attach(view: WebView) {
      mainThread()
      val entry = entries[identity.uuid] ?: throw BrowserProfileException(BrowserProfileFailure.STALE)
      if (!entry.use.owns(token, identity.revision)) throw BrowserProfileException(BrowserProfileFailure.STALE)
      WebViewCompat.setProfile(view, entry.name)
    }

    fun releaseAfterViewsDestroyed() {
      mainThread()
      entries[identity.uuid]?.use?.release(token)
    }
  }

  private val entries = mutableMapOf<String, Entry>()
  private val handler = Handler(Looper.getMainLooper())

  private fun mainThread() {
    check(Looper.myLooper() === Looper.getMainLooper())
  }

  private fun entry(identity: BrowserProfileIdentity): Entry {
    mainThread()
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE) ||
      !WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) {
      throw BrowserProfileException(BrowserProfileFailure.UNSUPPORTED)
    }
    return entries.getOrPut(identity.uuid) { Entry(identity.name, identity.revision) }
  }

  fun acquire(identity: BrowserProfileIdentity): Lease {
    val entry = entry(identity)
    val token = entry.use.acquire(identity.revision)
    try {
      val profile = ProfileStore.getInstance().getOrCreateProfile(entry.name)
      profile.cookieManager.setAcceptCookie(true)
      profile.serviceWorkerController.serviceWorkerWebSettings.apply {
        blockNetworkLoads = true
        allowContentAccess = false
        allowFileAccess = false
        cacheMode = WebSettings.LOAD_NO_CACHE
      }
      return Lease(identity, token)
    } catch (_: Exception) {
      entry.use.release(token)
      entry.use.quarantine()
      throw BrowserProfileException(BrowserProfileFailure.CLEANUP_FAILED)
    }
  }

  fun deleteAll(identity: BrowserProfileIdentity, completed: (BrowserProfileFailure?) -> Unit) {
    erase(identity, completed) { profile, entry, token, done ->
      profile.cookieManager.removeAllCookies {
        handler.post {
          if (entry.use.erasing(token)) {
            try { WebStorageCompat.deleteBrowsingData(profile.webStorage, Runnable { done() }) }
            catch (_: Exception) { fail(entry, token, completed) }
          }
        }
      }
    }
  }

  fun deleteSite(identity: BrowserProfileIdentity, siteKey: String, scope: String, completed: (BrowserProfileFailure?) -> Unit) {
    mainThread()
    if (scope != "registrable_site") { completed(BrowserProfileFailure.UNSUPPORTED); return }
    if (!siteKey.matches(Regex("[a-z0-9](?:[a-z0-9.-]{0,251}[a-z0-9])?")) ||
      siteKey.split('.').any { it.isEmpty() || it.length > 63 }) {
      completed(BrowserProfileFailure.UNSUPPORTED)
      return
    }
    erase(identity, completed) { profile, _, _, done ->
      val actualSite = WebStorageCompat.deleteBrowsingDataForSite(profile.webStorage, siteKey, Runnable { handler.post { done() } })
      if (actualSite != siteKey) throw BrowserProfileException(BrowserProfileFailure.CLEANUP_FAILED)
    }
  }

  private fun fail(entry: Entry, token: Long, completed: (BrowserProfileFailure?) -> Unit) {
    if (!entry.use.finishErase(token, false)) return
    entry.deadline.cancel()
    completed(BrowserProfileFailure.CLEANUP_FAILED)
  }

  private fun erase(
    identity: BrowserProfileIdentity,
    completed: (BrowserProfileFailure?) -> Unit,
    operation: (Profile, Entry, Long, () -> Unit) -> Unit,
  ) {
    mainThread()
    val entry: Entry
    val token: Long
    try {
      entry = entry(identity)
      token = entry.use.beginErase(identity.revision)
    } catch (error: BrowserProfileException) { completed(error.failure); return }
    entry.deadline.run(
      operation = { done ->
        val profile = ProfileStore.getInstance().getOrCreateProfile(entry.name)
        operation(profile, entry, token, done)
      },
      completed = {
        if (entry.use.finishErase(token, true)) completed(null)
      },
      failed = { fail(entry, token, completed) },
    )
  }
}
