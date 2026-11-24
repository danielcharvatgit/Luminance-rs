package io.github.luminance_rs.luminance

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Color
import android.graphics.PixelFormat
import android.os.Build
import android.os.IBinder
import android.provider.Settings
import android.view.View
import android.view.WindowManager

/**
 * A black, click-through overlay over the whole screen: dimming below the
 * minimum hardware brightness, kept while Luminance is in the background.
 */
class DimOverlayService : Service() {
    private var overlay: View? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val alpha = intent?.getDoubleExtra(EXTRA_ALPHA, 0.0) ?: 0.0
        if (alpha <= 0.0 || !Settings.canDrawOverlays(this)) {
            // Started with startForegroundService: Android requires
            // startForeground even when there is nothing to show.
            startInForeground()
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return START_NOT_STICKY
        }
        startInForeground()
        show(alpha.toFloat())
        return START_STICKY
    }

    private fun startInForeground() {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.notification_channel), NotificationManager.IMPORTANCE_LOW),
        )
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(getString(R.string.notification_title))
            .setContentText(getString(R.string.notification_text))
            .setContentIntent(open)
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun show(alpha: Float) {
        val wm = getSystemService(WindowManager::class.java)
        val view = overlay ?: View(this).also {
            it.setBackgroundColor(Color.BLACK)
            val params = WindowManager.LayoutParams(
                WindowManager.LayoutParams.MATCH_PARENT,
                WindowManager.LayoutParams.MATCH_PARENT,
                WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                    WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                    WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                    WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
                PixelFormat.TRANSLUCENT,
            )
            // The window's alpha is what Android 12+ checks for click-through.
            params.alpha = alpha
            wm.addView(it, params)
            overlay = it
        }
        val params = view.layoutParams as WindowManager.LayoutParams
        params.alpha = alpha
        wm.updateViewLayout(view, params)
    }

    override fun onDestroy() {
        overlay?.let { getSystemService(WindowManager::class.java).removeView(it) }
        overlay = null
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "dimming"
        private const val NOTIFICATION_ID = 1
        private const val EXTRA_ALPHA = "alpha"

        /** Shows the overlay with this opacity, or removes it for 0. */
        fun update(context: Context, alpha: Double) {
            val intent = Intent(context, DimOverlayService::class.java).putExtra(EXTRA_ALPHA, alpha)
            if (alpha > 0.0) {
                context.startForegroundService(intent)
            } else {
                context.stopService(intent)
            }
        }
    }
}
