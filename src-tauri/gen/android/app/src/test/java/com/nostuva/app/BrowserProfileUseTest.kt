package com.nostuva.app

import org.junit.Assert.*
import org.junit.Test

class BrowserProfileUseTest {
  private fun refuses(expected: BrowserProfileFailure, operation: () -> Unit) {
    try { operation(); fail("Expected refusal") }
    catch (error: BrowserProfileException) { assertEquals(expected, error.failure) }
  }

  @Test fun theProviderNameUsesOnlyCanonicalUuidAndNeverRevisionOrDefault() {
    val uuid = "c51a3d95-4564-4b44-8f08-850036873276"
    val first = BrowserProfileIdentity(uuid, 0)
    assertEquals("nostuva-kept-$uuid", first.name)
    assertEquals(first.name, BrowserProfileIdentity(uuid, 42).name)
    for (invalid in listOf("Default", "nostuva-link-capture", uuid.uppercase(), "../$uuid", "1-1-1-1-1")) {
      assertThrows(IllegalArgumentException::class.java) { BrowserProfileIdentity(invalid, 0) }
    }
    assertThrows(IllegalArgumentException::class.java) { BrowserProfileIdentity(uuid, -1) }
    assertThrows(IllegalArgumentException::class.java) { BrowserProfileIdentity(uuid, 0x100000000L) }
  }

  @Test fun aLiveUseExcludesAnotherUseAndErasure() {
    val profile = BrowserProfileUse(0)
    val token = profile.acquire(0)
    refuses(BrowserProfileFailure.BUSY) { profile.acquire(0) }
    refuses(BrowserProfileFailure.BUSY) { profile.beginErase(1) }
    assertTrue(profile.owns(token, 0))
    assertEquals(0L, profile.revision)
  }

  @Test fun releaseIsIdempotentAndCannotReleaseANewerUse() {
    val profile = BrowserProfileUse(0)
    val old = profile.acquire(0)
    profile.release(old)
    profile.release(old)
    val current = profile.acquire(0)
    profile.release(old)
    assertTrue(profile.owns(current, 0))
    refuses(BrowserProfileFailure.BUSY) { profile.beginErase(1) }
  }

  @Test fun erasureAdvancesAuthorityAndRejectsOldUsers() {
    val profile = BrowserProfileUse(0)
    val erase = profile.beginErase(1)
    refuses(BrowserProfileFailure.BUSY) { profile.acquire(1) }
    assertTrue(profile.finishErase(erase, true))
    assertFalse(profile.finishErase(erase, true))
    refuses(BrowserProfileFailure.STALE) { profile.acquire(0) }
    refuses(BrowserProfileFailure.STALE) { profile.beginErase(0) }
    assertTrue(profile.owns(profile.acquire(1), 1))
  }

  @Test fun aTimedOutEraseCannotBeRevivedByALateCallbackOrNewRevision() {
    val profile = BrowserProfileUse(0)
    val erase = profile.beginErase(1)
    assertTrue(profile.finishErase(erase, false))
    assertTrue(profile.quarantined)
    assertFalse(profile.erasing(erase))
    assertFalse(profile.finishErase(erase, true))
    refuses(BrowserProfileFailure.CLEANUP_FAILED) { profile.acquire(1) }
    refuses(BrowserProfileFailure.CLEANUP_FAILED) { profile.beginErase(2) }
  }

  @Test fun anOldEraseCallbackCannotCompleteANewerErase() {
    val profile = BrowserProfileUse(0)
    val old = profile.beginErase(1)
    profile.finishErase(old, true)
    val current = profile.beginErase(2)
    assertFalse(profile.finishErase(old, false))
    assertTrue(profile.erasing(current))
    assertFalse(profile.quarantined)
    assertTrue(profile.finishErase(current, true))
  }

  @Test fun uncertainProviderSetupCannotBeReusedAfterRelease() {
    val profile = BrowserProfileUse(0)
    val token = profile.acquire(0)
    profile.quarantine()
    profile.release(token)
    assertFalse(profile.owns(token, 0))
    refuses(BrowserProfileFailure.CLEANUP_FAILED) { profile.acquire(0) }
    refuses(BrowserProfileFailure.CLEANUP_FAILED) { profile.beginErase(1) }
  }
}
