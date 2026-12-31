package io.github.mrx31415.alcova.phone

import android.app.ActivityManager
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.core.graphics.drawable.toDrawable
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Behind
import io.github.mrx31415.alcova.shared.Door
import io.github.mrx31415.alcova.shared.Ink

private const val OWN = "io.github.mrx31415.alcova.OWN"

class MainActivity : ComponentActivity() {
    private val alcova: Alcova by viewModels()
    private var own by mutableStateOf(false)
    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); if (intent.action == OWN) own = true }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Made here, as it puts on the chosen theme: while drawing would be too late for what is drawn already.
        val alcova = alcova
        if (savedInstanceState == null && intent.action == OWN) own = true
        getSystemService(ShortcutManager::class.java)?.dynamicShortcuts = listOf(ShortcutInfo.Builder(this, "own").setShortLabel("Lock and server").setIcon(Icon.createWithResource(this, R.mipmap.icon)).setIntent(Intent(OWN, null, this, MainActivity::class.java)).build())
        setContent {
            // The signs in Android's own bars have to be seen on the page's colour.
            LaunchedEffect(alcova.light) { val c = android.graphics.Color.TRANSPARENT; val s = if (alcova.light) SystemBarStyle.light(c, c) else SystemBarStyle.dark(c); enableEdgeToEdge(s, s) }
            Look { Box {
                // Under the lock nothing can be read out either.
                Box(if (alcova.asking != null) Modifier.clearAndSetSemantics {} else Modifier) { if (alcova.door !is Door.In) Behind(alcova); App(alcova) { own = true }; (alcova.door as? Door.In)?.let { if (own) OwnPage(alcova, it.api) { own = false } } }
                alcova.asking?.let { LockPage(alcova, it) { moveTaskToBack(true) } }
            } }
            // Under a lock Android has no picture to show while the app comes back, only this colour.
            val bg = Ink.bg.toArgb()
            LaunchedEffect(bg) { window.setBackgroundDrawable(bg.toDrawable()); if (Build.VERSION.SDK_INT >= 33) setTaskDescription(ActivityManager.TaskDescription.Builder().setBackgroundColor(bg).build()) }
            // The list of apps used last shows a picture of each.
            LaunchedEffect(alcova.locked) {
                if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(!alcova.locked)
                else if (alcova.locked) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE) else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            }
        }
    }
    override fun onStart() { super.onStart(); alcova.update.look() }
    override fun onStop() { super.onStop(); alcova.away() }
    // Android says that it stopped some seconds later, and someone may be back by then.
    override fun onUserLeaveHint() { super.onUserLeaveHint(); alcova.away() }
}

@Composable fun App(a: Alcova, own: () -> Unit) {
    when (val d = a.door) {
        Door.Opening -> Box(Modifier.fillMaxSize())
        is Door.Address -> AddressPage(d.typed, d.problem, a::connect)
        is Door.Trouble -> Middle { Heading("No connection"); Dim("${d.problem}."); Press("Try again", { a.open() }, strong = true); Press("Another server", a::otherServer) }
        is Door.SignIn -> SignInPage(d.api, a.device, { a.signedIn(d.api, it) }, a::otherServer)
        is Door.In -> WebPage(a, d.api, own)
    }
}
