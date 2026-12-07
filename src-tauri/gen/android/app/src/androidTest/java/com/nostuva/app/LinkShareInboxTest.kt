package com.nostuva.app

import android.content.ContextWrapper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
class LinkShareInboxTest {
  private fun withInbox(test: (ContextWrapper) -> Unit) {
    val base = InstrumentationRegistry.getInstrumentation().targetContext
    val directory = File(base.cacheDir, "link-inbox-test-${UUID.randomUUID()}").apply { mkdir() }
    val context = object : ContextWrapper(base) { override fun getFilesDir() = directory }
    try { test(context) } finally { directory.deleteRecursively() }
  }

  @Test
  fun acceptsOnlyOneHttpOrHttpsUrl() {
    assertEquals("https://example.com/path?q=one#two", LinkShareInbox.extractUrl("A page title\nhttps://example.com/path?q=one#two"))
    assertEquals("http://example.com/", LinkShareInbox.extractUrl("http://example.com/"))
    assertNull(LinkShareInbox.extractUrl("https://one.example/ https://two.example/"))
    for (url in listOf("file:///tmp/one", "javascript:alert(1)", "intent://example.com", "data:text/html,hi", "https://", "https://user:pass@example.com", "https://example.com:99999/", "https://example.com/" + "x".repeat(8192))) {
      assertNull(url, LinkShareInbox.extractUrl(url))
    }
  }

  @Test
  fun reopenRetainsTheSameIdUntilAcknowledged() = withInbox { context ->
    assertTrue(LinkShareInbox.save(context, "https://example.com/durable"))
    val first = JSONArray(LinkShareInbox.pending(context)).getJSONObject(0)
    assertEquals(first.toString(), JSONArray(LinkShareInbox.pending(context)).getJSONObject(0).toString())
    LinkShareInbox.acknowledge(context, "missing")
    assertEquals(1, JSONArray(LinkShareInbox.pending(context)).length())
    LinkShareInbox.acknowledge(context, first.getString("id"))
    assertEquals(0, JSONArray(LinkShareInbox.pending(context)).length())
  }

  @Test
  fun capacityNeverDiscardsAnAcceptedLink() = withInbox { context ->
    repeat(LinkShareInbox.CAPACITY) { assertTrue(LinkShareInbox.save(context, "https://example.com/$it")) }
    assertFalse(LinkShareInbox.save(context, "https://example.com/overflow"))
    assertTrue(LinkShareInbox.save(context, "https://example.com/0"))
    val entries = JSONArray(LinkShareInbox.pending(context))
    assertEquals(LinkShareInbox.CAPACITY, entries.length())
    assertEquals("https://example.com/0", entries.getJSONObject(0).getString("url"))
    LinkShareInbox.acknowledge(context, entries.getJSONObject(0).getString("id"))
    assertTrue(LinkShareInbox.save(context, "https://example.com/overflow"))
  }

  @Test
  fun concurrentRepeatedSharesHaveOneStableEntry() = withInbox { context ->
    val executor = Executors.newFixedThreadPool(4)
    try {
      val results = (0 until 24).map { executor.submit<Boolean> { LinkShareInbox.save(context, "https://example.com/repeated") } }
      results.forEach { assertTrue(it.get(20, TimeUnit.SECONDS)) }
      assertEquals(1, JSONArray(LinkShareInbox.pending(context)).length())
    } finally { executor.shutdownNow() }
  }
  @Test
  fun permanentlyFailedLinksKeepTheirUrlAndReleaseThePendingSlot() = withInbox { context ->
    repeat(LinkShareInbox.CAPACITY) { assertTrue(LinkShareInbox.save(context, "https://example.com/$it")) }
    val entry = JSONArray(LinkShareInbox.pending(context)).getJSONObject(0)
    LinkShareInbox.reject(context, entry.getString("id"), "Link not found or deleted")
    assertEquals(LinkShareInbox.CAPACITY - 1, JSONArray(LinkShareInbox.pending(context)).length())
    val failure = JSONArray(LinkShareInbox.failed(context)).getJSONObject(0)
    assertEquals(entry.getString("id"), failure.getString("id"))
    assertEquals(entry.getString("url"), failure.getString("url"))
    assertEquals("Link not found or deleted", failure.getString("reason"))
    assertTrue(LinkShareInbox.save(context, "https://example.com/recovered-capacity"))
  }
}
