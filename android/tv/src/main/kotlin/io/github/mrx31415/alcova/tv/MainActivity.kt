package io.github.mrx31415.alcova.tv

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect

class MainActivity : ComponentActivity() {
    private val alcova: Alcova by viewModels()
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent { Look { App(alcova) } }
    }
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
                    when (val p = a.pages[i]) {
                        is Page.Main -> MainPage(a, d.api, p)
                        is Page.Scene -> ScenePage(a, d.api, p)
                        is Page.Play -> PlayPage(d.api, p.id, p.at) { a.back() }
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
