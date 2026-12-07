package com.nostuva.app

import org.junit.Assert.*
import org.junit.Test

class CaptureSequenceTest {
  @Test fun thePairIsInvisibleUntilBothRolesAreReady() {
    val sequence = CaptureSequence.pair()
    assertEquals(CaptureViewport(390, 844), sequence.viewport)
    assertFalse(sequence.append(byteArrayOf(1, 2)))
    assertNull(sequence.pixels(0))
    assertNull(sequence.pixels(1))
    assertEquals(CaptureViewport(1440, 900), sequence.viewport)
    assertTrue(sequence.append(byteArrayOf(3, 4)))
    assertArrayEquals(byteArrayOf(1, 2), sequence.pixels(0))
    assertArrayEquals(byteArrayOf(3, 4), sequence.pixels(1))
    assertNull(sequence.pixels(2))
  }

  @Test fun cancellationOrSecondRoleFailureErasesTheFirstRole() {
    val sequence = CaptureSequence.pair()
    val first = byteArrayOf(1, 2)
    sequence.append(first)
    sequence.discard()
    assertArrayEquals(byteArrayOf(0, 0), first)
    assertNull(sequence.pixels(0))
    assertFalse(sequence.complete)
    assertThrows(IllegalStateException::class.java) { sequence.append(byteArrayOf(3)) }
  }

  @Test fun releasingACompletedPairErasesBothNativeBuffers() {
    val sequence = CaptureSequence.pair()
    val first = byteArrayOf(1, 2)
    val second = byteArrayOf(3, 4)
    sequence.append(first)
    sequence.append(second)
    sequence.discard()
    sequence.discard()
    assertArrayEquals(byteArrayOf(0, 0), first)
    assertArrayEquals(byteArrayOf(0, 0), second)
    assertNull(sequence.pixels(0))
    assertNull(sequence.pixels(1))
  }

  @Test fun theSingleRoleHarnessUsesTheSameAtomicBufferOwner() {
    val sequence = CaptureSequence.single(1440, 900)
    assertEquals(CaptureViewport(1440, 900), sequence.viewport)
    assertTrue(sequence.append(byteArrayOf(7)))
    assertArrayEquals(byteArrayOf(7), sequence.pixels(0))
    assertThrows(IllegalStateException::class.java) { sequence.append(byteArrayOf(8)) }
  }
}
