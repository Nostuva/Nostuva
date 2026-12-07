package com.nostuva.app

internal class BrowserDocument {
  var generation = 0L
    private set
  var viewedUrl = ""
    private set
  var loading = true
    private set
  var paused = false
    private set
  var closed = false
    private set
  private var captureGeneration: Long? = null
  var captureToken = 0L
    private set
  private var sequence = CaptureSequence.pair()

  val capturing: Boolean get() = captureGeneration != null
  val viewport: CaptureViewport get() = sequence.viewport

  fun navigated(url: String): Boolean {
    if (closed || generation == 0xffffffffL) { close(); return false }
    discard()
    generation++
    viewedUrl = url
    loading = true
    return true
  }

  fun settled(expected: Long): Boolean {
    if (closed || generation != expected) return false
    loading = false
    return true
  }

  fun beginCapture(expected: Long): Boolean {
    if (closed || paused || loading || capturing || generation != expected || viewedUrl.isEmpty() || captureToken == Long.MAX_VALUE) return false
    sequence = CaptureSequence.pair()
    captureToken++
    captureGeneration = expected
    return true
  }

  fun accepts(token: Long, expected: Long, url: String): Boolean =
    !closed && !paused && !loading && captureToken == token && captureGeneration == expected && generation == expected && viewedUrl == url

  fun append(token: Long, expected: Long, url: String, bytes: ByteArray): Boolean? {
    if (captureToken != token || captureGeneration == null) { bytes.fill(0); return null }
    if (!accepts(token, expected, url)) { bytes.fill(0); discard(); return null }
    return sequence.append(bytes)
  }

  fun pixels(role: Int): ByteArray? = if (closed || paused) null else sequence.pixels(role)

  fun releaseCapture(token: Long): Boolean {
    if (captureToken != token || !sequence.complete) return false
    discard()
    return true
  }

  fun pause() { if (!closed) { paused = true; discard() } }

  fun resume(): Boolean {
    if (closed || !paused) return false
    paused = false
    return true
  }

  fun discard() { sequence.discard(); captureGeneration = null }

  fun close() { closed = true; discard() }
}
