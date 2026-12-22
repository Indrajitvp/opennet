package dev.dioxus.main

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import android.widget.RemoteViewsService
import io.github.opennet_sastra.opennet.R
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/** All providers share the :bg worker. A resize affects just that instance's
 * options, while a newer invalidation supersedes in-flight reads of this card. */
abstract class HomeWidget : AppWidgetProvider() {
    companion object {
        private const val REFRESH = "dev.dioxus.main.REFRESH_WIDGETS"
        private val worker = Executors.newSingleThreadExecutor()
        private val latest = mutableMapOf<ComponentName, Any>()

        /** One shared wake-up for every card that changes with the clock. It
         * is inexact on purpose: no permission, and a late delivery just
         * recomputes from the real time before arming the next one. */
        private fun usesClock(context: Context): Boolean {
            val manager = AppWidgetManager.getInstance(context)
            return listOf(ClassWidget::class.java, ListWidget::class.java, MessWidget::class.java)
                .any { manager.getAppWidgetIds(ComponentName(context, it)).isNotEmpty() }
        }

        fun arm(context: Context, atMs: Long?) {
            val alarms = context.getSystemService(AlarmManager::class.java) ?: return
            val wake = PendingIntent.getBroadcast(
                context, 1, Intent(REFRESH).setPackage(context.packageName),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val manager = AppWidgetManager.getInstance(context)
            if (atMs == null || !usesClock(context)) {
                alarms.cancel(wake)
            } else {
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, maxOf(atMs, System.currentTimeMillis() + 1_000), wake)
            }
        }
    }

    // Stop the shared wake-up once no clock card is left on any home screen.
    override fun onDisabled(context: Context) {
        val app = context.applicationContext
        if (!usesClock(app)) arm(app, null)
    }

    final override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            AppWidgetManager.ACTION_APPWIDGET_UPDATE,
            AppWidgetManager.ACTION_APPWIDGET_OPTIONS_CHANGED,
            AppWidgetManager.ACTION_APPWIDGET_RESTORED,
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED,
            Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED,
            REFRESH -> refresh(context.applicationContext, intent.getBooleanExtra("clear", false))
            else -> super.onReceive(context, intent)
        }
    }

    private fun refresh(context: Context, clear: Boolean) {
        val manager = AppWidgetManager.getInstance(context)
        val provider = ComponentName(context, javaClass)
        val ids = manager.getAppWidgetIds(provider)
        if (ids.isEmpty()) return
        fun publish(data: JSONObject?) {
            // Collection rows read this same object, so a header and its rows
            // always describe one snapshot.
            HomeSnapshot.current = data
            for (id in ids) {
                val options = manager.getAppWidgetOptions(id)
                manager.updateAppWidget(id, render(context, id, options, data))
            }
            afterPublish(manager, ids)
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
                    if (latest[provider] === ticket) {
                        publish(data)
                        arm(context, if (data.has("next_at_ms") && !data.isNull("next_at_ms")) data.getLong("next_at_ms") else null)
                    }
                }
            } finally {
                pending.finish()
            }
        }
    }

    protected abstract fun render(context: Context, id: Int, options: Bundle, data: JSONObject?): RemoteViews

    /** Collection cards reload their rows here. */
    protected open fun afterPublish(manager: AppWidgetManager, ids: IntArray) {}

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
    // Text-safe accent for titles and figures; icons and fills keep `primary`.
    // A snapshot without it (an older build) falls back to primary.
    val emphasis = if (colors?.optString("emphasis").isNullOrEmpty()) primary else color("emphasis", R.color.widget_primary)
    val text = color("text", R.color.widget_text)
    val muted = color("muted", R.color.widget_text_muted)
    val secondary = color("secondary", R.color.widget_primary)
    val border = color("border", R.color.widget_border)
}

class AttendanceWidget : HomeWidget() {
    override fun render(context: Context, id: Int, options: Bundle, data: JSONObject?): RemoteViews {
        val small = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 180) < 180
        val layout = if (small) R.layout.widget_attendance_small else R.layout.widget_attendance
        val colors = WidgetColors(context, data?.optJSONObject("colors"))
        val card = data?.optJSONObject("attendance")
        val signedIn = data?.optBoolean("signed_in") == true
        return RemoteViews(context.packageName, layout).apply {
            setOnClickPendingIntent(R.id.widget_root, open(context, "attendance"))
            setInt(R.id.widget_bg, "setColorFilter", colors.surface)
            setTextColor(R.id.widget_title, if (small) colors.secondary else colors.emphasis)
            setTextColor(R.id.widget_percent, if (small) colors.emphasis else colors.text)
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

class ClassWidget : HomeWidget() {
    override fun render(context: Context, id: Int, options: Bundle, data: JSONObject?): RemoteViews {
        val colors = WidgetColors(context, data?.optJSONObject("colors"))
        val card = data?.optJSONObject("timetable")
        val signedIn = data?.optBoolean("signed_in") == true
        val (label, title, detail, next) = when {
            card != null -> listOf(
                card.getString("label"), card.getString("title"),
                card.getString("detail"), card.getString("next"),
            )
            !signedIn -> listOf("TIMETABLE", "Sign in to OpenNet", "Tap to open", "")
            else -> listOf("TIMETABLE", "No timetable yet", "Open OpenNet to load it", "")
        }
        return RemoteViews(context.packageName, R.layout.widget_class).apply {
            setOnClickPendingIntent(R.id.widget_root, open(context, "timetable"))
            setInt(R.id.widget_bg, "setColorFilter", colors.surface)
            setInt(R.id.widget_icon, "setColorFilter", colors.primary)
            setInt(R.id.widget_logo, "setColorFilter", colors.primary)
            setInt(R.id.widget_divider, "setBackgroundColor", colors.border)
            setTextColor(R.id.widget_title, colors.emphasis)
            setTextColor(R.id.widget_class, colors.text)
            setTextColor(R.id.widget_detail, colors.secondary)
            setTextColor(R.id.widget_next, colors.muted)
            setTextViewText(R.id.widget_title, label)
            setTextViewText(R.id.widget_class, title)
            setTextViewText(R.id.widget_detail, detail)
            setTextViewText(R.id.widget_next, next)
            setViewVisibility(R.id.widget_next, if (next.isEmpty()) View.GONE else View.VISIBLE)
        }
    }
}

/** The last display-only snapshot, shared by providers and list services. Both
 * run in :bg. It is replaced, or cleared on an account change, with every
 * publish; a service that finds it empty reads a fresh one itself. */
object HomeSnapshot {
    @Volatile var current: JSONObject? = null

    fun load(context: Context): JSONObject? = current ?: try {
        val night = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        JSONObject(NativeBg.widgets(context, night == Configuration.UI_MODE_NIGHT_YES))
    } catch (_: Exception) {
        null
    }
}

class ListWidget : HomeWidget() {
    override fun render(context: Context, id: Int, options: Bundle, data: JSONObject?): RemoteViews {
        val colors = WidgetColors(context, data?.optJSONObject("colors"))
        val card = data?.optJSONObject("list")
        val signedIn = data?.optBoolean("signed_in") == true
        val rows = Intent(context, ListService::class.java)
            .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
        rows.data = Uri.parse(rows.toUri(Intent.URI_INTENT_SCHEME))
        return RemoteViews(context.packageName, R.layout.widget_list).apply {
            setOnClickPendingIntent(R.id.widget_header, open(context, "timetable"))
            setPendingIntentTemplate(R.id.widget_list, open(context, "timetable"))
            setRemoteAdapter(R.id.widget_list, rows)
            setEmptyView(R.id.widget_list, R.id.widget_empty)
            setInt(R.id.widget_bg, "setColorFilter", colors.surface)
            setInt(R.id.widget_icon, "setColorFilter", colors.primary)
            setInt(R.id.widget_logo, "setColorFilter", colors.primary)
            setInt(R.id.widget_divider, "setBackgroundColor", colors.border)
            setTextColor(R.id.widget_title, colors.emphasis)
            setTextColor(R.id.widget_empty, colors.muted)
            setTextViewText(R.id.widget_title, card?.getString("header") ?: "TIMETABLE")
            setTextViewText(R.id.widget_empty, when {
                card != null -> card.getString("empty")
                !signedIn -> "Sign in to OpenNet"
                else -> "No timetable yet"
            })
        }
    }

    override fun afterPublish(manager: AppWidgetManager, ids: IntArray) {
        manager.notifyAppWidgetViewDataChanged(ids, R.id.widget_list)
    }
}

class ListService : RemoteViewsService() {
    override fun onGetViewFactory(intent: Intent): RemoteViewsFactory = ListRows(applicationContext)
}

private class ListRows(private val context: Context) : RemoteViewsService.RemoteViewsFactory {
    private var rows = JSONArray()
    private var colors = WidgetColors(context, null)

    override fun onCreate() {}

    // Runs off the main thread. Rows and colors come from one snapshot.
    override fun onDataSetChanged() {
        val data = HomeSnapshot.load(context)
        rows = data?.optJSONObject("list")?.optJSONArray("rows") ?: JSONArray()
        colors = WidgetColors(context, data?.optJSONObject("colors"))
    }

    override fun getCount() = rows.length()

    override fun getViewAt(position: Int): RemoteViews {
        val row = rows.getJSONObject(position)
        val accent = when (row.getString("kind")) {
            "class" -> colors.primary
            "lunch" -> colors.secondary
            else -> colors.border
        }
        val detail = row.getString("detail")
        return RemoteViews(context.packageName, R.layout.widget_list_row).apply {
            setInt(R.id.row_accent, "setBackgroundColor", accent)
            setTextViewText(R.id.row_start, row.getString("start"))
            setTextViewText(R.id.row_end, row.getString("end"))
            setTextViewText(R.id.row_title, row.getString("title"))
            setTextViewText(R.id.row_detail, detail)
            setViewVisibility(R.id.row_detail, if (detail.isEmpty()) View.GONE else View.VISIBLE)
            setTextColor(R.id.row_start, colors.text)
            setTextColor(R.id.row_end, colors.muted)
            setTextColor(R.id.row_title, colors.text)
            setTextColor(R.id.row_detail, colors.muted)
            setOnClickFillInIntent(R.id.row_root, Intent())
        }
    }

    override fun getLoadingView(): RemoteViews? = null
    override fun getViewTypeCount() = 1
    override fun getItemId(position: Int) = position.toLong()
    override fun hasStableIds() = false
    override fun onDestroy() {}
}

/** The meal being served, from the campus clock. A narrow card lists the
 * dishes in one column; from 280 dp wide it uses two, and the last visible
 * line says how many more there are. */
class MessWidget : HomeWidget() {
    override fun render(context: Context, id: Int, options: Bundle, data: JSONObject?): RemoteViews {
        val colors = WidgetColors(context, data?.optJSONObject("colors"))
        val card = data?.optJSONObject("mess")
        val signedIn = data?.optBoolean("signed_in") == true
        val wide = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250) >= 280
        val short = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 110) < 100
        val special = card?.optString("special").orEmpty()
        val lines = (if (short) 2 else 3) - (if (special.isEmpty()) 0 else 1)
        val items = card?.optJSONArray("items")?.let { list -> List(list.length()) { list.getString(it) } }.orEmpty()
        val message = when {
            card == null && !signedIn -> "Sign in to OpenNet"
            card == null -> "Open OpenNet to load the menu"
            else -> card.getString("message")
        }
        val (first, second) = columns(items, lines, if (wide) 2 else 1)
        val tap = card?.getString("tap") ?: "home"
        return RemoteViews(context.packageName, R.layout.widget_mess).apply {
            setOnClickPendingIntent(R.id.widget_root, open(context, tap))
            setInt(R.id.widget_bg, "setColorFilter", colors.surface)
            setInt(R.id.widget_icon, "setColorFilter", colors.primary)
            setInt(R.id.widget_logo, "setColorFilter", colors.primary)
            setInt(R.id.widget_divider, "setBackgroundColor", colors.border)
            setTextColor(R.id.widget_title, colors.emphasis)
            setTextColor(R.id.widget_subtitle, colors.muted)
            setTextColor(R.id.widget_special, colors.secondary)
            setTextColor(R.id.widget_items, colors.text)
            setTextColor(R.id.widget_items_more, colors.text)
            setTextViewText(R.id.widget_title, card?.getString("title")?.uppercase() ?: "MESS MENU")
            setTextViewText(R.id.widget_subtitle, card?.getString("subtitle").orEmpty())
            setViewVisibility(R.id.widget_subtitle, if (card?.getString("subtitle").isNullOrEmpty()) View.GONE else View.VISIBLE)
            setTextViewText(R.id.widget_special, special)
            setViewVisibility(R.id.widget_special, if (special.isEmpty()) View.GONE else View.VISIBLE)
            setTextViewText(R.id.widget_items, if (items.isEmpty()) message else first)
            setInt(R.id.widget_items, "setMaxLines", if (items.isEmpty()) 3 else lines)
            setTextViewText(R.id.widget_items_more, second)
            setInt(R.id.widget_items_more, "setMaxLines", lines)
            setViewVisibility(R.id.widget_items_more, if (second.isEmpty()) View.GONE else View.VISIBLE)
        }
    }

    /** Fills [count] columns of [lines] dishes each. When dishes are left over,
     * the final visible line becomes "+N more". */
    private fun columns(items: List<String>, lines: Int, count: Int): Pair<String, String> {
        val room = lines * count
        val rows = if (items.size <= room) {
            items.map { "\u2022 $it" }
        } else {
            items.take(room - 1).map { "\u2022 $it" } + "+${items.size - room + 1} more"
        }
        return rows.take(lines).joinToString("\n") to rows.drop(lines).joinToString("\n")
    }
}
