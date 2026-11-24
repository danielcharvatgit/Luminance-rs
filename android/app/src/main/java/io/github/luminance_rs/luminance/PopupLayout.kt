package io.github.luminance_rs.luminance

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.util.AttributeSet
import android.view.WindowInsets
import android.widget.FrameLayout

/**
 * The transparent full-screen window: holds the popup, and paints dark strips
 * under the status and navigation bars, whose icons are light.
 */
class PopupLayout(context: Context, attrs: AttributeSet?) : FrameLayout(context, attrs) {
    private val bars = Rect()
    private val paint = Paint().apply { color = Color.rgb(0x20, 0x20, 0x20) }

    init {
        setWillNotDraw(false)
    }

    @Suppress("DEPRECATION") // the replacements need Android 11
    override fun onApplyWindowInsets(insets: WindowInsets): WindowInsets {
        bars.set(
            insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
            insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
        )
        // The popup stays between the bars.
        setPadding(bars.left, bars.top, bars.right, bars.bottom)
        invalidate()
        return insets.consumeSystemWindowInsets()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        // No wider than a phone.
        val room = MeasureSpec.getSize(widthMeasureSpec) - paddingLeft - paddingRight
        getChildAt(0)?.let { it.layoutParams.width = minOf(room, (440 * resources.displayMetrics.density).toInt()) }
        super.onMeasure(widthMeasureSpec, heightMeasureSpec)
    }

    override fun onDraw(canvas: Canvas) {
        val (w, h) = width.toFloat() to height.toFloat()
        canvas.drawRect(0f, 0f, w, bars.top.toFloat(), paint)
        canvas.drawRect(0f, h - bars.bottom, w, h, paint)
        canvas.drawRect(0f, 0f, bars.left.toFloat(), h, paint)
        canvas.drawRect(w - bars.right, 0f, w, h, paint)
    }
}
