package com.nostuva.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReminderAlarmPermissionTest {
  @Test
  fun firstDeniedReminderCommitsBeforeClaiming() {
    var asked = false
    val claimed = ReminderAlarmPermission.claimPrompt(false, asked, true) { asked = true }
    assertTrue(claimed)
    assertTrue(asked)
  }

  @Test
  fun aPersistedDeclineOrDismissalDoesNotAskAgain() {
    var asked = false
    var writes = 0
    repeat(3) {
      ReminderAlarmPermission.claimPrompt(false, asked, true) {
        asked = true
        writes++
      }
    }
    assertEquals(1, writes)
  }

  @Test
  fun allowedOrAlreadyAskedOrNoRemindersNeverConsumeAPrompt() {
    for (allowed in listOf(false, true)) {
      for (asked in listOf(false, true)) {
        for (hasReminders in listOf(false, true)) {
          if (!allowed && !asked && hasReminders) continue
          assertFalse(ReminderAlarmPermission.claimPrompt(allowed, asked, hasReminders) {
            error("An unnecessary prompt was remembered")
          })
        }
      }
    }
  }

  @Test(expected = IllegalStateException::class)
  fun failedPersistenceDoesNotClaimAPrompt() {
    ReminderAlarmPermission.claimPrompt(false, false, true) {
      error("The preference could not be written")
    }
  }
}
