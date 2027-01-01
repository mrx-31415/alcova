package io.github.mrx31415.alcova.shared

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.os.Build
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import io.github.mrx31415.alcova.core.Keep
import io.github.mrx31415.alcova.core.NewVersion
import io.github.mrx31415.alcova.core.Updates
import io.github.mrx31415.alcova.core.can
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient

/** New versions of this app. It looks once a day, and nothing is installed before someone here and then Android's own question said yes. */
class Update(private val app: AlcovaApp, private val keep: Keep, private val scope: CoroutineScope) {
    var on by mutableStateOf(keep.lookForNew); private set
    var found by mutableStateOf<NewVersion?>(null); private set
    /** How far the download is, while it runs. */
    var part by mutableStateOf<Float?>(null); private set
    var note by mutableStateOf<String?>(null); private set
    val version: String get() = app.version
    /** Whether it looks for them itself at all. */
    val own get() = app.releases != null
    private val updates = app.releases?.let { Updates(OkHttpClient(), it) }
    private val done = "${app.packageName}.INSTALLED"
    private var looked = 0L

    fun turn(v: Boolean) { on = v; keep.lookForNew = v; note = null; if (v) look(true) else found = null }
    /** Whether it worked is only said to someone who asked. */
    fun look(asked: Boolean = false) {
        val now = android.os.SystemClock.elapsedRealtime()
        if (updates == null || !on || part != null || !asked && looked != 0L && now - looked < 24 * 60 * 60 * 1000) return
        looked = now
        scope.launch {
            try { found = updates.look(app.file, version, Build.VERSION.SDK_INT); note = if (asked && found == null) "This is the newest version" else null }
            catch (e: CancellationException) { throw e } catch (_: Exception) { looked = 0; if (asked) note = "Couldn't ask for new versions" }
        }
    }

    fun install() {
        val n = found ?: return
        if (part != null || updates == null) return
        part = 0f; note = null
        scope.launch {
            val installer = app.packageManager.packageInstaller; var id: Int? = null
            try {
                val p = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply { setAppPackageName(app.packageName) }
                id = installer.createSession(p)
                installer.openSession(id).use { s ->
                    // Closed only once it is all there and is what was announced. Otherwise nothing is handed over.
                    s.openWrite("app.apk", 0, n.size).use { updates.fetch(n, it) { x -> part = x }; s.fsync(it) }
                    // Android finds it by its name, which has to be the app's.
                    updates.list(n)?.let { l -> s.openWrite("app.dm", 0, l.size.toLong()).use { it.write(l); s.fsync(it) } }
                    listen()
                    s.commit(PendingIntent.getBroadcast(app, id, Intent(done).setPackage(app.packageName), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE).intentSender)
                }
            } catch (e: Exception) {
                id?.let { runCatching { installer.abandonSession(it) } }
                part = null; if (e is CancellationException) throw e
                note = e.message ?: "The update didn't work"
            }
        }
    }

    private var listening = false
    private fun listen() {
        if (listening) return
        listening = true
        ContextCompat.registerReceiver(app, object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                when (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                    // Android's own question. Someone just pressed the button, so the app is in front and may show it.
                    PackageInstaller.STATUS_PENDING_USER_ACTION -> { part = null; IntentCompat.getParcelableExtra(i, Intent.EXTRA_INTENT, Intent::class.java)?.let { runCatching { app.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) } } }
                    PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> part = null
                    PackageInstaller.STATUS_FAILURE_CONFLICT, PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> { part = null; note = "This is a trial version, which can't be updated. Uninstall it, and install the app from Alcova's releases" }
                    else -> { part = null; note = "Android didn't install it" }
                }
            }
        }, IntentFilter(done), ContextCompat.RECEIVER_NOT_EXPORTED)
    }
}
