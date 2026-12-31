package io.github.mrx31415.alcova.phone

import android.annotation.SuppressLint
import android.app.Activity
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.ActivityInfo
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imeAnimationSource
import androidx.compose.foundation.layout.imeAnimationTarget
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Status
import io.github.mrx31415.alcova.core.Theme
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** Tells the app which theme the page wears, now and whenever that changes. */
private const val LOOKS = """(()=>{if(window.alcovaLooks)return;window.alcovaLooks=1;const r=document.documentElement,tell=()=>{const d=document.createElement('i');d.style.color='var(--bg)';r.append(d);const c=getComputedStyle(d).color;d.remove();AlcovaApp.looks(c,r.dataset.theme||'',r.dataset.mode==='light')};
new MutationObserver(tell).observe(r,{attributes:true,attributeFilter:['data-theme','data-mode']});tell()})()"""
/** Android's Back closes what lies over the page first, as it does in a browser. */
private const val CLOSE = """(()=>{const d=[...document.querySelectorAll('dialog[open]')].pop();if(!d)return false;if(d.requestClose)d.requestClose();else if(d.dispatchEvent(new Event('cancel',{cancelable:true})))d.close();return true})()"""
private const val PAUSE = "document.querySelectorAll('video').forEach(v=>v.pause())"
private const val WIDE = "(()=>{const v=document.querySelector(':fullscreen video');return !!v&&v.videoWidth>v.videoHeight})()"

/** What the pages may ask of the app: see lib/phone-app.ts. */
private class Asked(val open: () -> Unit, val told: (String, String, Boolean) -> Unit) {
    @JavascriptInterface fun looks(color: String, theme: String, light: Boolean) = told(color, theme, light)
    @JavascriptInterface fun own() = open()
}

/** The web app itself. */
@SuppressLint("SetJavaScriptEnabled") @Composable fun WebPage(a: Alcova, api: Api, own: () -> Unit) {
    val act = LocalActivity.current!!; val origin = Api.origin(api.base)
    var at by rememberSaveable(origin) { mutableStateOf("$origin/") }
    var turn by remember { mutableIntStateOf(0) }
    var trouble by remember { mutableStateOf(false) }
    var behind by remember { mutableStateOf(Ink.bg) }
    var over by remember { mutableStateOf<View?>(null) }
    var leave by remember { mutableStateOf<WebChromeClient.CustomViewCallback?>(null) }
    var picked by remember { mutableStateOf<ValueCallback<Array<Uri>>?>(null) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { picked?.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(it.resultCode, it.data)); picked = null }
    key(turn, api) {
        val web = remember { WebView(act).apply {
            layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            setBackgroundColor(android.graphics.Color.TRANSPARENT)
            settings.javaScriptEnabled = true; settings.domStorageEnabled = true
            // Previews play by themselves, as in a browser.
            settings.mediaPlaybackRequiresUserGesture = false
            settings.allowFileAccess = false; settings.allowContentAccess = false
            // The room for Android's bars is made around it.
            ViewCompat.setOnApplyWindowInsetsListener(this) { _, _ -> WindowInsetsCompat.CONSUMED }
            addJavascriptInterface(Asked({ post { own() } }) { c, t, light -> post {
                Regex("[0-9.]+").findAll(c).map { it.value.toFloat() }.toList().takeIf { it.size >= 3 && c.startsWith("rgb") }?.let { (r, g, b) -> behind = Color(r / 255, g / 255, b / 255) }
                // The lock looks the same.
                if (t.isNotEmpty() && (Theme.of(t) != a.theme || light != a.light)) a.wear(Theme.of(t), light)
            } }, "AlcovaApp")
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(v: WebView, q: WebResourceRequest): Boolean {
                    val u = q.url; if (!q.isForMainFrame || "${u.scheme}://${u.encodedAuthority}" == origin) return false
                    // Other websites open in the browser.
                    if (u.scheme in setOf("http", "https", "mailto")) try { act.startActivity(Intent(Intent.ACTION_VIEW, u)) } catch (_: ActivityNotFoundException) {}
                    return true
                }
                override fun shouldInterceptRequest(v: WebView, q: WebResourceRequest) = null.also {
                    // Signed out in the page: the app has its own page to sign in again. It asks once the server has heard.
                    if (q.method == "DELETE" && q.url.path?.startsWith("/api/v1/sessions") == true) v.postDelayed({ a.open() }, 1200)
                }
                override fun doUpdateVisitedHistory(v: WebView, url: String, again: Boolean) { if (url.startsWith("$origin/")) at = url }
                override fun onPageFinished(v: WebView, url: String) { v.evaluateJavascript(LOOKS, null) }
                override fun onReceivedError(v: WebView, q: WebResourceRequest, e: WebResourceError) { if (q.isForMainFrame) trouble = true }
                // Android may stop it to get memory back. Then it starts again where it was.
                override fun onRenderProcessGone(v: WebView, d: RenderProcessGoneDetail): Boolean { over = null; turn++; return true }
            }
            webChromeClient = object : WebChromeClient() {
                override fun onShowCustomView(v: View, c: CustomViewCallback) {
                    over = v; leave = c
                    // The page only counts as full a moment later. A wide video turns the phone, as in a browser.
                    postDelayed({ evaluateJavascript(WIDE) { if (it == "true" && over != null) act.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE } }, 250)
                }
                override fun onHideCustomView() { over = null; leave = null; act.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
                override fun onShowFileChooser(v: WebView, c: ValueCallback<Array<Uri>>, p: FileChooserParams): Boolean {
                    picked?.onReceiveValue(null); picked = c
                    return try { pick.launch(p.createIntent()); true } catch (_: ActivityNotFoundException) { picked = null; false }
                }
            }
            setDownloadListener { url, agent, kind, type, _ -> if (Build.VERSION.SDK_INT >= 29 && url.startsWith("$origin/")) {
                val name = URLUtil.guessFileName(url, kind, type)
                act.getSystemService(DownloadManager::class.java).enqueue(DownloadManager.Request(Uri.parse(url)).setTitle(name).addRequestHeader("Cookie", CookieManager.getInstance().getCookie(origin) ?: "").addRequestHeader("User-Agent", agent)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED).setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name))
                Toast.makeText(act, "Saving $name in Downloads", Toast.LENGTH_SHORT).show()
            } else Toast.makeText(act, "This can't be saved from the app", Toast.LENGTH_SHORT).show() }
        } }
        DisposableEffect(web) {
            // The server takes the app's token as a browser's cookie as well.
            val jar = CookieManager.getInstance(); val end = if (origin.startsWith("https:")) "; Secure" else ""
            jar.setCookie(origin, "alcova_session=${api.token ?: ""}; Path=/; HttpOnly; SameSite=Lax; Max-Age=${if (api.token == null) 0 else 34_560_000}$end") { web.loadUrl(at) }
            onDispose { act.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED; (web.parent as? ViewGroup)?.removeView(web); web.destroy() }
        }
        // Paused by the page itself, which then also tells the server how far it was. Once out of sight that comes too late:
        // the engine only holds the video then, and lets it go on behind the lock.
        LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { web.evaluateJavascript(PAUSE, null) }
        LifecycleEventEffect(Lifecycle.Event.ON_STOP) { web.evaluateJavascript(PAUSE, null); web.onPause() }
        LifecycleEventEffect(Lifecycle.Event.ON_START) { web.onResume(); if (a.locked) web.evaluateJavascript(PAUSE, null) }
        BackHandler { if (over != null) web.evaluateJavascript("document.exitFullscreen()", null) else web.evaluateJavascript(CLOSE) { if (it != "true") { if (web.canGoBack()) web.goBack() else act.moveTaskToBack(true) } } }
        LaunchedEffect(over != null) {
            val bars = WindowCompat.getInsetsController(act.window, act.window.decorView)
            bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (over != null) bars.hide(WindowInsetsCompat.Type.systemBars()) else bars.show(WindowInsetsCompat.Type.systemBars())
        }
        Box(Modifier.fillMaxSize().background(behind).windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout).union(keyboard()))) { AndroidView({ web }, Modifier.fillMaxSize()) }
        over?.let { v -> key(v) { Box(Modifier.fillMaxSize().background(Color.Black)) { AndroidView({ (v.parent as? ViewGroup)?.removeView(v); v }, Modifier.fillMaxSize()) } } }
        // The network often comes a moment after the phone is picked up.
        if (trouble) LaunchedEffect(web) { while (true) { delay(2500); if (withContext(Dispatchers.IO) { runCatching { api.get<Status>("/status") }.isSuccess }) { trouble = false; web.loadUrl(at); break } } }
        if (trouble) Box(Modifier.fillMaxSize().background(Ink.bg)) { Middle { Heading("No connection"); Dim("Alcova at $origin doesn't answer."); Press("Try again", { trouble = false; web.loadUrl(at) }, strong = true); Press("Another server", a::otherServer) } }
    }
}

/** The keyboard's height once it has slid in, and none as soon as it starts to leave. Making the page smaller at each step of the way would flicker, and what changes is behind the keyboard. */
@OptIn(ExperimentalLayoutApi::class) @Composable private fun keyboard(): WindowInsets { val from = WindowInsets.imeAnimationSource; val to = WindowInsets.imeAnimationTarget; val d = LocalDensity.current; return WindowInsets(bottom = minOf(from.getBottom(d), to.getBottom(d))) }

/** What belongs to the app and not to the web pages. */
@Composable fun OwnPage(a: Alcova, api: Api, close: () -> Unit) {
    BackHandler(onBack = close)
    Box(Modifier.fillMaxSize().background(Ink.bg)) { Over("This app", close) { Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(Side), Arrangement.spacedBy(14.dp)) {
        Heading("Lock"); Dim(if (a.locked) "Alcova asks for your ${if (a.drawn) "pattern" else "code"} whenever it is opened." else "A code or a pattern keeps others who use this phone out.")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Press(if (a.locked && !a.drawn) "Change the code" else "Lock with a code", { a.newCode() }); Press(if (a.locked && a.drawn) "Change the pattern" else "Lock with a pattern", { a.newCode(true) })
            if (a.locked) Press("Remove the lock", a::unlock)
        }
        Heading("Server", Modifier.padding(top = 8.dp)); Dim(Api.origin(api.base))
        if (api.token != null) Press("Sign out", { close(); a.signOut() }); Press("Another server", { close(); a.otherServer() })
    } } }
}
