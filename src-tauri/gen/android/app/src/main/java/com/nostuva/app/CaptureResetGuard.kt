package com.nostuva.app

import android.os.Handler

internal class CaptureResetGuard(private val handler: Handler, private val timeoutMs: Long) {
  private var generation = 0
  private var deadline: Runnable? = null

  fun cancel() {
    generation += 1
    deadline?.let { handler.removeCallbacks(it) }
    deadline = null
  }

  fun run(operation: (() -> Unit) -> Unit, completed: () -> Unit, failed: () -> Unit) {
    deadline?.let { handler.removeCallbacks(it) }
    val expectedGeneration = ++generation
    val timeout = Runnable {
      if (expectedGeneration == generation) {
        generation += 1
        deadline = null
        failed()
      }
    }
    deadline = timeout
    handler.postDelayed(timeout, timeoutMs)
    try {
      operation {
        if (expectedGeneration == generation) {
          generation += 1
          handler.removeCallbacks(timeout)
          deadline = null
          completed()
        }
      }
    } catch (_: Exception) { timeout.run() }
  }
}
