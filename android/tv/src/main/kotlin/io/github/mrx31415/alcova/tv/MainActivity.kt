package io.github.mrx31415.alcova.tv

import android.annotation.SuppressLint
import android.app.ActivityManager
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Door
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Tab
import kotlinx.coroutines.delay

class MainActivity : ComponentActivity() {
    private val alcova: Alcova by viewModels()
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Made here, as it puts on the chosen theme: while drawing would be too late for what is drawn already.
        val alcova = alcova
        setContent {
            Look(alcova) {
                val menus = remember { Menus() }
                CompositionLocalProvider(LocalMenus provides menus) { Box(Modifier.fillMaxSize()) { App(alcova); MenuOver(menus, alcova.pages.last()); alcova.asking?.let { LockPage(alcova, it) { moveTaskToBack(true) } } } }
            }
            // The list of apps used last shows a picture of each.
            LaunchedEffect(alcova.locked) { getSystemService(ActivityManager::class.java).appTasks.forEach { it.setExcludeFromRecents(alcova.locked) } }
        }
    }
    override fun onStop() { super.onStop(); alcova.away() }
    // Android says that it stopped some seconds later, and someone may be back by then.
    override fun onUserLeaveHint() { super.onUserLeaveHint(); alcova.away() }

    /** While a code is asked for no button reaches what lies under it. */
    @SuppressLint("RestrictedApi") // Android's own method for this. Only the library's copy in between is marked as internal.
    override fun dispatchKeyEvent(e: KeyEvent): Boolean {
        if (e.action == KeyEvent.ACTION_UP && e.keyCode == half) { half = 0; return true }
        if (alcova.asking == null || e.keyCode == KeyEvent.KEYCODE_BACK) return super.dispatchKeyEvent(e)
        if (e.action == KeyEvent.ACTION_DOWN && e.repeatCount == 0) {
            half = e.keyCode
            if (e.keyCode in listOf(KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER)) alcova.codeDone() else codeOf(e.keyCode)?.let(alcova::press)
        }
        return true
    }
    /** The button that was pressed for the code. Letting go of it isn't for the page either. */
    private var half = 0
}

@Composable fun App(a: Alcova) {
    when (val d = a.door) {
        Door.Opening -> Box(Modifier.fillMaxSize())
        is Door.Address -> AddressPage(d.typed, d.problem, a::connect)
        is Door.Trouble -> TroublePage(d.problem, { a.open() }, a::otherServer)
        is Door.SignIn -> SignInPage(d.api, a.device, { a.signedIn(d.api, it) }, a::otherServer)
        is Door.In -> {
            BackHandler(a.pages.size > 1 || a.tab != Tab.Home) { a.back() }
            LifecycleEventEffect(Lifecycle.Event.ON_START) { a.refresh() }
            // Each page keeps how far it was scrolled while another is over it.
            val kept = rememberSaveableStateHolder(); val i = a.pages.lastIndex
            kept.SaveableStateProvider(i) {
                key(i, a.pages[i]) {
                    val on = remember { a.pages[i].also { it.wanted = it.focus } }
                    // It may be gone by now, and then it is no longer waited for.
                    LaunchedEffect(Unit) { delay(1500); on.wanted = null }
                    when (val p = on) {
                        is Page.Main -> MainPage(a, d.api, p)
                        is Page.Scene -> ScenePage(a, d.api, p)
                        is Page.Some -> SomePage(a, d.api, p)
                        is Page.Screen -> ScreenPage(a, d.api, p)
                        is Page.Made -> MadePage(a, d.api, p)
                        is Page.Person -> PersonPage(a, d.api, p)
                        is Page.Plugin -> PluginPage(a, d.api, p)
                        is Page.Compare -> ComparePage(a, d.api, p)
                        is Page.Seen -> SeenPage(a, d.api, p)
                        is Page.Play -> PlayPage(a, d.api, p, { a.asking == null }) { a.back() }
                    }
                }
            }
        }
    }
}

@Composable fun TroublePage(problem: String, again: () -> Unit, other: () -> Unit) = Column(Modifier.fillMaxSize(), Arrangement.spacedBy(androidx.compose.ui.unit.Dp(20f), Alignment.CenterVertically), Alignment.CenterHorizontally) {
    Heading("No connection"); Dim("$problem.")
    Press("Try again", again, Modifier.remembered(Page.Main(), "again", true), strong = true); Press("Another server", other)
}
