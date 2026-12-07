package com.nostuva.app

import org.junit.Assert.*
import org.junit.Test

class BrowserDocumentTest {
  private fun ready(): BrowserDocument = BrowserDocument().apply {
    assertTrue(navigated("https://example.com/prepared"))
    assertTrue(settled(generation))
  }

  @Test fun aDifferentGenerationCannotCaptureThePreparedDocument() {
    val page = ready()
    assertFalse(page.beginCapture(0))
    assertTrue(page.beginCapture(1))
    assertFalse(page.beginCapture(1))
    assertNull(page.pixels(0))
    assertNull(page.pixels(1))
  }

  @Test fun navigationErasesTheFirstRoleAndRejectsTheLateSecondRole() {
    val page = ready()
    page.beginCapture(1)
    val first = byteArrayOf(1, 2)
    assertEquals(false, page.append(page.captureToken, 1, page.viewedUrl, first))
    assertTrue(page.navigated("https://example.com/next"))
    assertArrayEquals(byteArrayOf(0, 0), first)
    val late = byteArrayOf(3, 4)
    assertNull(page.append(1, 1, "https://example.com/prepared", late))
    assertArrayEquals(byteArrayOf(0, 0), late)
    assertNull(page.pixels(0))
    assertFalse(page.settled(1))
  }

  @Test fun backgroundRetainsThePageButDiscardsItsPartialPair() {
    val page = ready()
    page.beginCapture(1)
    val first = byteArrayOf(1)
    page.append(page.captureToken, 1, page.viewedUrl, first)
    page.pause()
    assertArrayEquals(byteArrayOf(0), first)
    assertEquals("https://example.com/prepared", page.viewedUrl)
    assertEquals(1L, page.generation)
    assertFalse(page.beginCapture(1))
    assertTrue(page.resume())
    assertFalse(page.resume())
    assertTrue(page.beginCapture(1))
    val late = byteArrayOf(9)
    assertNull(page.append(1, 1, page.viewedUrl, late))
    assertArrayEquals(byteArrayOf(0), late)
    assertEquals(false, page.append(page.captureToken, 1, page.viewedUrl, byteArrayOf(7)))
    assertEquals(true, page.append(page.captureToken, 1, page.viewedUrl, byteArrayOf(8)))
    assertArrayEquals(byteArrayOf(7), page.pixels(0))
    assertArrayEquals(byteArrayOf(8), page.pixels(1))
  }

  @Test fun aNativeUrlChangeWithoutItsNavigationCallbackCannotReturnPixels() {
    val page = ready()
    page.beginCapture(1)
    val bytes = byteArrayOf(1)
    assertNull(page.append(page.captureToken, 1, "https://example.com/prepared#changed", bytes))
    assertArrayEquals(byteArrayOf(0), bytes)
    assertNull(page.pixels(0))
  }

  @Test fun aPageCanFinishLoadingWhilePreparationIsPaused() {
    val page = BrowserDocument()
    assertTrue(page.navigated("https://example.com/prepared"))
    page.pause()
    assertTrue(page.settled(page.generation))
    assertFalse(page.loading)
    assertFalse(page.beginCapture(page.generation))
    assertTrue(page.resume())
    assertTrue(page.beginCapture(page.generation))
  }

  @Test fun releasingACopiedPairErasesItsBuffersAndAllowsAnotherPair() {
    val page = ready()
    assertTrue(page.beginCapture(1))
    val token = page.captureToken
    val phone = byteArrayOf(1)
    val desktop = byteArrayOf(2)
    assertEquals(false, page.append(token, 1, page.viewedUrl, phone))
    assertFalse(page.releaseCapture(token))
    assertEquals(true, page.append(token, 1, page.viewedUrl, desktop))
    val copiedPhone = page.pixels(0)!!.copyOf()
    val copiedDesktop = page.pixels(1)!!.copyOf()
    assertTrue(page.releaseCapture(token))
    assertFalse(page.capturing)
    assertArrayEquals(byteArrayOf(0), phone)
    assertArrayEquals(byteArrayOf(0), desktop)
    assertArrayEquals(byteArrayOf(1), copiedPhone)
    assertArrayEquals(byteArrayOf(2), copiedDesktop)
    assertNull(page.pixels(0))
    assertNull(page.pixels(1))
    assertTrue(page.beginCapture(1))
    assertFalse(page.releaseCapture(token))
    assertTrue(page.capturing)
  }

  @Test fun explicitCloseCannotBeReversedByResumeOrLateCallbacks() {
    val page = ready()
    page.pause()
    page.close()
    assertFalse(page.resume())
    assertFalse(page.navigated("https://example.com/reopened"))
    assertFalse(page.settled(1))
    assertFalse(page.beginCapture(1))
  }
}
