package dev.psytify.app.core

import android.content.Context
import android.net.wifi.WifiManager

/**
 * Holds a [WifiManager.MulticastLock] while the app is visible on screen so Android does not
 * filter incoming mDNS multicast packets used by LAN Connect discovery.
 */
internal class LanMulticast(context: Context) {
    private val lock: WifiManager.MulticastLock? = runCatching {
        val wifi = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        wifi?.createMulticastLock("psytify-connect-mdns")?.apply { setReferenceCounted(false) }
    }.getOrNull()

    fun setActive(active: Boolean) {
        if (active) acquire() else release()
    }

    fun acquire() {
        runCatching {
            if (lock != null && !lock.isHeld) lock.acquire()
        }
    }

    fun release() {
        runCatching {
            if (lock != null && lock.isHeld) lock.release()
        }
    }
}
