package com.nostuva.app

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.webkit.JavascriptInterface
import android.webkit.WebView

class NostuvaTilt(private val activity: MainActivity, private val webView: WebView) : SensorEventListener {
  private val sensors = activity.getSystemService(Context.SENSOR_SERVICE) as SensorManager
  private val sensor: Sensor? = sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR)
  private val rotation = FloatArray(9)
  private var start: FloatArray? = null
  private var wanted = false

  @JavascriptInterface
  fun start(): Boolean {
    if (sensor == null) return false
    activity.runOnUiThread {
      wanted = true
      start = null
      sensors.registerListener(this, sensor, SensorManager.SENSOR_DELAY_GAME)
    }
    return true
  }

  @JavascriptInterface
  fun stop() {
    activity.runOnUiThread {
      wanted = false
      sensors.unregisterListener(this)
    }
  }

  fun pause() {
    sensors.unregisterListener(this)
  }

  fun resume() {
    if (wanted && sensor != null) {
      start = null
      sensors.registerListener(this, sensor, SensorManager.SENSOR_DELAY_GAME)
    }
  }

  override fun onSensorChanged(event: SensorEvent) {
    SensorManager.getRotationMatrixFromVector(rotation, event.values)
    val first = start ?: rotation.copyOf().also { start = it }
    // The screen normal's lean since the first reading has no singularity near upright, unlike getOrientation's pitch.
    val x = first[0] * rotation[2] + first[3] * rotation[5] + first[6] * rotation[8]
    val y = first[1] * rotation[2] + first[4] * rotation[5] + first[7] * rotation[8]
    val z = first[2] * rotation[2] + first[5] * rotation[5] + first[8] * rotation[8]
    val gamma = Math.toDegrees(Math.atan2(x.toDouble(), z.toDouble()))
    val beta = Math.toDegrees(Math.atan2(-y.toDouble(), z.toDouble()))
    webView.evaluateJavascript("window.dispatchEvent(new CustomEvent('app:tilt',{detail:{gamma:$gamma,beta:$beta}}))", null)
  }

  override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit
}
