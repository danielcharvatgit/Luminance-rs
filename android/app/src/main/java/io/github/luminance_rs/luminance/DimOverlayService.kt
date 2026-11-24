package io.github.luminance_rs.luminance

import android.app.ActivityManager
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
import android.graphics.drawable.Icon
import android.os.Build
import android.os.IBinder
import android.provider.Settings
import android.view.View
import android.view.WindowManager

/**
 * Runs from the start of Luminance until it is quit: the permanent
 * notification, and a black, click-through overlay over the whole screen for
 * dimming below the minimum hardware brightness.
 */
class DimOverlayService : Service() {
    private lateinit var prefs: Prefs
    private var overlay: View? = null

    /** The dimmed state the notification shows; null: not posted yet. */
    private var notifiedDimmed: Boolean? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        prefs = Prefs(this)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.notification_channel), NotificationManager.IMPORTANCE_LOW),
        )
        instance = this
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        try {
            // Required by Android after every startForegroundService.
            startInForeground()
        } catch (e: IllegalStateException) {
            // Restarted by the system at a time when it forbids this (Android 12+).
            stopSelf()
            return START_NOT_STICKY
        }
        when (intent?.action) {
            ACTION_RESET -> {
                Brightness.reset(this, prefs)
                refresh()
                onReset?.invoke()
            }
            ACTION_QUIT -> {
                quit()
                return START_NOT_STICKY
            }
            else -> refresh()
        }
        return START_STICKY
    }

    private fun quit() {
        prefs.dim = 1.0
        refresh()
        getSystemService(ActivityManager::class.java).appTasks.forEach { it.finishAndRemoveTask() }
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** Opacity of the overlay now; 0 = no dimming. */
    private fun alpha(): Float =
        if (Settings.canDrawOverlays(this)) Native.overlayAlpha(prefs.dim).toFloat() else 0f

    /** Shows the current dimming. */
    private fun refresh() {
        val alpha = alpha()
        if (alpha > 0f) show(alpha) else hide()
        if (notifiedDimmed != alpha > 0f) startInForeground()
    }

    private fun command(action: String): PendingIntent = PendingIntent.getForegroundService(
        this, 0, Intent(this, DimOverlayService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE,
    )

    private fun action(icon: Int, title: Int, action: String): Notification.Action =
        Notification.Action.Builder(Icon.createWithResource(this, icon), getString(title), command(action)).build()

    private fun startInForeground() {
        val dimmed = alpha() > 0f
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(getString(if (dimmed) R.string.notification_dimmed else R.string.notification_text))
            .setContentIntent(open)
            .setCategory(Notification.CATEGORY_SERVICE)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setShowWhen(false)
            .setOnlyAlertOnce(true)
            .setOngoing(true)
            // Android 14+ lets the user swipe even ongoing notifications away: post it again.
            .setDeleteIntent(command(ACTION_SHOW))
            .addAction(action(R.drawable.ic_notification, R.string.notification_reset, ACTION_RESET))
            .addAction(action(R.drawable.ic_quit, R.string.notification_quit, ACTION_QUIT))
        if (Build.VERSION.SDK_INT >= 31) {
            // At once, not after the 10 seconds Android may wait.
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        }
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIFICATION_ID, builder.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIFICATION_ID, builder.build())
        }
        notifiedDimmed = dimmed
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

    private fun hide() {
        overlay?.let { getSystemService(WindowManager::class.java).removeView(it) }
        overlay = null
    }

    override fun onDestroy() {
        instance = null
        hide()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "dimming"
        private const val NOTIFICATION_ID = 1
        private const val ACTION_SHOW = "show"
        private const val ACTION_RESET = "reset"
        private const val ACTION_QUIT = "quit"

        /** The running service; only used on the main thread. */
        private var instance: DimOverlayService? = null

        /** Called after "Reset brightness" in the notification, while the window is open. */
        var onReset: (() -> Unit)? = null

        private fun send(context: Context, action: String) {
            context.startForegroundService(Intent(context, DimOverlayService::class.java).setAction(action))
        }

        /** Starts the service, or posts its notification again. */
        fun start(context: Context) = send(context, ACTION_SHOW)

        /** Applies [Prefs.dim]. */
        fun update(context: Context) = instance?.refresh() ?: start(context)

        /** Ends Luminance: dimming, notification and window. */
        fun quit(context: Context) = send(context, ACTION_QUIT)
    }
}
