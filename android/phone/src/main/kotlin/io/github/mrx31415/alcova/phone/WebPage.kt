package io.github.mrx31415.alcova.phone

import android.annotation.SuppressLint
import android.app.Activity
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Bitmap
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.PixelCopy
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
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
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
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.graphics.createBitmap
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Status
import io.github.mrx31415.alcova.core.Theme
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Behind
import io.github.mrx31415.alcova.shared.Ink
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** Tells the app which theme the page wears, now and whenever that changes. */
private const val LOOKS = """(()=>{if(window.alcovaLooks)return;window.alcovaLooks=1;const r=document.documentElement,tell=()=>{const d=document.createElement('i');d.style.color='var(--bg)';r.append(d);const c=getComputedStyle(d).color;d.remove();AlcovaApp.looks(c,r.dataset.theme||'',r.dataset.mode==='light')};
new MutationObserver(tell).observe(r,{attributes:true,attributeFilter:['data-theme','data-mode']});tell()})()"""
/** Says when a page that was loaded is there to be seen: nothing changes for a moment and the pictures in view have come. */
private const val DRAWN = """(()=>{if(window.alcovaDrawn)return;window.alcovaDrawn=1;const from=Date.now();let last=from;const see=new MutationObserver(()=>{last=Date.now()});see.observe(document.body,{childList:true,subtree:true});
const look=()=>{const now=Date.now(),inView=i=>{const b=i.getBoundingClientRect();return b.width>0&&b.bottom>0&&b.top<innerHeight};
if(now-from>4000||(now-last>200&&document.querySelector('#app')?.childElementCount&&[...document.images].every(i=>i.complete||!inView(i)))){see.disconnect();requestAnimationFrame(()=>requestAnimationFrame(()=>AlcovaApp.drawn()))}else setTimeout(look,60)};look()})()"""
/** Android's Back closes what lies over the page first: a window, the menu or the filter. */
private const val CLOSE = """(()=>{const d=[...document.querySelectorAll('dialog[open]')].pop();if(!d){const p=document.querySelector('[popover=auto]:popover-open,[popover=""]:popover-open');if(p){p.hidePopover();return true}const v=document.querySelector('html.open #veil');if(v&&getComputedStyle(v).display!=='none'){v.click();return true}return false}if(d.requestClose)d.requestClose();else if(d.dispatchEvent(new Event('cancel',{cancelable:true})))d.close();return true})()"""
private const val PAUSE = "document.querySelectorAll('video').forEach(v=>v.pause())"
private const val WIDE = "(()=>{const v=document.querySelector(':fullscreen video');return !!v&&v.videoWidth>v.videoHeight})()"

/** What the pages may ask of the app: see lib/phone-app.ts. */
private class Asked(val new: () -> String?, val open: () -> Unit, val seen: () -> Unit, val told: (String, String, Boolean) -> Unit) {
    @JavascriptInterface fun looks(color: String, theme: String, light: Boolean) = told(color, theme, light)
    @JavascriptInterface fun own() = open()
    @JavascriptInterface fun newer(): String? = new()
    @JavascriptInterface fun drawn() = seen()
}

/** The page as it was when the app was left. It never leaves the memory. */
private class Shot(val url: String, val picture: ImageBitmap)
/** How long after coming back a reload still counts as part of that. */
private const val BACK = 15_000L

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
    // A page that has to load again, as Android stopped it meanwhile, is covered by how it looked until it can be seen.
    var shot by remember { mutableStateOf<Shot?>(null) }
    val life = LocalLifecycleOwner.current
    // What is on the screen, which the lock reaches a moment after it is asked for.
    val seen = remember { mutableStateOf(false) }; val open = a.asking == null; SideEffect { seen.value = open }
    var waiting by remember { mutableStateOf(true) }
    var since by remember { mutableLongStateOf(0L) }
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
            addJavascriptInterface(Asked({ a.update.found?.version }, { post { own() } }, { post { waiting = false } }) { c, t, light -> post {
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
                override fun onPageFinished(v: WebView, url: String) { v.evaluateJavascript(LOOKS, null); v.evaluateJavascript(DRAWN, null) }
                override fun onPageStarted(v: WebView, url: String, icon: Bitmap?) { if (shot?.url == url && SystemClock.elapsedRealtime() - since < BACK) waiting = true }
                override fun onReceivedError(v: WebView, q: WebResourceRequest, e: WebResourceError) { if (q.isForMainFrame) trouble = true }
                // Android may stop it to get memory back. Then it starts again where it was.
                override fun onRenderProcessGone(v: WebView, d: RenderProcessGoneDetail): Boolean { over = null; waiting = true; turn++; return true }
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
        LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { if (seen.value && !waiting && !trouble && over == null) { val url = at; picture(act, web) { shot = Shot(url, it) } }; web.evaluateJavascript(PAUSE, null) }
        LifecycleEventEffect(Lifecycle.Event.ON_STOP) { web.evaluateJavascript(PAUSE, null); web.onPause() }
        LifecycleEventEffect(Lifecycle.Event.ON_START) { since = SystemClock.elapsedRealtime(); web.onResume(); if (a.locked) web.evaluateJavascript(PAUSE, null) }
        BackHandler { if (over != null) web.evaluateJavascript("document.exitFullscreen()", null) else web.evaluateJavascript(CLOSE) { if (it != "true") { if (web.canGoBack()) web.goBack() else act.moveTaskToBack(true) } } }
        LaunchedEffect(over != null) {
            val bars = WindowCompat.getInsetsController(act.window, act.window.decorView)
            bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (over != null) bars.hide(WindowInsetsCompat.Type.systemBars()) else bars.show(WindowInsetsCompat.Type.systemBars())
        }
        Box(Modifier.fillMaxSize().background(behind).windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout).union(keyboard()))) {
            AndroidView({ web }, Modifier.fillMaxSize())
            shot?.takeIf { it.url == at }?.let { s -> Leaving(waiting) { Image(s.picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillWidth, alignment = Alignment.TopStart) } }
        }
        if (shot?.url != at) Leaving(waiting) { Box(Modifier.fillMaxSize().background(Ink.bg)) { Behind(a) } }
        // A page says itself when it is drawn. One that never does isn't covered for ever.
        if (waiting) LaunchedEffect(web, life, a.asking == null) { life.repeatOnLifecycle(Lifecycle.State.RESUMED) { delay(20_000); waiting = false } }
        else if (shot != null) LaunchedEffect(shot, life) { life.repeatOnLifecycle(Lifecycle.State.RESUMED) { delay(BACK); shot = null } }
        over?.let { v -> key(v) { Box(Modifier.fillMaxSize().background(Color.Black)) { AndroidView({ (v.parent as? ViewGroup)?.removeView(v); v }, Modifier.fillMaxSize()) } } }
        // The network often comes a moment after the phone is picked up.
        if (trouble) LaunchedEffect(web) { while (true) { delay(2500); if (withContext(Dispatchers.IO) { runCatching { api.get<Status>("/status") }.isSuccess }) { trouble = false; web.loadUrl(at); break } } }
        if (trouble) Box(Modifier.fillMaxSize().background(Ink.bg)) { Middle { Heading("No connection"); Dim("Alcova at $origin doesn't answer."); Press("Try again", { trouble = false; web.loadUrl(at) }, strong = true); Press("Another server", a::otherServer) } }
    }
}

@Composable private fun Leaving(there: Boolean, what: @Composable () -> Unit) = AnimatedVisibility(there, enter = EnterTransition.None, exit = fadeOut(tween(180))) {
    var long by remember { mutableStateOf(false) }; LaunchedEffect(Unit) { delay(2000); long = true }
    Box(Modifier.fillMaxSize()) { what(); if (long) CircularProgressIndicator(Modifier.align(Alignment.Center), color = Color.White) }
}

/** What the page looks like on the screen now, before the lock is drawn over it. */
private fun picture(act: Activity, web: WebView, got: (ImageBitmap) -> Unit) {
    if (web.width == 0 || web.height == 0) return
    val (x, y) = IntArray(2).also(web::getLocationInWindow); val b = createBitmap(web.width, web.height)
    runCatching { PixelCopy.request(act.window, Rect(x, y, x + web.width, y + web.height), b, { if (it == PixelCopy.SUCCESS) got(b.asImageBitmap()) }, Handler(Looper.getMainLooper())) }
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
        val u = a.update; val part = u.part
        Heading("New versions", Modifier.padding(top = 8.dp)); Dim("Alcova for Android ${u.version}" + (u.found?.let { ". Version ${it.version} is out" } ?: "") + (u.note?.let { ". $it" } ?: "") + ".")
        if (u.own) FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            u.found?.let { Press(if (part != null) "Downloading, ${(part * 100).toInt()}%" else "Install ${it.version}", u::install, strong = true) }
            Press("Look for new versions: " + if (u.on) "on" else "off", { u.turn(!u.on) })
        }
        Heading("Server", Modifier.padding(top = 8.dp)); Dim(Api.origin(api.base))
        if (api.token != null) Press("Sign out", { close(); a.signOut() }); Press("Another server", { close(); a.otherServer() })
    } } }
}
