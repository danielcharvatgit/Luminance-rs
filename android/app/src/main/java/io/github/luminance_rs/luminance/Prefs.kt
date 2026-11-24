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

    companion object {
        /** Darkest levels offered; Android overlays cannot go below 20 %. */
        val FLOORS = listOf(0.2, 0.3, 0.4, 0.5)
    }
}
