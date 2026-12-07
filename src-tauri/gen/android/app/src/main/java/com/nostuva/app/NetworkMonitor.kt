package com.nostuva.app

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities

object NetworkMonitor {
  private const val UNKNOWN = 0
  internal const val OFFLINE = 1
  internal const val WIFI = 2
  internal const val ETHERNET = 3
  internal const val CELLULAR = 4
  internal const val OTHER = 5

  private var callback: ConnectivityManager.NetworkCallback? = null
  private var current: Network? = null
  private var reported = UNKNOWN

  @JvmStatic
  external fun nativeNetworkChanged(kind: Int)

  @JvmStatic
  @Synchronized
  fun start(context: Context) {
    if (callback != null) return
    val connectivity = context.applicationContext
      .getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    val next = object : ConnectivityManager.NetworkCallback() {
      override fun onAvailable(network: Network) =
        follow(network, connectivity.getNetworkCapabilities(network))
      override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) =
        follow(network, capabilities)
      override fun onLost(network: Network) = lose(network)
    }
    connectivity.registerDefaultNetworkCallback(next)
    callback = next
    // Read after registering and publish under the lock, so a queued callback always lands after this reading.
    report(kindOf(connectivity.getNetworkCapabilities(connectivity.activeNetwork)))
  }

  // activeNetwork is null while Android blocks this app in the background, so follow the callback's network.
  @Synchronized
  private fun follow(network: Network, capabilities: NetworkCapabilities?) {
    current = network
    report(kindOf(capabilities ?: return))
  }

  @Synchronized
  private fun lose(network: Network) {
    if (network != current) return
    current = null
    report(OFFLINE)
  }

  private fun report(next: Int) {
    if (next == reported) return
    reported = next
    nativeNetworkChanged(next)
  }

  private fun kindOf(capabilities: NetworkCapabilities?): Int =
    if (capabilities == null) OFFLINE else kindOf(capabilities::hasTransport)

  // A VPN carries the transports of the networks under it, so cellular goes first: a VPN over mobile data is cellular.
  internal fun kindOf(hasTransport: (Int) -> Boolean): Int = when {
    hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> CELLULAR
    hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> WIFI
    hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> ETHERNET
    else -> OTHER
  }
}
