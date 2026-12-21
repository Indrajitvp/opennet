package dev.dioxus.main

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.os.Bundle
import android.widget.RemoteViews
import io.github.opennet_sastra.opennet.R
import org.json.JSONObject
import java.util.concurrent.Executors

/** All providers share the :bg worker. A resize affects just that instance's
 * options, while a newer invalidation supersedes in-flight reads of this card. */
abstract class HomeWidget : AppWidgetProvider() {
    companion object {
        private val worker = Executors.newSingleThreadExecutor()
        private val latest = mutableMapOf<ComponentName, Any>()
    }

    final override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            AppWidgetManager.ACTION_APPWIDGET_UPDATE,
            AppWidgetManager.ACTION_APPWIDGET_OPTIONS_CHANGED,
            AppWidgetManager.ACTION_APPWIDGET_RESTORED,
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED,
            Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED,
            "dev.dioxus.main.REFRESH_WIDGETS" -> refresh(context.applicationContext, intent.getBooleanExtra("clear", false))
            else -> super.onReceive(context, intent)
        }
    }

    private fun refresh(context: Context, clear: Boolean) {
        val manager = AppWidgetManager.getInstance(context)
        val provider = ComponentName(context, javaClass)
        val ids = manager.getAppWidgetIds(provider)
        if (ids.isEmpty()) return
        fun publish(data: JSONObject?) {
            for (id in ids) {
                val options = manager.getAppWidgetOptions(id)
                manager.updateAppWidget(id, render(context, options, data))
            }
        }

        val ticket = Any()
        synchronized(latest) {
            latest[provider] = ticket
            // Blank the previous account before waiting for any queued work.
            if (clear) publish(null)
        }
        val pending = goAsync()
        worker.execute {
            try {
                if (synchronized(latest) { latest[provider] !== ticket }) return@execute
                val night = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
                // A failed read keeps the last good display. Only an explicit
                // signed-out snapshot, or `clear`, ever blanks a widget.
                val data = try {
                    JSONObject(NativeBg.widgets(context, night == Configuration.UI_MODE_NIGHT_YES))
                } catch (_: Exception) {
                    return@execute
                }
                synchronized(latest) {
                    if (latest[provider] === ticket) publish(data)
                }
            } finally {
                pending.finish()
            }
        }
    }

    protected abstract fun render(context: Context, options: Bundle, data: JSONObject?): RemoteViews

    protected fun open(context: Context, destination: String): PendingIntent {
        val intent = Intent(context, MainActivity::class.java)
            .setAction("dev.dioxus.main.OPEN.$destination")
            .putExtra("opennet_widget", destination)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        return PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE)
    }
}

/** Theme roles come directly from OpenNet's active Palette. */
class WidgetColors(private val context: Context, private val colors: JSONObject?) {
    private fun color(name: String, fallback: Int) =
        colors?.optString(name)?.takeIf { it.isNotEmpty() }?.let(Color::parseColor) ?: context.getColor(fallback)

    val surface = color("surface", R.color.widget_surface)
    val primary = color("primary", R.color.widget_primary)
    val text = color("text", R.color.widget_text)
    val muted = color("muted", R.color.widget_text_muted)
    val secondary = color("secondary", R.color.widget_primary)
    val border = color("border", R.color.widget_border)
}

class AttendanceWidget : HomeWidget() {
    override fun render(context: Context, options: Bundle, data: JSONObject?): RemoteViews {
        val small = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 180) < 180
        val layout = if (small) R.layout.widget_attendance_small else R.layout.widget_attendance
        val colors = WidgetColors(context, data?.optJSONObject("colors"))
        val card = data?.optJSONObject("attendance")
        val signedIn = data?.optBoolean("signed_in") == true
        return RemoteViews(context.packageName, layout).apply {
            setOnClickPendingIntent(R.id.widget_root, open(context, "attendance"))
            setInt(R.id.widget_bg, "setColorFilter", colors.surface)
            setTextColor(R.id.widget_title, if (small) colors.secondary else colors.primary)
            setTextColor(R.id.widget_percent, if (small) colors.primary else colors.text)
            setTextColor(R.id.widget_updated, colors.muted)
            setTextViewText(R.id.widget_percent, card?.getString("percent") ?: "—")
            setTextViewText(R.id.widget_updated, when {
                !signedIn -> "Tap to sign in"
                card == null -> "Tap to sync"
                else -> card.getString("updated")
            })
            if (!small) {
                if (options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT) < 130) {
                    val dp = context.resources.displayMetrics.density
                    val x = (10 * dp).toInt()
                    val y = (5 * dp).toInt()
                    setViewPadding(R.id.widget_content, x, y, x, y)
                }
                setInt(R.id.widget_icon, "setColorFilter", colors.primary)
                setInt(R.id.widget_logo, "setColorFilter", colors.primary)
                setInt(R.id.widget_divider, "setBackgroundColor", colors.border)
                setTextColor(R.id.widget_absent, colors.secondary)
                setTextViewText(R.id.widget_absent, when (val absent = card?.getInt("absent")) {
                    null -> if (signedIn) "No attendance yet" else "Sign in required"
                    1 -> "1 hour absent"
                    else -> "$absent hours absent"
                })
            }
        }
    }
}
