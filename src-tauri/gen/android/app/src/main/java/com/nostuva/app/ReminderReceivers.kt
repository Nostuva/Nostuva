package com.nostuva.app

import android.app.AlarmManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

class ReminderReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val id = intent.getIntExtra(ReminderAlarms.EXTRA_ID, Int.MIN_VALUE)
    if (id == Int.MIN_VALUE) return
    val alarm = ReminderAlarms.load(context, id) ?: return
    runCatching { ReminderAlarms.post(context, alarm) }
    ReminderAlarms.forget(context, id)
  }
}

class ReminderRestoreReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (intent.action == AlarmManager.ACTION_SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED) {
      ReminderAlarms.onExactAccessChanged(context)
    } else {
      ReminderAlarms.restoreAll(context)
    }
  }
}
