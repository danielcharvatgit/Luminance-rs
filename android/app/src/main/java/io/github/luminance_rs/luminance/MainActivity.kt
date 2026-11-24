package io.github.luminance_rs.luminance

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.MotionEvent
import android.view.View
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.SeekBar
import android.widget.Spinner
import android.widget.Switch
import android.widget.TextView
import android.widget.Toast
import kotlin.math.roundToInt

class MainActivity : Activity() {
    private lateinit var prefs: Prefs
    private lateinit var brightness: Brightness
    private lateinit var levelText: TextView
    private lateinit var seekBar: SeekBar

    override fun onCreate(savedInstanceState: Bundle?) {
        prefs = Prefs(this)
        // Light by default, as on the desktop.
        setTheme(if (prefs.darkTheme) R.style.Theme_Luminance_Dark else R.style.Theme_Luminance)
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        drawBehindSystemBars()
        // Tapping next to the popup closes it.
        findViewById<View>(R.id.outside).setOnClickListener { finish() }
        brightness = Brightness(this, prefs)

        levelText = findViewById(R.id.level_text)
        seekBar = findViewById(R.id.level)
        enlargeTouchArea(seekBar)
        // Where the finger came down, in points of the slider: inside a scrolling
        // view the slider reports a touch only after the finger has moved on.
        var pressed = 0.0
        seekBar.setOnTouchListener { v, event ->
            if (event.actionMasked == MotionEvent.ACTION_DOWN) {
                val width = v.width - v.paddingLeft - v.paddingRight
                val x = ((event.x - v.paddingLeft) / width).coerceIn(0f, 1f)
                val rtl = v.layoutDirection == View.LAYOUT_DIRECTION_RTL
                pressed = ((if (rtl) 1f - x else x) * 100f).roundToInt().toDouble()
            }
            false
        }
        seekBar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            /** The level before this change, and the handle's distance from the finger. */
            private var level = 0.0
            private var offset = Double.NaN
            private var tracking = false

            override fun onProgressChanged(bar: SeekBar, progress: Int, fromUser: Boolean) {
                if (!fromUser) {
                    level = progress.toDouble()
                    showLevel(level)
                    return
                }
                // One touch moves the handle by at most 30 points; after that
                // it keeps its distance from the finger.
                val new = Native.slide(level, offset, progress.toDouble())
                offset = if (tracking) new - progress else Double.NaN
                level = new
                bar.progress = new.roundToInt()
                brightness.apply(new)
                showLevel(new)
            }

            override fun onStartTrackingTouch(bar: SeekBar) {
                tracking = true
                offset = Native.slide(level, Double.NaN, pressed) - pressed
            }

            override fun onStopTrackingTouch(bar: SeekBar) {
                tracking = false
                offset = Double.NaN
            }
        })

        val extra = findViewById<Switch>(R.id.extra_dimming)
        extra.isChecked = prefs.extraDimming
        extra.setOnCheckedChangeListener { _, checked ->
            // The range of the slider changes: move its handle, not the brightness.
            val level = Native.levelAfterToggle(checked, prefs.floor, seekBar.progress.toDouble())
            prefs.extraDimming = checked
            showFloorEnabled(checked)
            if (!checked && prefs.dim < 1.0) {
                // Dimmed levels do not exist without extra dimming.
                brightness.endDimming()
                Toast.makeText(this, R.string.extra_dimming_off, Toast.LENGTH_LONG).show()
            }
            if (brightness.canWriteSystem()) {
                // The actual brightness: it may have been changed elsewhere meanwhile.
                refreshLevel()
            } else {
                seekBar.progress = level.roundToInt()
                showLevel(seekBar.progress.toDouble())
            }
        }

        val floor = findViewById<Spinner>(R.id.floor)
        floor.adapter = ArrayAdapter(
            this, android.R.layout.simple_spinner_dropdown_item, Prefs.FLOORS.map { "${(it * 100).roundToInt()} %" },
        )
        floor.setSelection(Prefs.FLOORS.indexOfFirst { kotlin.math.abs(it - prefs.floor) < 0.001 }.coerceAtLeast(0))
        showFloorEnabled(prefs.extraDimming)
        floor.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>, view: View?, position: Int, id: Long) {
                // Also called once for the initial selection: only a real
                // change may touch the brightness (stored as a float, hence
                // the tolerance).
                if (kotlin.math.abs(Prefs.FLOORS[position] - prefs.floor) > 0.001) {
                    prefs.floor = Prefs.FLOORS[position]
                    brightness.apply(seekBar.progress.toDouble())
                }
            }

            override fun onNothingSelected(parent: AdapterView<*>) {}
        }

        val dark = findViewById<Switch>(R.id.dark_theme)
        dark.isChecked = prefs.darkTheme
        dark.setOnCheckedChangeListener { _, checked ->
            prefs.darkTheme = checked
            recreate()
        }

        findViewById<Button>(R.id.grant_write_settings).setOnClickListener {
            startActivity(Intent(Settings.ACTION_MANAGE_WRITE_SETTINGS, Uri.parse("package:$packageName")))
        }
        findViewById<Button>(R.id.grant_overlay).setOnClickListener {
            startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:$packageName")))
        }
        findViewById<Button>(R.id.quit).setOnClickListener { DimOverlayService.quit(this) }
        findViewById<TextView>(R.id.about).text = getString(R.string.about, versionName())

        if (Build.VERSION.SDK_INT >= 33) {
            // For the notification that keeps the dimming overlay alive.
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
    }

    override fun onResume() {
        super.onResume()
        // Permissions may have been granted in the system settings meanwhile.
        val write = brightness.canWriteSystem()
        val overlay = brightness.canOverlay()
        val show = { id: Int, visible: Boolean -> findViewById<View>(id).visibility = if (visible) View.VISIBLE else View.GONE }
        show(R.id.write_settings_text, !write)
        show(R.id.grant_write_settings, !write)
        show(R.id.overlay_text, !overlay)
        show(R.id.grant_overlay, !overlay)
        show(R.id.permissions, !write || !overlay)
        DimOverlayService.onReset = {
            brightness.resetWindow()
            refreshLevel()
        }
        // The permanent notification (and the dimming, if any).
        DimOverlayService.start(this)
        refreshLevel()
    }

    override fun onPause() {
        DimOverlayService.onReset = null
        super.onPause()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        // Notifications may be allowed only now: post it again.
        if (!isFinishing) DimOverlayService.start(this)
    }

    private fun refreshLevel() {
        val level = brightness.currentLevel().roundToInt().coerceIn(0, 100)
        seekBar.progress = level
        showLevel(level.toDouble())
    }

    /** PopupLayout paints the strips under the system bars; Android 15+ always draws behind them. */
    @Suppress("DEPRECATION") // the replacements need Android 11
    private fun drawBehindSystemBars() {
        window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
            View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
    }

    /**
     * The slider reacts to touches a whole thumb above and below its usual
     * area too: the view grows by that much, the track and the thumb keep
     * their size. Its margins (activity_main.xml) take part of the room back
     * from the card, so the card hardly grows.
     */
    private fun enlargeTouchArea(bar: SeekBar) {
        val extra = touchPadding(bar.thumb?.intrinsicHeight ?: 0, resources.displayMetrics.density)
        bar.setPadding(bar.paddingLeft, bar.paddingTop + extra, bar.paddingRight, bar.paddingBottom + extra)
    }

    /** "Darkest level" only does something while extra dimming is on. */
    private fun showFloorEnabled(extraDimming: Boolean) {
        for (id in intArrayOf(R.id.floor, R.id.floor_label, R.id.floor_hint)) {
            findViewById<View>(id).isEnabled = extraDimming
        }
    }

    private fun showLevel(level: Double) {
        val dimmed = prefs.extraDimming && level < Native.dimZone()
        levelText.text = if (dimmed) "${level.roundToInt()}% · ${getString(R.string.dimmed)}" else "${level.roundToInt()}%"
    }

    companion object {
        /** Extra room above and below the slider: one thumb diameter (at least 20 dp). */
        fun touchPadding(thumbHeight: Int, density: Float): Int =
            maxOf(thumbHeight, (20 * density).roundToInt())
    }

    private fun versionName(): String =
        packageManager.getPackageInfo(packageName, 0).versionName ?: ""
}
