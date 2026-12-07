package com.nostuva.app

import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

@RunWith(AndroidJUnit4::class)
class DocumentFilesTest {
  @Test
  fun detachingTheProviderDescriptorPublishesZeroBeforeTheWrite() {
    val file = File.createTempFile("document-detach-", ".pdf", InstrumentationRegistry.getInstrumentation().targetContext.cacheDir)
    try {
      val closed = CountDownLatch(1)
      val reported = AtomicLong(-1)
      val provider = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_TRUNCATE, Handler(Looper.getMainLooper())) {
        reported.set(file.length())
        closed.countDown()
      }
      val raw = provider.detachFd()
      assertTrue(closed.await(5, TimeUnit.SECONDS))
      assertEquals(0, reported.get())
      ParcelFileDescriptor.AutoCloseOutputStream(ParcelFileDescriptor.adoptFd(raw)).use { it.write(ByteArray(131072) { 37 }) }
      assertEquals(131072, file.length())
      assertEquals(0, reported.get())
    } finally { file.delete() }
  }

  @Test
  fun productionLeasePublishesTheCompletedLengthOnlyAfterFinish() {
    val file = File.createTempFile("document-finish-", ".pdf", InstrumentationRegistry.getInstrumentation().targetContext.cacheDir)
    var token = 0L
    try {
      val closed = CountDownLatch(1)
      val reported = AtomicLong(-1)
      val provider = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_TRUNCATE, Handler(Looper.getMainLooper())) {
        reported.set(file.length())
        closed.countDown()
      }
      val opened = JSONObject(DocumentFiles.retain(provider, provider, 0, -1, true))
      token = opened.getLong("token")
      assertEquals(1, closed.count)
      ParcelFileDescriptor.AutoCloseOutputStream(ParcelFileDescriptor.adoptFd(opened.getInt("fd"))).use { it.write(ByteArray(131072) { 37 }) }
      assertEquals(1, closed.count)
      assertNull(DocumentFiles.finish(token, true))
      token = 0L
      assertTrue(closed.await(5, TimeUnit.SECONDS))
      assertEquals(131072, reported.get())
    } finally {
      if (token != 0L) DocumentFiles.finish(token, false)
      file.delete()
    }
  }
}
