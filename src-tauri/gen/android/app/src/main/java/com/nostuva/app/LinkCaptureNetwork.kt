package com.nostuva.app

import java.net.InetAddress
import java.net.URI

object LinkCaptureNetwork {
  fun publicUrl(url: String): Boolean = try {
    val uri = URI(url)
    val host = uri.host?.removePrefix("[")?.removeSuffix("]")?.lowercase()?.trimEnd('.') ?: ""
    if (!(uri.scheme.equals("http", true) || uri.scheme.equals("https", true)) ||
      host.isEmpty() || uri.rawUserInfo != null || host == "localhost" || host.endsWith(".localhost")) false
    else InetAddress.getAllByName(host).let { addresses ->
      addresses.isNotEmpty() && addresses.all { publicAddress(it) && !(host.contains(':') && it.address.size == 4) }
    }
  } catch (_: Exception) { false }

  fun publicAddress(address: InetAddress): Boolean {
    val bytes = address.address.map { it.toInt() and 255 }
    if (bytes.size == 4) {
      val (a, b, c) = bytes
      return !(a == 0 || a == 10 || a == 127 || a >= 224 ||
        (a == 100 && b in 64..127) || (a == 169 && b == 254) ||
        (a == 172 && b in 16..31) || (a == 192 && (b == 168 || (b == 0 && c in listOf(0, 2)) || (b == 88 && c == 99))) ||
        (a == 198 && (b in 18..19 || (b == 51 && c == 100))) || (a == 203 && b == 0 && c == 113))
    }
    if (bytes.size == 16 && bytes.take(4) == listOf(0, 0x64, 0xff, 0x9b) && bytes.slice(4..11).all { it == 0 }) {
      return publicAddress(InetAddress.getByAddress(address.address.copyOfRange(12, 16)))
    }
    if (bytes.size != 16 || bytes[0] !in 0x20..0x3f) return false
    return !((bytes[0] == 0x20 && bytes[1] == 1 && (bytes[2] < 2 || (bytes[2] == 0x0d && bytes[3] == 0xb8))) ||
      (bytes[0] == 0x20 && bytes[1] == 2) || (bytes[0] == 0x3f && bytes[1] == 0xff && bytes[2] < 0x10))
  }
}
