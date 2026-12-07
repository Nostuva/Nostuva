package com.nostuva.app

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

data class ReminderAlarm(
  val id: Int,
  val fireAt: Long,
  val title: String,
  val body: String,
  val channel: String,
  val thumbnail: String?,
  val memoryId: String? = null,
) {
  fun toJson(): JSONObject =
    JSONObject()
      .put("id", id)
      .put("fireAt", fireAt)
      .put("title", title)
      .put("body", body)
      .put("channel", channel)
      .put("thumbnail", thumbnail ?: JSONObject.NULL)
      .put("memoryId", memoryId ?: JSONObject.NULL)

  companion object {
    fun fromJson(source: JSONObject) =
      ReminderAlarm(
        id = source.getInt("id"),
        fireAt = source.optLong("fireAt", 0L),
        title = source.optString("title", ""),
        body = source.optString("body", ""),
        channel = source.optString("channel", "reminders"),
        thumbnail = source.optString("thumbnail", "").ifEmpty { null },
        memoryId = source.optString("memoryId", "").takeUnless { it.isEmpty() || it == "null" },
      )
  }
}

object ReminderAlarms {
  const val ACTION_FIRE = "com.nostuva.app.REMINDER_FIRE"
  const val EXTRA_ID = "reminderId"
  const val EXTRA_MEMORY_ID = "nostuvaMemoryId"
  const val EXTRA_LAUNCH_REASON = "nostuvaLaunchReason"
  const val LAUNCH_REASON_REMINDER = "reminder"

  private const val STORE = "nostuva_reminder_store"
  private const val RESTORE_DELAY_MS = 15_000L
  private const val MAX_BITMAP_EDGE = 1024
  private var lastExactAccess: Boolean? = null

  private val CHANNEL_NAMES = mapOf("reminders" to "Reminders", "todo-reset" to "Todo resets")

  private fun store(context: Context) =
    context.applicationContext.getSharedPreferences(STORE, Context.MODE_PRIVATE)

  private fun alarmManager(context: Context) =
    context.applicationContext.getSystemService(Context.ALARM_SERVICE) as AlarmManager

  private fun firePending(context: Context, id: Int, flags: Int): PendingIntent? =
    PendingIntent.getBroadcast(
      context.applicationContext,
      id,
      Intent(context.applicationContext, ReminderReceiver::class.java)
        .setAction(ACTION_FIRE)
        .putExtra(EXTRA_ID, id),
      flags or PendingIntent.FLAG_IMMUTABLE,
    )

  private fun stored(context: Context): List<ReminderAlarm> =
    store(context).all.values.mapNotNull { value ->
      runCatching { ReminderAlarm.fromJson(JSONObject(value as String)) }.getOrNull()
    }

  @JvmStatic
  fun load(context: Context, id: Int): ReminderAlarm? =
    store(context).getString(id.toString(), null)?.let {
      runCatching { ReminderAlarm.fromJson(JSONObject(it)) }.getOrNull()
    }

  @JvmStatic
  fun forget(context: Context, id: Int) {
    store(context).edit().remove(id.toString()).commit()
  }

  private fun remember(context: Context, alarm: ReminderAlarm) {
    store(context).edit().putString(alarm.id.toString(), alarm.toJson().toString()).commit()
  }

  private fun arm(context: Context, alarm: ReminderAlarm) {
    val pending = firePending(context, alarm.id, PendingIntent.FLAG_UPDATE_CURRENT) ?: return
    val manager = alarmManager(context)
    if (canScheduleExact(context)) {
      val launch = context.packageManager.getLaunchIntentForPackage(context.packageName)
      val show = launch?.let {
        PendingIntent.getActivity(
          context,
          alarm.id,
          it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            .putExtra(EXTRA_LAUNCH_REASON, LAUNCH_REASON_REMINDER),
          PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
      }
      manager.setAlarmClock(AlarmManager.AlarmClockInfo(alarm.fireAt, show), pending)
    } else {
      manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, alarm.fireAt, pending)
    }
  }

  @JvmStatic
  fun schedule(context: Context, alarmJson: String): String? =
    runCatching {
      ReminderAlarmPermission.observe(context)
      val alarm = ReminderAlarm.fromJson(JSONObject(alarmJson))
      remember(context, alarm)
      arm(context, alarm)
    }.exceptionOrNull()?.let { it.message ?: it.toString() }

  @JvmStatic
  fun cancel(context: Context, ids: IntArray): String? =
    runCatching {
      for (id in ids) {
        firePending(context, id, PendingIntent.FLAG_NO_CREATE)?.let {
          alarmManager(context).cancel(it)
          it.cancel()
        }
        forget(context, id)
      }
    }.exceptionOrNull()?.let { it.message ?: it.toString() }

  @JvmStatic
  fun pending(context: Context): String {
    ReminderAlarmPermission.observe(context)
    val result = JSONArray()
    for (alarm in stored(context)) result.put(alarm.toJson())
    return result.toString()
  }

  @JvmStatic
  fun restoreAll(context: Context) {
    val now = System.currentTimeMillis()
    for (alarm in stored(context)) {
      val due = if (alarm.fireAt <= now) alarm.copy(fireAt = now + RESTORE_DELAY_MS) else alarm
      remember(context, due)
      arm(context, due)
    }
  }

  @JvmStatic
  @Synchronized
  fun onExactAccessChanged(context: Context) {
    val allowed = canScheduleExact(context)
    if (allowed && lastExactAccess != true) {
      val now = System.currentTimeMillis()
      runCatching {
        val future = stored(context).filter { it.fireAt > now }
        for (alarm in future) arm(context, alarm)
        if (future.isNotEmpty()) {
          Log.i("NostuvaReminderAlarms", "Re-armed ${future.size} future reminders with exact alarm access")
        }
      }.onFailure {
        Log.e("NostuvaReminderAlarms", "Could not re-arm reminders after alarm permission changed", it)
        return
      }
    }
    lastExactAccess = allowed
  }

  @JvmStatic
  fun show(context: Context, alarmJson: String): String? =
    runCatching {
      val source = JSONObject(alarmJson)
      if (!source.has("id")) source.put("id", (System.currentTimeMillis() and 0x7fffffff).toInt())
      post(context.applicationContext, ReminderAlarm.fromJson(source))
    }.exceptionOrNull()?.let { it.message ?: it.toString() }

  @JvmStatic
  fun post(context: Context, alarm: ReminderAlarm) {
    ensureChannel(context, alarm.channel)
    val launch =
      context.packageManager.getLaunchIntentForPackage(context.packageName)?.apply {
        flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
        putExtra(EXTRA_LAUNCH_REASON, LAUNCH_REASON_REMINDER)
        putExtra(EXTRA_MEMORY_ID, alarm.memoryId)
      }
    val builder =
      NotificationCompat.Builder(context, alarm.channel)
        .setSmallIcon(android.R.drawable.ic_dialog_info)
        .setContentTitle(alarm.title)
        .setContentText(alarm.body)
        .setCategory(NotificationCompat.CATEGORY_REMINDER)
        .setPriority(NotificationCompat.PRIORITY_DEFAULT)
        .setAutoCancel(true)
        .setDefaults(NotificationCompat.DEFAULT_ALL)
    if (launch != null) {
      builder.setContentIntent(
        PendingIntent.getActivity(
          context,
          alarm.id,
          launch,
          PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        ),
      )
    }
    thumbnailOf(alarm.thumbnail)?.let { picture ->
      builder
        .setLargeIcon(picture)
        .setStyle(
          NotificationCompat.BigPictureStyle().bigPicture(picture).bigLargeIcon(null as Bitmap?),
        )
    }
    NotificationManagerCompat.from(context).notify(alarm.id, builder.build())
  }

  private fun thumbnailOf(path: String?): Bitmap? {
    if (path == null || !File(path).isFile) return null
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / sample > MAX_BITMAP_EDGE) sample *= 2
    return BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
  }

  private fun ensureChannel(context: Context, id: String) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val manager = context.getSystemService(NotificationManager::class.java)
    if (manager.getNotificationChannel(id) != null) return
    manager.createNotificationChannel(
      NotificationChannel(id, CHANNEL_NAMES[id] ?: id, NotificationManager.IMPORTANCE_DEFAULT),
    )
  }

  @JvmStatic
  fun canScheduleExact(context: Context): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarmManager(context).canScheduleExactAlarms()

  @JvmStatic
  fun requestExactAccess(context: Context): String? =
    runCatching {
      ReminderAlarmPermission.request(context, stored(context).isNotEmpty())
    }.exceptionOrNull()?.let { it.message ?: it.toString() }
}
