package app.liora

import android.content.Intent
import android.service.quicksettings.TileService

/**
 * Quick Settings tile: opens Liora. Opening the app is the safe, useful default
 * — a tile can never fail into a broken state, and deep-linking to a specific
 * screen can be layered on later using the same `liora_action` extra the
 * shortcuts use. Bound only to the system via BIND_QUICK_SETTINGS_TILE.
 */
class LioraTileService : TileService() {
    override fun onClick() {
        super.onClick()
        val intent = Intent(this, MainActivity::class.java).apply {
            action = Intent.ACTION_MAIN
            addCategory(Intent.CATEGORY_LAUNCHER)
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        try {
            startActivityAndCollapse(intent)
        } catch (_: Throwable) {
            // Never crash the shade; the tile simply does nothing on failure.
        }
    }
}
