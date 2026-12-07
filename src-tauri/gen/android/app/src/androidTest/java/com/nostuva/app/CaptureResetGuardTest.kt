package com.nostuva.app

import android.os.Handler
import android.os.Looper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

@RunWith(AndroidJUnit4::class)
class CaptureResetGuardTest {
  private val instrumentation = InstrumentationRegistry.getInstrumentation()

  @Test
  fun missingCallbackExpiresAndLateCallbackCannotSucceed() {
    val failed = CountDownLatch(1)
    val completed = AtomicInteger()
    var late: (() -> Unit)? = null
    instrumentation.runOnMainSync {
      CaptureResetGuard(Handler(Looper.getMainLooper()), 100).run(
        operation = { late = it },
        completed = { completed.incrementAndGet() },
        failed = { failed.countDown() },
      )
    }
    assertTrue(failed.await(3, TimeUnit.SECONDS))
    instrumentation.runOnMainSync { late?.invoke() }
    assertEquals(0, completed.get())
  }

  @Test
  fun aSupersededResetCannotCompleteTheNewSession() {
    val completed = AtomicInteger()
    val failed = AtomicInteger()
    instrumentation.runOnMainSync {
      val guard = CaptureResetGuard(Handler(Looper.getMainLooper()), 1000)
      var previous: (() -> Unit)? = null
      guard.run({ previous = it }, { completed.addAndGet(100) }, { failed.incrementAndGet() })
      guard.run({ done -> done(); done() }, { completed.incrementAndGet() }, { failed.incrementAndGet() })
      previous?.invoke()
      guard.cancel()
    }
    assertEquals(1, completed.get())
    assertEquals(0, failed.get())
  }
}
