package com.nostuva.app

import android.net.NetworkCapabilities.TRANSPORT_BLUETOOTH
import android.net.NetworkCapabilities.TRANSPORT_CELLULAR
import android.net.NetworkCapabilities.TRANSPORT_ETHERNET
import android.net.NetworkCapabilities.TRANSPORT_VPN
import android.net.NetworkCapabilities.TRANSPORT_WIFI
import org.junit.Assert.assertEquals
import org.junit.Test

class NetworkMonitorTest {
  private fun kindOf(vararg transports: Int) = NetworkMonitor.kindOf(transports.toSet()::contains)

  @Test fun plainLinksAreTheirTransport() {
    assertEquals(NetworkMonitor.WIFI, kindOf(TRANSPORT_WIFI))
    assertEquals(NetworkMonitor.CELLULAR, kindOf(TRANSPORT_CELLULAR))
    assertEquals(NetworkMonitor.ETHERNET, kindOf(TRANSPORT_ETHERNET))
    assertEquals(NetworkMonitor.OTHER, kindOf(TRANSPORT_BLUETOOTH))
  }

  // Transports Android 16 reported for a Tailscale VPN: WIFI|VPN on Wi-Fi, CELLULAR|VPN on mobile data.
  @Test fun aVpnIsTheLinkUnderIt() {
    assertEquals(NetworkMonitor.WIFI, kindOf(TRANSPORT_WIFI, TRANSPORT_VPN))
    assertEquals(NetworkMonitor.CELLULAR, kindOf(TRANSPORT_CELLULAR, TRANSPORT_VPN))
  }

  @Test fun aVpnOverMobileDataAndWifiCountsAsMobileData() {
    assertEquals(NetworkMonitor.CELLULAR, kindOf(TRANSPORT_WIFI, TRANSPORT_CELLULAR, TRANSPORT_VPN))
  }

  @Test fun aVpnWithNoKnownLinkUnderItIsNotWifi() {
    assertEquals(NetworkMonitor.OTHER, kindOf(TRANSPORT_VPN))
  }
}
