package io.github.mrx31415.alcova.core

import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Request
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class CoreTest {
    private fun answer(body: String, code: Int = 200) = MockResponse.Builder().code(code).body(body).build()

    @Test fun addressesAsPeopleTypeThem() {
        for ((typed, want) in listOf("192.0.2.5" to "http://192.0.2.5:8600/", " alcova.example:9000/ " to "http://alcova.example:9000/", "https://alcova.example" to "https://alcova.example/", "http://alcova.example/#/scenes" to "http://alcova.example/", "alcova.example:80" to "http://alcova.example/", "[2001:db8::1]" to "http://[2001:db8::1]:8600/"))
            assertEquals(want, Api.address(typed)?.toString())
        for (wrong in listOf("", "  ", "two words", "ftp://alcova.example")) assertNull(wrong, Api.address(wrong))
        assertEquals("http://192.0.2.5:8600", Api.origin("http://192.0.2.5:8600/".toHttpUrl()))
        assertEquals("https://alcova.example", Api.origin("https://alcova.example/".toHttpUrl()))
    }

    @Test fun theTokenGoesToThisServerOnly() = runBlocking {
        val (ours, other) = MockWebServer().apply { start() } to MockWebServer().apply { start() }
        var gone = 0
        ours.enqueue(answer("""{"id":1,"name":"One","settings":{},"new_field":true}"""))
        ours.enqueue(answer("""{"error":{"code":"sign_in","message":"Sign in first","field":null}}""", 401))
        ours.enqueue(answer("<html>", 502))
        other.enqueue(answer("x"))
        val api = Api(ours.url("/"), "als_x") { gone++ }
        assertEquals(Me(1, "One"), api.get<Me>("/me"))
        assertEquals("Bearer als_x", ours.takeRequest().headers["Authorization"])
        assertEquals("sign_in", assertThrows(Problem::class.java) { runBlocking { api.get<Me>("/me") } }.code)
        assertEquals(1, gone)
        assertEquals(502, assertThrows(Problem::class.java) { runBlocking { api.get<Me>("/me") } }.status)
        api.http.newCall(Request.Builder().url(other.url("/elsewhere")).build()).execute().close()
        other.takeRequest().headers.let { assertNull(it["Authorization"]); assertNull(it["Origin"]) }
        ours.close(); other.close()
    }

    @Test fun withoutATokenItSaysWhereItComesFrom() = runBlocking {
        val s = MockWebServer().apply { start() }
        s.enqueue(answer("""{"code":"CDF347","link":"/#/x","secret":"s","expires_in":600}"""))
        val api = Api(s.url("/"), null)
        assertEquals("CDF347", api.post<PairDevice, Paired>("/pairings", PairDevice("TV")).code)
        val r = s.takeRequest()
        assertEquals(Api.origin(s.url("/")), r.headers["Origin"]); assertEquals("""{"device":"TV"}""", r.body?.utf8())
        s.close()
    }

    @Test fun aLongListLoadsWhatIsNear() {
        val asked = mutableListOf<Int>()
        var broken = true
        val l = Listing(CoroutineScope(Dispatchers.Unconfined), SceneQuery(limit = 10)) { q ->
            asked += q.offset
            if (q.offset == 20 && broken) throw IOException()
            Page((q.offset until minOf(q.offset + 10, 25)).map { Card(it.toLong(), "$it") }, 25, q.offset)
        }
        l.need(0); assertEquals(listOf(0), asked); assertEquals(25, l.total); assertEquals(3L, l[3]?.id); assertNull(l[10])
        l.need(6); l.need(7); assertEquals(listOf(0, 10), asked)
        l.need(16); assertEquals("The server can't be reached", l.problem)
        broken = false; l.need(16); assertNull(l.problem); assertEquals(24L, l[24]?.id)
        val n = asked.size; l.need(24); assertEquals("nothing past the end", n, asked.size)
        asked.clear(); l.again(); assertEquals("the beginning and what was seen last", listOf(0, 20), asked.sorted()); assertEquals(3L, l[3]?.id)
    }

    @Test fun whatIsWatchedIsReported() {
        val w = Watching(7, 0.0)
        for (s in 0..9) assertNull(w.tick(s * 1000L, true, s.toDouble()))
        assertEquals(Watched(7, 10.0, 10.0, true), w.tick(10_000, true, 10.0))
        w.tick(11_000, true, 11.0); w.tick(12_000, false, 11.0)
        assertNull("a pause isn't watching", w.tick(60_000, true, 11.0))
        assertEquals(Watched(7, 12.0, 2.0, false), w.apply { tick(61_000, true, 12.0) }.report(12.0))
        assertNull(w.report(12.0))
        assertEquals("moved while paused", Watched(7, 90.0, 0.0, false), w.report(90.0, true)); assertNull(w.report(90.4, true))
        assertNull("only opened", Watching(7, 0.0).report(0.0, true))
        // A short look from the start doesn't lose where one was.
        val again = Watching(7, 300.0); again.tick(0, true, 0.0); again.tick(5_000, true, 5.0); assertNull(again.report(5.0))
    }

    @Test fun aPerformerInWords() {
        assertEquals("16 Oct 2023", day("2023-10-16")); assertEquals("Oct 2023", day("2023-10")); assertEquals("2023", day("2023"))
    }

    @Test fun aPatternJoinsWhatLiesBetween() {
        assertEquals("1", joined("", '1')); assertEquals("123", joined("1", '3')); assertEquals("159", joined("1", '9')); assertEquals("16", joined("1", '6'))
        assertEquals("2513", joined("251", '3')); assertEquals("12", joined("12", '1'))
    }

    @Test fun serversAtHomeAreFound() = runBlocking {
        val s = MockWebServer().apply { start() }
        val found = mutableListOf<String>()
        s.enqueue(answer("""{"version":"1.0.0","needs_setup":false,"sign_in":true,"signed_in":false}"""))
        Nearby.asked(listOf("127.0.0.1"), s.port) { found += "${it.at}" }
        assertEquals(listOf("http://127.0.0.1:${s.port}/"), found)
        // Something else may use that port, or nothing.
        s.enqueue(answer("<html>")); Nearby.asked(listOf("127.0.0.1"), s.port) { found += "other" }
        val port = s.port; s.close(); Nearby.asked(listOf("127.0.0.1"), port) { found += "none" }
        assertEquals(1, found.size)
        assertEquals(253, Nearby.next("192.0.2.7").size); assertFalse("192.0.2.7" in Nearby.next("192.0.2.7"))
    }

    @Test fun theLockKnowsItsCode() {
        val l = Lock.make("ULDR12")
        assertTrue(Lock.fits("ULDR12", l)); assertFalse(Lock.fits("ULDR1", l)); assertFalse("ULDR" in l)
        assertFalse("the same code looks different each time", l == Lock.make("ULDR12"))
        assertEquals(listOf(0L, 0L, 30_000L, 60_000L, 960_000L, 960_000L), listOf(0, 4, 5, 6, 10, 99).map(Lock::pause))
    }

    @Test fun aListShowsWhatItHadBefore() {
        var kept: Page? = null
        val l = Listing(CoroutineScope(Dispatchers.Unconfined), SceneQuery(limit = 2), Page(listOf(Card(1, "old")), 1, 0), { kept = it }) { Page(listOf(Card(2, "new"), Card(1, "old")), 2, 0) }
        assertEquals("old", l[0]?.title); assertEquals(1, l.total)
        l.need(0); assertEquals("new", l[0]?.title); assertEquals(2, l.total); assertEquals(2, kept?.total)
    }

    @Test fun aFilterIsWhatTheServerTakes() {
        assertEquals("""{"field":"performers","op":"any","value":[7]}""", SceneQuery.with("performers", 7).filter.toString())
        assertEquals("""{"field":"tags","op":"any","value":[7],"children":true}""", SceneQuery.with("tags", 7).filter.toString())
        assertFalse("filter" in json.encodeToString(SceneQuery()))
    }

    @Test fun themesComeFromTheWebApp() {
        assertEquals("fells", Theme.of(null).painting(false)); assertEquals("daybreak", Theme.of(null).painting(true)); assertEquals(1075, Theme.focus("fells")); assertNull(Theme.of("contrast").painting(false))
        assertTrue("only one is drawn", Theme.all.count { it.painting(false) == null } == 2)
        assertEquals("aurora", Theme.of(null).id); assertEquals("aurora", Theme.of("gone").id)
        assertEquals(Theme.all.size, Theme.all.map { it.id }.toSet().size)
        assertEquals(0xff0b1222, Theme.of("aurora").dark.bg); assertEquals(10, Theme.of("aurora").corner)
        assertEquals("half see-through ones too", 0xd9131d33, Theme.of("aurora").dark.glass); assertEquals(80, Theme.of("aurora").tight); assertEquals(.833f, Theme.of("aurora").round); assertTrue(Theme.of("neon").capitals && !Theme.of("aurora").capitals)
        assertEquals("written short there", 0xff000000, Theme.of("midnight").dark.bg); assertEquals(0xffffffff, Theme.of("aurora").light.panel)
        fun light(c: Long) = (c shr 16 and 255) + (c shr 8 and 255) + (c and 255)
        for (t in Theme.all) { assertTrue(t.id, light(t.dark.bg) < light(t.dark.text)); assertTrue(t.id, light(t.light.bg) > light(t.light.text)) }
    }

    @Test fun suggestionsBecomeAPage() {
        val s = json.decodeFromString<Suggestions>("""{"total":3,"offset":1,"revision":7,"lane":"a","lanes":[{"id":"a","name":"Best bets","about":"","total":3}],"by":null,"items":[{"scene":{"id":4,"title":"x"},"reasons":[{"why":"new"}]}]}""")
        assertEquals(3, s.page().total); assertEquals(1, s.page().offset); assertEquals(listOf(4L), s.page().items.map { it.id }); assertEquals("Best bets", s.lanes.single().name)
    }

    @Test fun newerVersions() {
        assertTrue(Updates.newer("0.10.0", "0.9.1")); assertTrue(Updates.newer("1.0.0", "0.99.9")); assertTrue(Updates.newer("0.5.1", "0.5.0"))
        for ((a, b) in listOf("0.5.0" to "0.5.0", "0.4.9" to "0.5.0", "0.6.0-beta" to "0.5.0", "x" to "0.5.0", "0.6" to "0.5.0")) assertFalse("$a $b", Updates.newer(a, b))
    }

    @Test fun anUpdateIsFoundAndChecked() = runBlocking {
        val app = "the app".toByteArray(); val sum = java.security.MessageDigest.getInstance("SHA-256").digest(app).joinToString("") { "%02x".format(it) }
        val s = MockWebServer(); s.start()
        fun release(sum: String, name: String = "alcova-tv-0.6.0.apk") = MockResponse(body = """{"tag_name":"v0.6.0","assets":[{"name":"other","browser_download_url":"x"},{"name":"$name","browser_download_url":"${s.url("/file")}","size":7,"digest":"sha256:$sum"}]}""")
        val u = Updates(okhttp3.OkHttpClient(), s.url("/latest").toString())
        s.enqueue(release(sum)); s.enqueue(MockResponse(body = "the app"))
        val n = u.look("alcova-tv", "0.5.0")!!; assertEquals("0.6.0", n.version)
        val to = java.io.ByteArrayOutputStream(); var part = 0f; u.fetch(n, to) { part = it }; assertEquals("the app", to.toString()); assertEquals(1f, part)
        assertEquals("nothing is told", null, s.takeRequest().headers["Authorization"])
        s.enqueue(MockResponse(body = "another")); assertTrue(runCatching { u.fetch(n, java.io.ByteArrayOutputStream()) {} }.exceptionOrNull() is java.io.IOException)
        s.enqueue(release(sum)); assertEquals(null, u.look("alcova-tv", "0.6.0"))
        s.enqueue(release(sum, "not-there-yet")); assertEquals(null, u.look("alcova-tv", "0.5.0"))
        s.close()
    }

    @Test fun anUpdateBringsWhatAndroidMakesReady() = runBlocking {
        val sum = { x: String -> java.security.MessageDigest.getInstance("SHA-256").digest(x.toByteArray()).joinToString("") { "%02x".format(it) } }
        val s = MockWebServer(); s.start()
        fun asset(name: String, body: String) = """{"name":"$name","browser_download_url":"${s.url("/$name")}","size":${body.length},"digest":"sha256:${sum(body)}"}"""
        val all = listOf(asset("alcova-tv-0.6.0.apk", "the app"), asset("alcova-tv-0.6.0-android9.dm", "nine"), asset("alcova-tv-0.6.0-android12.dm", "twelve"))
        fun release(of: List<String>) = MockResponse(body = """{"tag_name":"v0.6.0","assets":[${of.joinToString()}]}""")
        val u = Updates(okhttp3.OkHttpClient(), s.url("/latest").toString())
        suspend fun look(android: Int, of: List<String> = all): NewVersion { s.enqueue(release(of)); return u.look("alcova-tv", "0.5.0", android)!! }
        for ((android, body) in listOf(28 to "nine", 30 to "nine", 31 to "twelve", 36 to "twelve")) { val n = look(android); s.enqueue(MockResponse(body = body)); assertEquals(body, u.list(n)?.decodeToString()) }
        assertEquals("too old for it", null, look(27).list); assertEquals("a release without it", null, u.list(look(30, all.take(1))))
        // It is left out, and the app is installed all the same.
        val n = look(30); s.enqueue(MockResponse(body = "damaged")); assertEquals(null, u.list(n)); s.enqueue(MockResponse(code = 404)); assertEquals(null, u.list(n))
        s.close()
    }

    @Test fun theStripShowsWhatThereIsMostOf() {
        fun row(label: String, from: Double, to: Double, score: Int, detail: Boolean = false) = Track(label, blocks = listOf(listOf(from, to)), first = from + 2, scores = List(60) { if (it * 10 >= from && it * 10 < to) score else 0 }, detail = detail)
        val t = Tracks("p", 10.0, listOf(row("b", 200.0, 400.0, 80), row("a", 0.0, 300.0, 60), row("hat", 0.0, 600.0, 99, true)))
        assertEquals(listOf("a", "b", "hat"), t.seen.map { it.label })
        // The second is surer from 200 on, and gets the line from there once that lasted.
        assertEquals(listOf("a 0-200", "b 200-400"), t.mostly(600.0).map { "${it.track.label} ${it.from.toInt()}-${it.to.toInt()}" })
        assertTrue(Tracks().mostly(600.0).isEmpty())
        // For ten seconds only, it doesn't.
        val short = Tracks("p", 10.0, listOf(row("a", 0.0, 600.0, 60), row("b", 200.0, 210.0, 90)))
        assertEquals(listOf("a 0-600"), short.mostly(600.0).map { "${it.track.label} ${it.from.toInt()}-${it.to.toInt()}" })
    }

    @Test fun stretchesOfATrack() {
        val t = Track("a", first = 12.0, blocks = listOf(listOf(10.0, 20.0), listOf(50.0, 60.0)))
        assertEquals(listOf(12.0, 50.0), t.starts); assertEquals(listOf(0, 0, 1, 1), listOf(0.0, 15.0, 30.0, 99.0).map(t::at)); assertTrue(t.on(10.0)); assertFalse(t.on(20.0))
        assertEquals(listOf(7.0), Track("b", first = 7.0).starts); assertEquals(0, Track("b", first = 7.0).at(99.0))
    }

    @Test fun whatALookingPluginSays() {
        fun f(s: String) = json.decodeFromString<Finds>(s).says()
        assertEquals("P is looking, 41%", f("""{"plugin":"P","looking":"working","done":0.419}"""))
        assertEquals("Waiting for 3 other scenes", f("""{"plugin":"P","looking":"waiting","ahead":3}"""))
        assertEquals("The machine that runs P is asleep or off, so this waits", f("""{"plugin":"P","looking":"waiting","held":"asleep"}"""))
        assertEquals("1 moment to add, in a browser", f("""{"plugin":"P","looking":"done","moments":[{"id":1,"seconds":2,"label":"x"}]}"""))
    }

    @Test fun aPageOfAPlugin() {
        val p = json.decodeFromString<ShownPage>("""{"by":"P","at":1,"scenes":[{"id":7,"title":"A"}],"page":{"id":"i","name":"Insights","sections":[{"title":"One","blocks":[
            {"block":"bars","unit":"share","series":["a","b"],"rows":[{"thing":{"kind":"performer","id":3,"name":"Ann"},"values":[0.5,0.25]}]},
            {"block":"from-next-year","what":{"ever":[1]}},
            {"block":"lines","unit":"count","points":["x","y"],"rows":[{"label":"L","values":[1,null]}]},
            {"block":"scenes","scenes":[{"id":7,"note":"n"}]}]}]}}""")
        val s = p.page.sections.single()
        // What a newer server can do more leaves no hole, and spoils nothing.
        assertEquals(4, s.blocks.size); assertEquals(3, s.known.size)
        val bars = s.known[0] as Block.Bars; assertEquals("Ann", bars.rows[0].name); assertEquals("performers", bars.rows[0].thing!!.field); assertEquals(.5, bars.most, 0.0)
        val lines = s.known[1] as Block.Lines; assertEquals("L", lines.rows[0].name); assertEquals(listOf(1.0, null), lines.rows[0].values)
        assertEquals(1.0, Block.Bars(rows = emptyList()).most, 0.0)
    }

    @Test fun aPageWhereSomeoneChooses() {
        val s = json.decodeFromString<ShownScreen>("""{"id":"alike","name":"Alike","about":"","by":"P","shape":"explore","values":{"like":[{"scene":7,"at":1.5}],"age":"A year"},"controls":[
            {"block":"chosen","id":"controls.0","title":"More like","times":[{"scene":7,"at":1.5,"title":"A","picture":"/p","problem":null}]},
            {"block":"from-next-year","id":"controls.1","what":[1]},
            {"block":"choice","id":"controls.2","title":"Age","value":"age","of":["A month","A year"],"now":"A year"}],
            "main":[{"block":"moments","id":"main.0","things":[{"scene":{"id":8,"title":"B"},"at":2.0,"picture":"/q"}],"actions":[{"name":"More","icon":"plus"}],"next":24,"problem":null}]}""")
        assertTrue(s.controls[1] is ScreenBlock.Unknown); assertEquals(SceneTime(7, 1.5), (s.controls[0] as ScreenBlock.Chosen).times[0].time)
        // The rest of a list comes under what is there, and a scene only once.
        val on = s.with(json.decodeFromString("""{"name":"Alike","main":[{"block":"moments","id":"main.0","things":[{"scene":{"id":8,"title":"B"},"at":9.0},{"scene":{"id":9,"title":"C"},"at":1.0}]}]}"""), "main.0").main[0] as ScreenBlock.Many
        assertEquals(listOf(8L, 9L), on.things.map { it.scene.id }); assertEquals(null, on.next); assertEquals("More", on.actions[0].name)
        // The server refuses what it doesn't know, so nothing empty goes along but what it can leave out.
        assertEquals("""{"values":{"like":[{"scene":7,"at":1.5}]},"press":{"block":"main.0","action":0,"thing":{"scene":8,"at":2.0}},"draws":["text","chosen","filter","choice","moments","scenes","compare"]}""", json.encodeToString(AskScreen(s.values.with("age", null), Pressed("main.0", 0, SceneTime(8, 2.0)))))
        assertEquals("""{"like":[{"scene":7,"at":1.235,"to":2.0}]}""", Offer("More", listOf("player"), "like").opens(SceneTime.of(7, 1.23456, 2.0)).toString())
        assertEquals(SceneTime(7, 5.0), SceneTime.of(7, 5.0, 5.0))
        val f = json.decodeFromString<List<SavedFilter>>("""[{"id":1,"page":"scenes","name":"F","query":{"filter":{"field":"my.plays","op":"eq","value":0}}},{"id":2,"page":"scenes","name":"G","query":{"sort":"date"}},{"id":3,"page":"performers","name":"H","query":{"filter":{}}}]""").mapNotNull { it.named }
        assertEquals(listOf("F"), f.map { it.name }); assertEquals("""{"name":"F","filter":{"field":"my.plays","op":"eq","value":0}}""", f[0].value().toString())
        val me = json.decodeFromString<Me>("""{"id":1,"name":"A","screens":[{"plugin":"p","id":"alike","name":"Alike","icon":"alike","offers":[{"name":"More","places":["player","from-next-year"],"set":"like"}]}]}""")
        assertEquals("More", me.offers("player").single().second.name); assertTrue(me.offers("moment").isEmpty())
        // A plugin says itself whether it belongs on a TV. An older server tells nothing, and then it does.
        assertTrue(me.plugins.isEmpty() && me.onTv(me.screens[0].plugin))
        val away = me.copy(plugins = listOf(MyPlugin(me.screens[0].plugin, "Away", tv = false)))
        assertFalse(away.onTv(me.screens[0].plugin)); assertTrue(away.offers("player").isEmpty())
    }

    @Test fun whoMeetsWhom() {
        fun world(n: Int) = World((1L..n).map { Contender(it, "P$it", scenes = (1 + it * 7 % 20).toInt(), favorite = it % 5 == 1L, rating = if (it % 4 == 1L) 60 else null) })
        fun play(start: Run, w: World, most: Int): List<Two> { var r = start; val l = ArrayList<Two>(); while (l.size < most) { val t = r.ask(w) ?: break; l += t; r = r.after(w, t, Says.Left) }; return l }
        for (mode in listOf(Mode.Mixed, Mode.New)) {
            val w = world(40).copy(met = mapOf((1L to 6L) to 1L), later = setOf(1L to 11L)); val l = play(Run.Open(mode), w, 60)
            assertEquals(60, l.map { it.key }.toSet().size); assertTrue((1L to 6L) !in l.map { it.key } && (1L to 11L) !in l.map { it.key })
            l.zipWithNext { a, b -> assertTrue(listOf(a.left, a.right).none { it == b.left || it == b.right }) }
        }
        assertEquals(6, play(Run.Open(), world(4), 100).size); assertEquals(null, Run.Open().ask(world(1)))
        // What a plugin made comes first, if both are there.
        assertEquals(listOf(Two(3, 4), Two(7, 8)), play(Run.Open(), world(20).copy(given = listOf(Two(99, 1), Two(3, 4), Two(4, 5), Two(7, 8))), 2))
        // The web app throws the same dice.
        assertEquals(0.543658594833687, Run.dice(1, 2, 3), 1e-12)
        val was = Ladder((1L..5).map { Rung(it, "P$it", won = 4) }); val now = Ladder(listOf(5L, 1L, 2L, 3L, 4L).map { Rung(it, "P$it", won = 5) })
        assertEquals(Told("P5 is your new #1", true), tells(was, now, Two(1, 5), Says.Right)); assertEquals(null, tells(was, was, Two(1, 2), Says.Left))
        val third = Ladder(listOf(Rung(9, "A", won = 3), Rung(8, "B", lost = 1))); assertEquals(Told("A has a place now: #1"), tells(Ladder(third.rungs), third, Two(9, 8), Says.Left))
        assertEquals(Two(8, 9), Pair2(PairSide(9, "A"), PairSide(8, "B")).facing(Two(8, 9)).two)
    }

    /** What server/web/src/lib/matchups.ts asks in the same place, with the same answers. */
    @Test fun everyModeAsksWhatTheWebAppAsks() {
        val start = World((1L..40L).map { Contender(it, "P$it", scenes = (1 + it * 7 % 20).toInt(), favorite = it % 5 == 1L, rating = if (it % 4 == 1L) 60 + it.toInt() else null) },
            listOf(7L to 4, 3L to 3, 22L to 2, 14L to 3, 9L to 1, 31L to 3).map { (id, n) -> Rung(id, "P$id", won = n) }, mapOf((3L to 7L) to 7L, (14L to 22L) to 0L, (1L to 21L) to 21L, (5L to 6L) to 5L), setOf(1L to 11L), listOf(Two(2, 8)))
        val says = listOf(Says.Left, Says.Right, Says.Right, Says.Tie, Says.Left, Says.Later, Says.Right, Says.Left)
        fun play(from: Run): Pair<String, Run> { var w = start; var r = from; val l = ArrayList<String>(); for (i in 0 until 20) { val t = r.ask(w) ?: break; l += "${t.left}-${t.right}"; val s = says[i % 8]; w = w.knows(t, s); r = r.after(w, t, s) }; return l.joinToString(" ") to r }
        assertEquals("2-8 5-1 16-21 11-36 13-17 26-6 37-33 29-25 1-22 21-5 16-11 13-36 6-17 37-26 25-33 29-1 3-21 5-11 16-36 13-6", play(Run.Open()).first)
        assertEquals("4-14 39-3 22-28 7-36 37-29 31-38 8-30 15-14 17-3 13-22 7-11 10-18 23-27 35-40 4-31 17-14 3-21 7-33 29-22 23-2", play(Run.Open(Mode.New)).first)
        val climb = play(Run.climb(start, 20)); assertEquals("20-14 20-3 22-20", climb.first); assertTrue(climb.second.over)
        val crown = play(Run.crown(start)); assertEquals("7-6 7-26 26-25 25-1 25-33 25-16 25-36 36-11 36-37 36-21", crown.first); assertEquals(21L, (crown.second as Run.Crown).id)
        val cup = play(Run.cup(start, 16)); assertEquals("7-37 33-29 25-21 3-11 16-36 6-26 17-13 5-1 7-29 21-3 16-6 13-5 6-13 7-6", cup.first); assertEquals(listOf(7L), (cup.second as Run.Cup).round)
        val luck = play(Run.cup(start, 8, 5)); assertEquals("7-21 16-1 22-8 10-12 7-1 8-10 7-8", luck.first); assertEquals(listOf(8L), (luck.second as Run.Cup).round)
    }

    @Test fun aQuickRound() {
        var r = Round(0); repeat(3) { r = r.scored(0, Says.Left) }
        assertEquals(150 + 150 + 300, r.score); assertEquals("Hot", r.name); assertEquals(75, r.scored(2000, Says.Tie).gained)
        assertEquals(0, r.scored(100, Says.Later).combo); assertEquals(100, r.scored(9000, Says.Right).gained)
        assertTrue(r.copy(done = true).record); assertFalse(r.copy(done = true, high = 600).record)
    }

    @Test fun whoComesUpAndWhoSomeoneIs() {
        assertEquals("Everyone", Among().say()); assertEquals("Favourites  ·  Women  ·  10+ scenes", Among(Among.Base.Loved, "FEMALE", 10).say())
        assertEquals("""{"kind":"performer","favorite":false,"scenes":1,"performers":{"tags":[3],"gender":["MALE"]}}""", json.encodeToString(Among(Among.Base.Others, "MALE", filter = buildJsonObject { putJsonArray("tags") { add(3) }; put("sort", "age") }).asks("performer")))
        assertNull(Among(gender = "MALE").asks("studio").performers)
        assertEquals("7.5/10", outOfTen(75)); assertEquals("8/10", outOfTen(80))
        val p: Performer = json.decodeFromString("""{"id":1,"name":"One","country":"SE","age":40,"height_cm":170,"bust":34,"cup":"C","waist":25,"hips":35,"breast_type":"NA","career_start":"2010-01-01","body":{},"my":{"favorite":true},"new_field":1}""")
        assertEquals(listOf("40 years", "Sweden", "170 cm"), p.quick); assertEquals(listOf("Active" to "2010 to now", "Measurements" to "34C-25-35"), p.facts)
        assertEquals("my.rating", SavedFilter("scenes", "Best", buildJsonObject { put("sort", "my.rating"); put("seed", 5_000_000_000) }).scenes?.sort); assertNull(SavedFilter("tags", "x").scenes)
    }

    @Test fun numbersAndReasonsInWords() {
        assertEquals(listOf("50%", "2.5%", "0%"), listOf(.5, .025, 0.0).map(Measure.Share::say))
        assertEquals("12,345", Measure.Count.say(12345.0)); assertEquals("1 Jan 1970", Measure.Date.say(0.0))
        fun r(why: String, name: String) = Reason(why, Ref(1, name))
        assertEquals("♥\uFE0E Ann, like Bob, Cay", listOf(r("favorite_performer", "Ann"), r("like_performer", "Bob"), r("tag", "Cay"), r("tag", "Dee")).say())
        assertEquals("Like Bob", listOf(r("like_scene", "Bob")).say()); assertEquals(null, emptyList<Reason>().say())
    }

    @Test fun timesAndSteps() {
        assertEquals(listOf("0:00", "2:03", "1:02:03"), listOf(-1.0, 123.9, 3723.0).map(::time))
        assertTrue(step(0) == 10 && step(10) == 30 && step(100) == 90)
        assertEquals(61_500L, Place.millis(Place.of(61_500_000) + 4096)); assertEquals(4096L, Place.read(Place.of(61_500_000) + 4096))
        assertFalse(Place.of(1_000) == 0L)
    }

    @Test fun `the ladder shows what a pick did`() {
        val was = Ladder((1L..20).map { Rung(it, "P$it", won = 4) }); val now = Ladder((was.rungs - was.rungs[14]).toMutableList().apply { add(4, was.rungs[14]) } + Rung(30, "P30", lost = 1))
        assertEquals(listOf(Moved(15, 10, false), Moved(5, -1, false)), moves(was, now, Two(15, 5))); assertEquals(listOf(Moved(1, 0, false), Moved(30, 0, true)), moves(was, now, Two(1, 30)))
        // The best, the two with their neighbours, and how many are between. One alone is shown instead of counted.
        assertEquals(listOf(Step(1), Step(2), Step(3), Step(4), Step(5), Step(5, 6), Step(12), Step(13), Step(14), Step(14, 6)), around((1L..20).toList(), listOf(4, 13)))
        assertEquals((1L..9).map { Step(it) }, around((1L..9).toList(), listOf(2)))
    }
    @Test fun `the ladder is narrowed and sorted, and keeps its places`() {
        val l = Ladder(listOf(Rung(1, "b", won = 2, same = 2, rating = 70), Rung(2, "A", won = 3, favorite = true), Rung(3, "c", lost = 1, rating = 90, cups = 1)))
        fun ids(show: Show = Show.All, sort: Sort = Sort.Place) = l.listed(show, sort).map { it.second.id.toInt() }
        assertEquals(listOf(1, 2, 3), l.listed().map { it.first }); assertEquals(listOf(3 to l.rungs[2]), l.listed(Show.Few)); assertEquals(listOf(1, 2), ids(Show.Placed)); assertEquals(listOf(2), ids(Show.Loved)); assertEquals(listOf(3), ids(Show.Cups))
        assertEquals(listOf(2, 1, 3), ids(sort = Sort.Name)); assertEquals(listOf(1, 2, 3), ids(sort = Sort.Most)); assertEquals(listOf(2, 1, 3), ids(sort = Sort.Share)); assertEquals(listOf(3, 1), ids(Show.Rated, Sort.Rating))
    }
    @Test fun `reaching a good part of the ladder is told once`() {
        val slots = (1L..8).toList(); fun with(n: Int) = Ladder(slots.mapIndexed { i, id -> Rung(id, "P$id", won = if (i < n) 3 else 2) })
        assertEquals("A quarter of your top 8 placed", reached(with(1), with(2), slots)?.text); assertEquals(null, reached(with(2), with(3), slots)); assertEquals(null, reached(with(2), with(2), slots))
        assertEquals("Half of your top 8 placed", reached(with(3), with(5), slots)?.text); assertEquals("All of your top 8 placed", reached(with(7), with(8), slots)?.text); assertEquals(true, festive(100) && !festive(101))
    }

    @Test fun `a mood lasts until the next morning`() {
        val zone = java.time.ZoneId.of("Europe/Stockholm"); fun at(day: Int, hour: Int) = java.time.LocalDateTime.of(2027, 1, day, hour, 0).atZone(zone).toInstant()
        for ((from, to) in listOf(at(10, 21) to at(11, 5), at(10, 1) to at(10, 5), at(10, 5) to at(11, 5))) assertEquals(to.epochSecond, morning(from, zone))
    }

    @Test fun `this device keeps its mood without signing in, and tells it only to its server`() = runBlocking {
        val (ours, other) = MockWebServer().apply { start() } to MockWebServer().apply { start() }
        var kept: String? = null
        fun api() = Api(ours.url("/"), null, cookies = MoodCookie(ours.url("/"), { kept }, { kept = it }))
        ours.enqueue(MockResponse.Builder().code(204).addHeader("set-cookie", "alcova_mood=7.1900000000; HttpOnly; SameSite=Lax; Path=/; Max-Age=3600").addHeader("set-cookie", "other=1; Path=/").build())
        ours.enqueue(answer("""{"current":7,"until":1900000000,"moods":[{"id":7,"name":"Slow","icon":"wave","scenes":3,"filter":{}},{"id":8,"name":"Gone"}]}"""))
        other.enqueue(answer("x"))
        api().mood(7)
        assertTrue(ours.takeRequest().body!!.utf8().matches(Regex("""\{"id":7,"until":\d+\}""")))
        // Also after the app was started again.
        val m: Moods = api().get("/me/moods")
        assertEquals("alcova_mood=7.1900000000", ours.takeRequest().headers["cookie"]); assertEquals("wave", m.now?.icon); assertNull(m.moods[1].scenes)
        api().http.newCall(Request.Builder().url(other.url("/")).build()).execute().close(); assertNull(other.takeRequest().headers["cookie"])
        ours.enqueue(MockResponse.Builder().code(204).addHeader("set-cookie", "alcova_mood=; HttpOnly; Path=/; Max-Age=0").build())
        api().mood(null); assertEquals("{}", ours.takeRequest().body!!.utf8()); assertNull(kept)
        ours.close(); other.close()
    }

    @Test fun `a short press waits until it is let go, and a long one acts once`() {
        val p = Presses<String>()
        assertFalse(p.pressed("ok", 0)); assertTrue(p.released("ok"))
        assertFalse(p.pressed("ok", 0)); assertTrue(p.pressed("ok", 1)); assertFalse(p.pressed("ok", 2)); assertFalse(p.released("ok"))
        // One that began on the page before isn't for this one, held or not.
        assertFalse(p.released("ok")); assertFalse(p.pressed("ok", 3)); assertFalse(p.released("ok"))
    }
    @Test fun `moments and sparks are one row in the order of the video`() {
        val card = Card(1, "One"); val l = stops(listOf(Moment(4, 30.0, "Boat"), Moment(5, 5.0, "Start")), listOf(SparkPlace(9, 12.0, 9.0, 2, scene = card), SparkPlace(8, 40.0, 37.0, 1, scene = card)))
        assertEquals(listOf("Start", "2 sparks", "Boat", "1 spark"), l.map { it.title }); assertEquals(listOf(5.0, 9.0, 30.0, 37.0), l.map { it.from })
        assertEquals("/api/v1/me/sparks/9/clip?at=9.0", l[1].clip)
        assertTrue(together(10.0, 18.0)); assertFalse(together(10.0, 80.0)); assertFalse(together(null, 3.0)); assertTrue(together(null, null))
    }
    @Test fun `a spark says where it was and no more than is known`() = runBlocking {
        val server = MockWebServer().apply { start() }; server.enqueue(answer("""{"id":7}""")); server.enqueue(answer("", 204))
        val api = Api(server.url("/"), "als_x")
        assertEquals(7L, api.post<NewSpark, SparkKept>("/me/sparks", NewSpark("a", 3, seconds = 4.5)).id); assertEquals("""{"request":"a","scene":3,"seconds":4.5}""", server.takeRequest().body?.utf8())
        api.change("/me/sparks/whose", Whose(listOf(7), 2)); server.takeRequest().let { assertEquals("PUT", it.method); assertEquals("""{"sparks":[7],"performer":2}""", it.body?.utf8()) }
        server.close()
    }
}
