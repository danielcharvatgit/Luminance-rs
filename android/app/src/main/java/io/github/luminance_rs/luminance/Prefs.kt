package io.github.luminance_rs.luminance

import android.content.Context

/** The app's settings (as settings.ini on the desktop). */
class Prefs(context: Context) {
    private val prefs = context.getSharedPreferences("luminance", Context.MODE_PRIVATE)

    var extraDimming: Boolean
        get() = prefs.getBoolean("extra-dimming", true)
        set(v) = prefs.edit().putBoolean("extra-dimming", v).apply()

    /** Darkest software dim factor. */
    var floor: Double
        get() = prefs.getString("darkest-level", null)?.toDoubleOrNull() ?: 0.2
        set(v) = prefs.edit().putString("darkest-level", v.toString()).apply()

    var darkTheme: Boolean
        get() = prefs.getString("theme", "light") == "dark"
        set(v) = prefs.edit().putString("theme", if (v) "dark" else "light").apply()

    /** Current software dim factor (1 = none). */
    var dim: Double
        get() = prefs.getFloat("dim", 1f).toDouble()
        set(v) = prefs.edit().putFloat("dim", v.toFloat()).apply()

    /**
     * The system brightness and mode before Luminance first changed them,
     * which "Reset brightness" goes back to; null: not changed.
     */
    var original: SystemBrightness?
        get() = read("original")
        set(v) = write("original", v)

    /** What Luminance last set: anything else now was set by the user or the system. */
    var applied: SystemBrightness?
        get() = read("applied")
        set(v) = write("applied", v)

    private fun read(key: String): SystemBrightness? {
        val parts = prefs.getString(key, null)?.split(' ')?.mapNotNull { it.toIntOrNull() }
        return if (parts?.size == 2) SystemBrightness(parts[0], parts[1]) else null
    }

    private fun write(key: String, value: SystemBrightness?) =
        prefs.edit().putString(key, value?.let { "${it.value} ${it.mode}" }).apply()

    companion object {
        /** Darkest levels offered; Android overlays cannot go below 20 %. */
        val FLOORS = listOf(0.2, 0.3, 0.4, 0.5)
    }
}
