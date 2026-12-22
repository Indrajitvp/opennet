// opennet's Android activity (Dioxus.toml: application.android_main_activity).
//
// Adds one thing to Dioxus' default activity: a JavaScript bridge,
// `window.OpennetAndroid`, that the Rust app reaches through
// `document::eval`. No JNI and no unsafe Rust needed.
//
// Google's native account sheet (Credential Manager) instead of the browser:
//   JS -> Kotlin:  OpennetAndroid.googleSignIn(webClientId, hashedNonce)
//   Kotlin -> JS:  window.__opennetGoogle(jsonString)
//     {"idToken": "..."}                 on success
//     {"error": "cancelled" | "no_account" | "<message>"} otherwise
//
// Syllabus PDFs (the WebView cannot show PDFs; Android's PdfRenderer can):
//   OpennetAndroid.pdfPageCount(path) -> page count, or -1
//   OpennetAndroid.pdfPage(path, index, widthPx) -> "data:image/jpeg;base64,..." or ""
//   Only files inside the app's own data folder are opened.
//
// Background notifications and campus presence (src/background/):
//   OpennetAndroid.configureBackground(json)  alarms + campus geofence
//   OpennetAndroid.requestNotifications()      POST_NOTIFICATIONS (Android 13+)
//   OpennetAndroid.requestBackgroundLocation() location "Allow all the time"
//   OpennetAndroid.campusStatus()              campus sharing health (JSON, Settings check)
//   OpennetAndroid.campusAction(name)          open a settings page / ask / re-register
//   OpennetAndroid.runBackgroundNow(kind)      Settings → Developer test jobs (answers a status)
//   Alarms and geofence events run BgJobService in its own ":bg" process,
//   which calls Rust through JNI (NativeBg.run) and posts what it returns.
//   The receivers and the service are declared by tools/android-release.sh.

package dev.dioxus.main

import android.Manifest
import android.app.AlarmManager
import android.app.AlertDialog
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.PersistableBundle
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import android.util.Base64
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.location.LocationManagerCompat
import androidx.credentials.CredentialManager
import androidx.credentials.CustomCredential
import androidx.credentials.GetCredentialRequest
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.NoCredentialException
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.location.Geofence
import com.google.android.gms.location.GeofenceStatusCodes
import com.google.android.gms.location.GeofencingEvent
import com.google.android.gms.location.GeofencingRequest
import com.google.android.gms.location.LocationRequest
import com.google.android.gms.location.LocationResult
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import com.google.android.libraries.identity.googleid.GoogleIdTokenCredential
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Calendar
import kotlin.concurrent.thread

// Must match [android] identifier in Dioxus.toml (dx's generated Kotlin uses
// BuildConfig from this package). Fork and farewell builds rewrite both;
// see release.yml.
typealias BuildConfig = io.github.opennet_sastra.opennet.BuildConfig

class MainActivity : WryActivity() {
    private val scope = MainScope()
    private var webView: WebView? = null

    // Background location can only be asked for once fine location is
    // granted (Android 11+ sends the user to the settings page for it).
    private var wantBackgroundLocation = false
    // A background-location prompt (or our explanation before it) is up.
    private var askingBackground = false
    private val permissions =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
            if (wantBackgroundLocation) {
                wantBackgroundLocation = false
                when {
                    result[Manifest.permission.ACCESS_FINE_LOCATION] == true -> {
                        explainBackgroundLocation()
                        return@registerForActivityResult
                    }
                    // Android 12+: "Approximate" only. The geofence needs precise.
                    result[Manifest.permission.ACCESS_COARSE_LOCATION] == true -> {
                        settingsDialog(
                            "Turn on precise location",
                            "Sharing your campus building needs precise location. " +
                                "In Settings, open Permissions → Location, turn on " +
                                "\"Use precise location\" and choose \"Allow all the time\".",
                        )
                        return@registerForActivityResult
                    }
                }
            }
            if (result.containsKey(Manifest.permission.ACCESS_BACKGROUND_LOCATION)) {
                askingBackground = false
                // Refused, and Android won't show its prompt again: only the
                // settings page can grant it now.
                if (result[Manifest.permission.ACCESS_BACKGROUND_LOCATION] != true &&
                    !shouldShowRequestPermissionRationale(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
                ) {
                    settingsDialog(
                        "Allow location all the time",
                        "To share your campus building while opennet is closed, open " +
                            "Permissions → Location in Settings and choose \"Allow all the time\".",
                    )
                }
            }
            // A new grant may let the geofence register now.
            BgSchedule.apply(this)
        }

    private fun granted(permission: String) =
        ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED

    /**
     * Says why opennet wants location all the time (Google Play's prominent
     * disclosure), then shows Android's prompt. Android 11+ opens the
     * location settings page instead of a dialog; the text says what to pick.
     */
    private fun explainBackgroundLocation() {
        if (Build.VERSION.SDK_INT < 29 || granted(Manifest.permission.ACCESS_BACKGROUND_LOCATION)) {
            BgSchedule.apply(this)
            return
        }
        if (askingBackground || isFinishing) return
        askingBackground = true
        AlertDialog.Builder(this)
            .setTitle("Allow location all the time")
            .setMessage(
                "opennet uses your location in the background, even when the app is closed, " +
                    "to share the campus building you are in with the friends you added. " +
                    "It only checks while you are inside the campus, and only your building " +
                    "is shared, never your exact location. Turn it off any time in " +
                    "Settings → Notifications.\n\nOn the next screen, choose \"Allow all the time\".",
            )
            .setPositiveButton("Continue") { _, _ ->
                permissions.launch(arrayOf(Manifest.permission.ACCESS_BACKGROUND_LOCATION))
            }
            .setNegativeButton("Not now") { _, _ -> askingBackground = false }
            .setOnCancelListener { askingBackground = false }
            .show()
    }

    /** A dialog with an "Open settings" button for this app's settings page. */
    private fun settingsDialog(title: String, message: String) {
        if (isFinishing) return
        askingBackground = true
        AlertDialog.Builder(this)
            .setTitle(title)
            .setMessage(message)
            .setPositiveButton("Open settings") { _, _ ->
                askingBackground = false
                startActivity(
                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                )
            }
            .setNegativeButton("Not now") { _, _ -> askingBackground = false }
            .setOnCancelListener { askingBackground = false }
            .show()
    }

    override fun onResume() {
        super.onResume()
        // A permission granted in Settings, or location switched back on
        // (which drops every geofence): register the geofence again.
        BgSchedule.apply(this)
    }

    override fun onWebViewCreate(webView: WebView) {
        this.webView = webView
        // region Home widgets
        acceptWidgetTap(intent)
        // endregion Home widgets
        webView.addJavascriptInterface(Bridge(), "OpennetAndroid")
    }

    // region Home widgets
    // Cold starts can arrive well before the signed-in router exists. Store
    // only the destination, and consume it exactly once on the bridge thread.
    private val widgetTap = java.util.concurrent.atomic.AtomicReference<String?>()
    private val WIDGET_TAPS = Regex("attendance|timetable|home|mess:picker|mess:\\d{4}-\\d{2}-\\d{2}")

    private fun acceptWidgetTap(source: Intent) {
        if (source.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        val target = source.getStringExtra("opennet_widget") ?: return
        source.removeExtra("opennet_widget")
        if (WIDGET_TAPS.matches(target)) widgetTap.set(target)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        acceptWidgetTap(intent)
        webView?.evaluateJavascript("window.__opennetWidget && window.__opennetWidget()", null)
    }
    // endregion Home widgets

    override fun onDestroy() {
        scope.cancel()
        webView = null
        super.onDestroy()
    }

    private fun reply(result: JSONObject) {
        val json = JSONObject.quote(result.toString())
        runOnUiThread {
            webView?.evaluateJavascript(
                "window.__opennetGoogle && window.__opennetGoogle($json)",
                null,
            )
        }
    }

    /** Opens `path` only if it lies inside this app's data folder. */
    private fun <T> withPdf(path: String, block: (PdfRenderer) -> T): T? {
        val file = File(path).canonicalFile
        val root = (filesDir.parentFile ?: filesDir).canonicalFile
        if (!file.path.startsWith(root.path + File.separator) || !file.isFile) return null
        return synchronized(pdfLock) {
            try {
                ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
                    PdfRenderer(fd).use(block)
                }
            } catch (e: Exception) {
                null
            }
        }
    }

    private val pdfLock = Any()

    inner class Bridge {
        // region Home widgets
        @JavascriptInterface
        fun takeWidgetTap(): String? = widgetTap.getAndSet(null)

        @JavascriptInterface
        fun refreshWidgets(clear: Boolean) = invalidateWidgets(applicationContext, clear)
        // endregion Home widgets

        /** Number of pages, or -1 if the file cannot be read. */
        @JavascriptInterface
        fun pdfPageCount(path: String): Int = withPdf(path) { it.pageCount } ?: -1

        /** One page as a JPEG data URL `width` pixels wide, or "" on failure. */
        @JavascriptInterface
        fun pdfPage(path: String, index: Int, width: Int): String = withPdf(path) { pdf ->
            if (index !in 0 until pdf.pageCount) return@withPdf ""
            pdf.openPage(index).use { page ->
                val w = width.coerceIn(200, 2400)
                val h = (w.toLong() * page.height / page.width.coerceAtLeast(1)).toInt().coerceIn(1, 6000)
                val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
                try {
                    bitmap.eraseColor(Color.WHITE)
                    page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    val out = ByteArrayOutputStream()
                    bitmap.compress(Bitmap.CompressFormat.JPEG, 88, out)
                    "data:image/jpeg;base64," + Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
                } finally {
                    bitmap.recycle()
                }
            }
        } ?: ""

        /** Stores the background schedule (JSON from src/background/prefs.rs) and applies it. */
        @JavascriptInterface
        fun configureBackground(json: String) {
            BgSchedule.configure(applicationContext, json)
        }

        /**
         * Settings → Developer: runs a test job (`test_rollcall` / `test_daily`)
         * now. Puts up a "Test running" notification, which the job's result
         * replaces. Answers "ok", "ok:never_ran" / "ok:died" / "ok:crashed:..."
         * (how the previous test ended), "asking" (permission prompt shown),
         * "notifications_off", "channel_off", or what went wrong
         * (src/background/prefs.rs turns these into a toast).
         */
        @JavascriptInterface
        fun runBackgroundNow(kind: String): String = try {
            startTest(kind)
        } catch (e: Throwable) {
            "error: $e"
        }

        private fun startTest(kind: String): String {
            val context = applicationContext
            val channel = Notices.channelFor(kind) ?: return "unknown test $kind"
            if (Build.VERSION.SDK_INT >= 33 && !granted(Manifest.permission.POST_NOTIFICATIONS)) {
                runOnUiThread { permissions.launch(arrayOf(Manifest.permission.POST_NOTIFICATIONS)) }
                return "asking"
            }
            Notices.problem(context, channel)?.let { return it }
            val previous = BgTests.previous(context)
            Notices.postOne(
                context,
                Notices.TEST_ID,
                channel,
                "Test running…",
                "Checking the portal. The result replaces this in about a minute.",
            )?.let { return "couldn't post a notification: $it" }
            BgTests.mark(context, "pending")
            BgJobs.enqueue(context, kind, "")?.let { why ->
                BgTests.done(context)
                Notices.postOne(context, Notices.TEST_ID, channel, "Test couldn't start", why)
                return "Android refused to schedule the job: $why"
            }
            return "ok$previous"
        }

        /** Asks for the notification permission where Android needs one (13+). */
        @JavascriptInterface
        fun requestNotifications() {
            if (Build.VERSION.SDK_INT >= 33 && !granted(Manifest.permission.POST_NOTIFICATIONS)) {
                runOnUiThread { permissions.launch(arrayOf(Manifest.permission.POST_NOTIFICATIONS)) }
            }
        }

        /**
         * Fine location first, then "Allow all the time" (for the campus
         * geofence). Called on every launch while campus sharing is on, so it
         * keeps asking until granted; does nothing once it is.
         */
        @JavascriptInterface
        fun requestBackgroundLocation() {
            runOnUiThread {
                if (askingBackground) return@runOnUiThread
                if (granted(Manifest.permission.ACCESS_FINE_LOCATION)) {
                    explainBackgroundLocation()
                } else {
                    wantBackgroundLocation = true
                    permissions.launch(
                        arrayOf(
                            Manifest.permission.ACCESS_FINE_LOCATION,
                            Manifest.permission.ACCESS_COARSE_LOCATION,
                        ),
                    )
                }
            }
        }

        /** Campus sharing health for Settings (JSON, see `Campus.status`). */
        @JavascriptInterface
        fun campusStatus(): String = try {
            Campus.status(applicationContext).toString()
        } catch (e: Throwable) {
            JSONObject().put("bridge_error", e.toString()).toString()
        }

        /**
         * Settings' fix-it buttons: "app_settings", "location_settings",
         * "battery_settings", "ask" (location all the time), "retry"
         * (register the geofence now). Answers "ok" or what went wrong.
         */
        @JavascriptInterface
        fun campusAction(name: String): String {
            try {
                when (name) {
                    "app_settings" -> openSettings(
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)),
                    )
                    "location_settings" -> openSettings(Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS))
                    "battery_settings" -> openSettings(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
                    "ask" -> requestBackgroundLocation()
                    "retry" -> BgSchedule.apply(applicationContext)
                    else -> return "unknown action $name"
                }
                return "ok"
            } catch (e: Throwable) {
                return e.toString()
            }
        }

        private fun openSettings(intent: Intent) {
            runOnUiThread { startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        }

        /** Shows Google's account sheet; answers through `window.__opennetGoogle`. */
        @JavascriptInterface
        fun googleSignIn(webClientId: String, hashedNonce: String) {
            scope.launch {
                // The "Sign in with Google" button flow: always shows the
                // account picker (and lets the user add an account), unlike
                // GetGoogleIdOption, which answers "no credentials" whenever
                // One Tap has nothing to suggest.
                val option = GetSignInWithGoogleOption.Builder(webClientId)
                    .setNonce(hashedNonce)
                    .build()
                val request = GetCredentialRequest.Builder()
                    .addCredentialOption(option)
                    .build()
                val result = JSONObject()
                try {
                    val response = CredentialManager.create(this@MainActivity)
                        .getCredential(this@MainActivity, request)
                    val credential = response.credential
                    if (credential is CustomCredential &&
                        credential.type == GoogleIdTokenCredential.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL
                    ) {
                        val google = GoogleIdTokenCredential.createFrom(credential.data)
                        result.put("idToken", google.idToken)
                    } else {
                        result.put("error", "Google returned an unexpected credential.")
                    }
                } catch (e: GetCredentialCancellationException) {
                    result.put("error", "cancelled")
                } catch (e: NoCredentialException) {
                    result.put("error", "no_account")
                } catch (e: GetCredentialException) {
                    result.put("error", e.message ?: e.type)
                } catch (e: Exception) {
                    result.put("error", e.message ?: e.javaClass.simpleName)
                }
                reply(result)
            }
        }
    }
}

// ── Background work ─────────────────────────────────────────────────────────

/** The Rust side of the background jobs (src/background/android.rs). */
object NativeBg {
    init {
        System.loadLibrary("main")
    }

    /** Runs one job; returns the notifications to post as a JSON array. */
    @JvmStatic
    external fun run(context: Context, kind: String, arg: String): String

    // region Home widgets
    @JvmStatic
    external fun widgets(context: Context, dark: Boolean): String
    // endregion Home widgets
}

// region Home widgets
// No student data crosses the broadcast boundary. The provider reads the
// current account directly in :bg, even when a previous account finished a job.
private fun invalidateWidgets(context: Context, clear: Boolean = false) {
    context.sendBroadcast(
        Intent("dev.dioxus.main.REFRESH_WIDGETS").setPackage(context.packageName)
            .putExtra("clear", clear),
    )
}
// endregion Home widgets

/** Alarms and the campus geofence from the schedule the app last sent. */
object BgSchedule {
    private const val PREFS = "opennet_background"
    private const val KEY = "schedule"
    const val ACTION_ALARM = "dev.dioxus.main.BG_ALARM"
    const val EXTRA_KIND = "kind"
    const val EXTRA_ARG = "arg"
    private const val ROLLCALL_CODE = 100 // + index
    private const val MAX_ROLLCALL = 4
    private const val DAILY_CODE = 200
    private const val CLASS_CODE = 400 // + index
    private const val REARM_CODE = 500
    /** Watchdog alarm that only re-registers the geofence (no job). */
    const val KIND_REARM = "geofence_rearm"
    private const val MAX_CLASS = 24 // src/background/class_alerts.rs MAX_ALARMS

    fun configure(context: Context, json: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, json).apply()
        apply(context)
    }

    /** (Re)schedules every alarm for its next occurrence and (re)registers the geofence. */
    fun apply(context: Context) {
        val json = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null) ?: return
        val schedule = try {
            JSONObject(json)
        } catch (e: Exception) {
            return
        }
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        for (i in 0 until MAX_ROLLCALL) alarms.cancel(alarm(context, "rollcall", ROLLCALL_CODE + i))
        alarms.cancel(alarm(context, "daily", DAILY_CODE))
        for (i in 0 until MAX_CLASS) alarms.cancel(alarm(context, "class_alert", CLASS_CODE + i))
        alarms.cancel(alarm(context, KIND_REARM, REARM_CODE))

        val rollcall = schedule.optJSONArray("rollcall") ?: JSONArray()
        for (i in 0 until minOf(rollcall.length(), MAX_ROLLCALL)) {
            at(alarms, rollcall.getInt(i), alarm(context, "rollcall", ROLLCALL_CODE + i))
        }
        if (!schedule.isNull("daily")) {
            at(alarms, schedule.getInt("daily"), alarm(context, "daily", DAILY_CODE))
        }
        // Class alerts: one daily alarm per minute; the job gets the minute
        // and works out from today's timetable whether anything is due.
        val classes = schedule.optJSONArray("class_alerts") ?: JSONArray()
        for (i in 0 until minOf(classes.length(), MAX_CLASS)) {
            val minute = classes.getInt(i)
            at(alarms, minute, alarm(context, "class_alert", CLASS_CODE + i, minute.toString()))
        }
        // Android drops geofences when location is switched off (and with
        // Play services data); nothing tells the app when location is back.
        // The watchdog re-registers: hourly while healthy, every 15 minutes
        // after a failure. Inexact, so Android batches it with other wakeups.
        val fence = schedule.optJSONObject("geofence")
        Campus.apply(context, fence)
        if (fence != null) {
            val wait = if (Campus.healthy(context)) Campus.WATCHDOG_MS else Campus.RETRY_MS
            alarms.set(
                AlarmManager.ELAPSED_REALTIME_WAKEUP,
                SystemClock.elapsedRealtime() + wait,
                alarm(context, KIND_REARM, REARM_CODE),
            )
        }
    }

    /** The campus circle from the last schedule, if campus sharing is on. */
    fun geofence(context: Context): JSONObject? {
        val json = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null) ?: return null
        return try {
            JSONObject(json).optJSONObject("geofence")
        } catch (e: Exception) {
            null
        }
    }

    private fun alarm(context: Context, kind: String, code: Int, arg: String = ""): PendingIntent {
        val intent = Intent(context, BgReceiver::class.java)
            .setAction(ACTION_ALARM)
            .putExtra(EXTRA_KIND, kind)
            .putExtra(EXTRA_ARG, arg)
        return PendingIntent.getBroadcast(
            context,
            code,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    /** Next time the clock shows `minutes` after midnight (inexact, Doze-safe). */
    private fun at(alarms: AlarmManager, minutes: Int, intent: PendingIntent) {
        val next = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, minutes / 60)
            set(Calendar.MINUTE, minutes % 60)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
            if (timeInMillis <= System.currentTimeMillis() + 60_000) add(Calendar.DAY_OF_YEAR, 1)
        }
        alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next.timeInMillis, intent)
    }
}

/** Alarm fired, phone rebooted or app updated: queue the job, re-arm the alarms. */
class BgReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == BgSchedule.ACTION_ALARM) {
            intent.getStringExtra(BgSchedule.EXTRA_KIND)
                ?.takeIf { it != BgSchedule.KIND_REARM }
                ?.let { BgJobs.enqueue(context, it, intent.getStringExtra(BgSchedule.EXTRA_ARG) ?: "") }
        }
        BgSchedule.apply(context)
    }
}

object BgJobs {
    private val ids = mapOf(
        "rollcall" to 1,
        "daily" to 2,
        // One id for both: the newest campus event replaces a pending one, so
        // an old on-campus fix can't run after "left campus" and re-share.
        "fix" to 3,
        "left_campus" to 3,
        "test_rollcall" to 5,
        "test_daily" to 6,
    )
    private const val CLASS_JOB_BASE = 10_000 // + minute of the day

    /**
     * Runs `kind` soon, once online (or after two minutes regardless; class
     * alerts at once, as they need no network). Null
     * when scheduled, else why not; never throws (alarm and geofence
     * receivers call this, and an exception there would crash the app).
     */
    fun enqueue(context: Context, kind: String, arg: String): String? {
        // Class alerts get a job id per minute, so two alarms Android delivers
        // together don't replace each other.
        val id = if (kind == "class_alert") {
            CLASS_JOB_BASE + (arg.toIntOrNull() ?: return "bad class_alert minute $arg")
        } else {
            ids[kind] ?: return "unknown job $kind"
        }
        val extras = PersistableBundle().apply {
            putString("kind", kind)
            putString("arg", arg)
        }
        val builder = JobInfo.Builder(id, ComponentName(context, BgJobService::class.java))
            .setExtras(extras)
        val job = if (kind == "class_alert") {
            // Reads only the saved timetable: run now, online or not.
            builder.setOverrideDeadline(0)
        } else {
            builder.setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setOverrideDeadline(2 * 60_000L)
        }.build()
        return try {
            val scheduler = context.getSystemService(JobScheduler::class.java) ?: return "no JobScheduler"
            if (scheduler.schedule(job) == JobScheduler.RESULT_SUCCESS) null else "JobScheduler said no"
        } catch (e: Exception) {
            e.toString()
        }
    }
}

/**
 * How the last developer test ended, so the next press can say. One file:
 * "pending" (asked for, not started yet) → "running" → deleted when done.
 * A crash leaves background-crash.txt (written by src/background/android.rs).
 */
object BgTests {
    private const val STATE = "background-test-state"
    private const val CRASH = "background-crash.txt"
    private const val STALE_MS = 3 * 60_000L

    fun mark(context: Context, state: String) {
        try {
            File(context.filesDir, STATE).writeText(state)
        } catch (e: Exception) {
        }
    }

    fun done(context: Context) {
        File(context.filesDir, STATE).delete()
    }

    /** "", ":never_ran", ":died" or ":crashed:<panic message>". */
    fun previous(context: Context): String {
        val crash = File(context.filesDir, CRASH)
        val state = File(context.filesDir, STATE)
        val stale = state.exists() && System.currentTimeMillis() - state.lastModified() > STALE_MS
        val last = if (stale) (try { state.readText() } catch (e: Exception) { "" }) else ""
        if (crash.exists()) {
            val text = try { crash.readText().take(300) } catch (e: Exception) { "" }
            crash.delete()
            state.delete()
            return ":crashed:$text"
        }
        if (stale) state.delete()
        return when (last) {
            "pending" -> ":never_ran"
            "running" -> ":died"
            else -> ""
        }
    }
}

/** Runs a job in the ":bg" process: Rust decides, this posts the result. */
class BgJobService : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        val kind = params.extras.getString("kind") ?: return false
        val arg = params.extras.getString("arg") ?: ""
        // Developer tests always end in a notification, even when this fails.
        val testChannel = Notices.channelFor(kind)
        if (testChannel != null) BgTests.mark(applicationContext, "running")
        thread(name = "opennet-bg") {
            val out = try {
                NativeBg.run(applicationContext, kind, arg)
            } catch (e: Throwable) {
                if (testChannel != null) {
                    Notices.postOne(applicationContext, Notices.TEST_ID, testChannel, "Test failed", e.toString())
                }
                null
            }
            if (out != null) {
                val posted = Notices.post(applicationContext, out)
                if (testChannel != null && posted == 0) {
                    Notices.postOne(
                        applicationContext,
                        Notices.TEST_ID,
                        testChannel,
                        "Test finished with nothing to show",
                        "The background job returned no notification.",
                    )
                }
            }
            // region Home widgets
            if (kind == "daily" || kind == "test_daily") invalidateWidgets(applicationContext)
            // endregion Home widgets
            if (testChannel != null) BgTests.done(applicationContext)
            jobFinished(params, false)
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean = false
}

/** Posts the notifications Rust returned (src/background/notice.rs). */
object Notices {
    private fun channels(context: Context) {
        if (Build.VERSION.SDK_INT < 26) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        manager.createNotificationChannel(
            NotificationChannel("rollcall", "Hostel roll call", NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            NotificationChannel("attendance", "Daily attendance", NotificationManager.IMPORTANCE_DEFAULT),
        )
        manager.createNotificationChannel(
            NotificationChannel("classes", "Class alerts", NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            NotificationChannel("exams", "Exam reminders", NotificationManager.IMPORTANCE_DEFAULT),
        )
    }

    /** Developer tests (src/background/notice.rs `TEST_ID`). */
    const val TEST_ID = 1003

    /** The channel a developer test reports on; null for other jobs. */
    fun channelFor(kind: String): String? = when (kind) {
        "test_rollcall" -> "rollcall"
        "test_daily" -> "attendance"
        else -> null
    }

    /** Why nothing on `channel` would show: "notifications_off", "channel_off", or null. */
    fun problem(context: Context, channel: String): String? {
        if (!NotificationManagerCompat.from(context).areNotificationsEnabled()) return "notifications_off"
        if (Build.VERSION.SDK_INT >= 26) {
            channels(context)
            val ch = context.getSystemService(NotificationManager::class.java)?.getNotificationChannel(channel)
            if (ch != null && ch.importance == NotificationManager.IMPORTANCE_NONE) return "channel_off"
        }
        return null
    }

    /** Posts the notifications Rust returned; answers how many went up. */
    fun post(context: Context, json: String): Int {
        val list = try {
            JSONArray(json)
        } catch (e: Exception) {
            return 0
        }
        var posted = 0
        for (i in 0 until list.length()) {
            val n = list.optJSONObject(i) ?: continue
            val error = postOne(
                context,
                n.optInt("id"),
                n.optString("channel"),
                n.optString("title"),
                n.optString("body"),
            )
            if (error == null) posted++
        }
        return posted
    }

    /** Posts one notification; null when it went up, else why not. */
    fun postOne(context: Context, id: Int, channel: String, title: String, body: String): String? {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return "no notification permission"
        }
        channels(context)
        // The logo outline as the status-bar icon (looked up by name: R's
        // package differs between the release and .dev builds).
        val icon = context.resources.getIdentifier("ic_launcher_foreground", "drawable", context.packageName)
            .takeIf { it != 0 } ?: context.applicationInfo.icon
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName)?.let {
            PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE)
        }
        return try {
            val notification = NotificationCompat.Builder(context, channel)
                .setSmallIcon(icon)
                .setContentTitle(title)
                .setContentText(body)
                .setStyle(NotificationCompat.BigTextStyle().bigText(body))
                .setPriority(
                    if (channel == "rollcall" || channel == "classes") NotificationCompat.PRIORITY_HIGH
                    else NotificationCompat.PRIORITY_DEFAULT,
                )
                .setContentIntent(open)
                .setAutoCancel(true)
                .build()
            NotificationManagerCompat.from(context).notify(id, notification)
            null
        } catch (e: Exception) {
            e.toString()
        }
    }
}

/**
 * The campus geofence and, while inside it, background location updates.
 *
 * Kept working by: re-registering on app open, boot, app update and a
 * watchdog alarm (`BgSchedule.apply`); recording every result and error
 * (`CampusState`, shown in Settings → Check campus sharing); treating a clear
 * fix outside the circle as leaving when Android misses the exit; and
 * clearing the shared building when sharing stops. The server also forgets a
 * building 30 minutes after the last update, so a missed exit can't leave a
 * stale building up for long.
 */
object Campus {
    const val ACTION_GEOFENCE = "dev.dioxus.main.CAMPUS_GEOFENCE"
    const val ACTION_LOCATION = "dev.dioxus.main.CAMPUS_LOCATION"
    const val WATCHDOG_MS = 60 * 60_000L
    const val RETRY_MS = 15 * 60_000L
    private const val FENCE_ID = "campus"
    private const val TAG = "opennet"

    private fun intent(context: Context, action: String, code: Int): PendingIntent =
        PendingIntent.getBroadcast(
            context,
            code,
            Intent(context, CampusReceiver::class.java).setAction(action),
            // Play Services fills in the event, so these must be mutable.
            PendingIntent.FLAG_UPDATE_CURRENT or
                (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0),
        )

    private fun fenceIntent(context: Context) = intent(context, ACTION_GEOFENCE, 300)
    private fun locationIntent(context: Context) = intent(context, ACTION_LOCATION, 301)

    private fun has(context: Context, p: String) =
        ContextCompat.checkSelfPermission(context, p) == PackageManager.PERMISSION_GRANTED

    private fun allowed(context: Context): Boolean =
        has(context, Manifest.permission.ACCESS_FINE_LOCATION) &&
            (Build.VERSION.SDK_INT < 29 || has(context, Manifest.permission.ACCESS_BACKGROUND_LOCATION))

    /** The geofence is registered and no error came after it. */
    fun healthy(context: Context): Boolean = CampusState.prefs(context).getBoolean("watching", false)

    /**
     * Registers the campus circle (`{lat, lon, radius_m}`), or removes it for
     * null / without permission. Stopping after it was watching clears the
     * shared building at once instead of leaving it for the server to expire.
     */
    fun apply(context: Context, circle: JSONObject?) {
        val fences = LocationServices.getGeofencingClient(context)
        if (circle == null || !allowed(context)) {
            val wasWatching = healthy(context) || CampusState.prefs(context).getBoolean("updates", false)
            fences.removeGeofences(fenceIntent(context))
            stopUpdates(context)
            CampusState.stopped(context, if (circle == null) "" else "location permission missing")
            if (wasWatching) BgJobs.enqueue(context, "left_campus", "")
            return
        }
        val fence = Geofence.Builder()
            .setRequestId(FENCE_ID)
            .setCircularRegion(circle.getDouble("lat"), circle.getDouble("lon"), circle.getDouble("radius_m").toFloat())
            .setExpirationDuration(Geofence.NEVER_EXPIRE)
            .setTransitionTypes(Geofence.GEOFENCE_TRANSITION_ENTER or Geofence.GEOFENCE_TRANSITION_EXIT)
            .build()
        // Already inside when (re)registered: Android sends an enter at once,
        // which also restarts location updates that were lost.
        val request = GeofencingRequest.Builder()
            .setInitialTrigger(GeofencingRequest.INITIAL_TRIGGER_ENTER)
            .addGeofence(fence)
            .build()
        try {
            fences.addGeofences(request, fenceIntent(context))
                .addOnSuccessListener { CampusState.registered(context) }
                .addOnFailureListener {
                    // Location off (GEOFENCE_NOT_AVAILABLE), Play services
                    // missing, ...: the watchdog tries again in 15 minutes.
                    Log.w(TAG, "campus geofence not added: $it")
                    CampusState.error(context, describe(it))
                }
        } catch (e: SecurityException) {
            CampusState.error(context, "location permission missing")
        }
    }

    private fun describe(e: Exception): String {
        val code = (e as? com.google.android.gms.common.api.ApiException)?.statusCode
            ?: return e.message ?: e.toString()
        return if (code == GeofenceStatusCodes.GEOFENCE_NOT_AVAILABLE) "location is off"
        else GeofenceStatusCodes.getStatusCodeString(code)
    }

    fun startUpdates(context: Context) {
        if (!allowed(context)) return
        // High accuracy: fixes worse than 50 m are ignored (src/background/campus.rs).
        val request = LocationRequest.Builder(Priority.PRIORITY_HIGH_ACCURACY, 5 * 60_000L)
            .setMinUpdateIntervalMillis(2 * 60_000L)
            .build()
        try {
            LocationServices.getFusedLocationProviderClient(context)
                .requestLocationUpdates(request, locationIntent(context))
            CampusState.updates(context, true)
        } catch (e: SecurityException) {
            CampusState.error(context, "location permission missing")
        }
    }

    fun stopUpdates(context: Context) {
        LocationServices.getFusedLocationProviderClient(context).removeLocationUpdates(locationIntent(context))
        CampusState.updates(context, false)
    }

    /** Metres from the campus centre minus the radius (negative = inside), or null without a circle. */
    fun beyondEdge(context: Context, location: android.location.Location): Float? {
        val circle = BgSchedule.geofence(context) ?: return null
        val distance = FloatArray(1)
        android.location.Location.distanceBetween(
            circle.getDouble("lat"), circle.getDouble("lon"),
            location.latitude, location.longitude, distance,
        )
        return distance[0] - circle.getDouble("radius_m").toFloat()
    }

    /** Everything Settings → Check campus sharing shows (times in Unix ms). */
    fun status(context: Context): JSONObject {
        val state = CampusState.prefs(context)
        val location = context.getSystemService(android.location.LocationManager::class.java)
        val power = context.getSystemService(PowerManager::class.java)
        val activity = context.getSystemService(android.app.ActivityManager::class.java)
        return JSONObject()
            .put("now", System.currentTimeMillis())
            .put("sdk", Build.VERSION.SDK_INT)
            .put("fine", has(context, Manifest.permission.ACCESS_FINE_LOCATION))
            .put("coarse", has(context, Manifest.permission.ACCESS_COARSE_LOCATION))
            .put(
                "background",
                Build.VERSION.SDK_INT < 29 || has(context, Manifest.permission.ACCESS_BACKGROUND_LOCATION),
            )
            .put("location_on", location != null && LocationManagerCompat.isLocationEnabled(location))
            .put(
                "play_services",
                GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(context) == ConnectionResult.SUCCESS,
            )
            .put("battery_unrestricted", power?.isIgnoringBatteryOptimizations(context.packageName) == true)
            .put("background_restricted", Build.VERSION.SDK_INT >= 28 && activity?.isBackgroundRestricted == true)
            .put("configured", BgSchedule.geofence(context) != null)
            .put("watching", state.getBoolean("watching", false))
            .put("registered_at", state.getLong("registered_at", 0))
            .put("error", state.getString("error", "") ?: "")
            .put("error_at", state.getLong("error_at", 0))
            .put("transition", state.getString("transition", "") ?: "")
            .put("transition_at", state.getLong("transition_at", 0))
            .put("updates", state.getBoolean("updates", false))
            .put("fix_at", state.getLong("fix_at", 0))
            .put("fix_accuracy", state.getFloat("fix_accuracy", 0f).toDouble())
            .put("fix_inside", state.getBoolean("fix_inside", false))
    }
}

/**
 * What the geofence last did, for Settings → Check campus sharing. Written
 * and read in the main process only (the receivers run there), so plain
 * SharedPreferences are consistent.
 */
object CampusState {
    fun prefs(context: Context) = context.getSharedPreferences("opennet_campus", Context.MODE_PRIVATE)

    private fun now() = System.currentTimeMillis()

    fun registered(context: Context) {
        prefs(context).edit().putBoolean("watching", true).putLong("registered_at", now()).apply()
    }

    fun error(context: Context, message: String) {
        prefs(context).edit()
            .putBoolean("watching", false)
            .putString("error", message)
            .putLong("error_at", now())
            .apply()
    }

    fun stopped(context: Context, why: String) {
        prefs(context).edit()
            .putBoolean("watching", false)
            .putString("error", why)
            .putLong("error_at", if (why.isEmpty()) 0 else now())
            .apply()
    }

    fun transition(context: Context, name: String) {
        prefs(context).edit().putString("transition", name).putLong("transition_at", now()).apply()
    }

    fun updates(context: Context, on: Boolean) {
        prefs(context).edit().putBoolean("updates", on).apply()
    }

    fun fix(context: Context, accuracy: Float, inside: Boolean) {
        prefs(context).edit()
            .putLong("fix_at", now())
            .putFloat("fix_accuracy", accuracy)
            .putBoolean("fix_inside", inside)
            .apply()
    }
}

/** Geofence transitions and location updates from Play Services. */
class CampusReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            Campus.ACTION_GEOFENCE -> {
                val event = GeofencingEvent.fromIntent(intent) ?: return
                if (event.hasError()) {
                    // GEOFENCE_NOT_AVAILABLE: location was switched off and
                    // Android dropped the geofence. Updates can't work either;
                    // the watchdog registers again once location is back.
                    val code = event.errorCode
                    CampusState.error(
                        context,
                        if (code == GeofenceStatusCodes.GEOFENCE_NOT_AVAILABLE) "location is off"
                        else GeofenceStatusCodes.getStatusCodeString(code),
                    )
                    if (code == GeofenceStatusCodes.GEOFENCE_NOT_AVAILABLE) Campus.stopUpdates(context)
                    return
                }
                when (event.geofenceTransition) {
                    Geofence.GEOFENCE_TRANSITION_ENTER -> {
                        CampusState.transition(context, "enter")
                        Campus.startUpdates(context)
                        event.triggeringLocation?.let { fix(context, it) }
                    }
                    Geofence.GEOFENCE_TRANSITION_EXIT -> {
                        CampusState.transition(context, "exit")
                        Campus.stopUpdates(context)
                        BgJobs.enqueue(context, "left_campus", "")
                    }
                }
            }
            Campus.ACTION_LOCATION -> {
                LocationResult.extractResult(intent)?.lastLocation?.let { fix(context, it) }
            }
        }
    }

    /**
     * One fix: shared as a grid spot, or, when it is outside the circle by
     * more than its accuracy, handled as leaving (Android can miss the exit
     * event: battery savers, location switched off and on).
     */
    private fun fix(context: Context, location: android.location.Location) {
        val beyond = Campus.beyondEdge(context, location)
        CampusState.fix(context, location.accuracy, beyond != null && beyond <= 0f)
        if (beyond == null || beyond > location.accuracy) {
            CampusState.transition(context, "exit")
            Campus.stopUpdates(context)
            BgJobs.enqueue(context, "left_campus", "")
            return
        }
        BgJobs.enqueue(context, "fix", "${location.latitude},${location.longitude},${location.accuracy}")
    }
}
