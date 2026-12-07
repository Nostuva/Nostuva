package com.nostuva.app

import java.util.UUID

internal enum class BrowserProfileFailure { BUSY, STALE, UNSUPPORTED, CLEANUP_FAILED }

internal class BrowserProfileException(val failure: BrowserProfileFailure) : RuntimeException(failure.name)

internal data class BrowserProfileIdentity(val uuid: String, val revision: Long) {
  init {
    require(revision in 0..0xffffffffL)
    require(uuid.length == 36 && UUID.fromString(uuid).toString() == uuid)
  }

  val name: String get() = "nostuva-kept-$uuid"
}

internal class BrowserProfileUse(initialRevision: Long) {
  init { require(initialRevision in 0..0xffffffffL) }
  var revision = initialRevision
    private set
  var quarantined = false
    private set
  private var nextToken = 0L
  private var useToken: Long? = null
  private var eraseToken: Long? = null

  private fun available() {
    if (quarantined) throw BrowserProfileException(BrowserProfileFailure.CLEANUP_FAILED)
    if (useToken != null || eraseToken != null) throw BrowserProfileException(BrowserProfileFailure.BUSY)
  }

  private fun token(): Long {
    if (nextToken == Long.MAX_VALUE) {
      quarantined = true
      throw BrowserProfileException(BrowserProfileFailure.CLEANUP_FAILED)
    }
    return ++nextToken
  }

  fun acquire(expectedRevision: Long): Long {
    available()
    if (expectedRevision != revision) throw BrowserProfileException(BrowserProfileFailure.STALE)
    return token().also { useToken = it }
  }

  fun owns(token: Long, expectedRevision: Long): Boolean =
    !quarantined && useToken == token && revision == expectedRevision

  fun release(token: Long) {
    if (useToken == token) useToken = null
  }

  fun beginErase(newRevision: Long): Long {
    require(newRevision in 0..0xffffffffL)
    available()
    if (newRevision < revision) throw BrowserProfileException(BrowserProfileFailure.STALE)
    revision = newRevision
    return token().also { eraseToken = it }
  }

  fun erasing(token: Long): Boolean = !quarantined && eraseToken == token

  fun finishErase(token: Long, succeeded: Boolean): Boolean {
    if (!erasing(token)) return false
    eraseToken = null
    if (!succeeded) quarantined = true
    return true
  }

  fun quarantine() { quarantined = true }
}
