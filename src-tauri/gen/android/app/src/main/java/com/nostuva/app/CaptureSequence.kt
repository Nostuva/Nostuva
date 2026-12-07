package com.nostuva.app

internal data class CaptureViewport(val width: Int, val height: Int)

internal class CaptureSequence(private val viewports: List<CaptureViewport>) {
  private val images = mutableListOf<ByteArray>()
  private var discarded = false
  val viewport: CaptureViewport get() = viewports[images.size.coerceAtMost(viewports.lastIndex)]
  val started: Boolean get() = images.isNotEmpty()
  val complete: Boolean get() = !discarded && images.size == viewports.size

  @Synchronized fun append(bytes: ByteArray): Boolean {
    check(!discarded && !complete)
    images.add(bytes)
    return complete
  }

  @Synchronized fun pixels(index: Int): ByteArray? = if (complete) images.getOrNull(index) else null

  @Synchronized fun discard() {
    discarded = true
    images.forEach { it.fill(0) }
    images.clear()
  }

  companion object {
    fun single(width: Int, height: Int) = CaptureSequence(listOf(CaptureViewport(width, height)))
    fun pair() = CaptureSequence(listOf(CaptureViewport(390, 844), CaptureViewport(1440, 900)))
  }
}
