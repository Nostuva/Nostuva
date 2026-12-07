package com.nostuva.app

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner

object ReminderAlarmPermission {
  private const val PREFERENCES = "nostuva_reminder_alarms"
  private const val ASKED = "exact_alarm_prompted"
  private const val TAG = "NostuvaReminderPermission"
  private var observing = false

  fun claimPrompt(
    allowed: Boolean,
    asked: Boolean,
    hasReminders: Boolean,
    rememberAsked: () -> Unit,
  ): Boolean {
    if (allowed || asked || !hasReminders) return false
    rememberAsked()
    return true
  }

  fun observe(context: Context) {
    val application = context.applicationContext
    Handler(Looper.getMainLooper()).post {
      if (observing) return@post
      observing = true
      ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
        override fun onResume(owner: LifecycleOwner) {
          ReminderAlarms.onExactAccessChanged(application)
        }
      })
    }
  }

  fun request(context: Context, hasReminders: Boolean) {
    val activity = context as? Activity ?: error("Reminder permission needs an activity")
    activity.runOnUiThread {
      runCatching {
        if (activity.isFinishing || activity.isDestroyed) return@runCatching
        val preferences = activity.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
        val claimed = claimPrompt(
          ReminderAlarms.canScheduleExact(activity),
          preferences.getBoolean(ASKED, false),
          hasReminders,
        ) {
          check(preferences.edit().putBoolean(ASKED, true).commit()) {
            "Could not remember the alarm permission prompt"
          }
        }
        if (!claimed) return@runCatching
        AlertDialog.Builder(activity)
          .setMessage("To ring on time, Nostuva needs permission for alarms and reminders.")
          .setNegativeButton("Not now", null)
          .setPositiveButton("Open settings") { _, _ -> openSettings(activity) }
          .show()
        Log.i(TAG, "Showing the one-time alarm permission explanation")
      }.onFailure { Log.e(TAG, "Could not explain alarm permission", it) }
    }
  }

  private fun openSettings(activity: Activity) {
    runCatching {
      activity.startActivity(
        Intent(
          Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM,
          Uri.parse("package:${activity.packageName}"),
        ),
      )
    }.onFailure { Log.e(TAG, "Could not open Alarms & reminders settings", it) }
  }
}
