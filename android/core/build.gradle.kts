plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.compose)
    alias(libs.plugins.serialization)
}
android {
    namespace = "io.github.mrx31415.alcova.core"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig { minSdk = 26 }
}
kotlin { jvmToolchain(17) }

/** The themes are written once, for the web app. This turns its files into Kotlin, so that the apps have the same ones. */
abstract class Themes : DefaultTask() {
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE) abstract val names: RegularFileProperty
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE) abstract val colours: RegularFileProperty
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE) abstract val first: RegularFileProperty
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE) abstract val paintings: RegularFileProperty
    @get:OutputDirectory abstract val out: DirectoryProperty

    @TaskAction fun write() {
        // Each [data-theme=x]{…} and [data-theme=x][data-mode=light]{…}. What a theme leaves out comes from app.css, as on a page.
        val rule = Regex("""((?:[^{}]*,)?)\[data-theme=([a-z]+)](\[data-mode=light])?\{([^{}]*)}""")
        val sets = mutableMapOf<Pair<String, Boolean>, Map<String, String>>()
        for (f in listOf(first, colours)) for (m in rule.findAll(f.get().asFile.readText().replace(Regex("""/\*.*?\*/""", RegexOption.DOT_MATCHES_ALL), ""))) {
            val vars = m.groupValues[4].split(';').filter { it.trim().startsWith("--") }.associate { it.substringBefore(':').trim() to it.substringAfter(':').trim() }
            val key = m.groupValues[2] to m.groupValues[3].isNotEmpty(); sets[key] = sets[key].orEmpty() + vars
        }
        fun argb(v: String): String { val h = v.removePrefix("#").let { if (it.length == 3) it.map { c -> "$c$c" }.joinToString("") else it }; check(v.startsWith("#") && (h.length == 6 || h.length == 8)) { "A colour the apps can't read: $v" }; return "0x" + (if (h.length == 8) h.drop(6) else "ff") + h.take(6) }
        val themes = Regex("""\{ id: '([a-z]+)', name: '([^']+)', hint: '([^']+)', group: '([^']+)'(?:, backdrop: '([a-z]+)')?(?:, morning: '([a-z]+)')?""").findAll(names.get().asFile.readText().substringBefore("] as const")).map { it.groupValues.drop(1) }.toList()
        check(themes.isNotEmpty() && themes.all { (it[0] to false) in sets && (it[0] to true) in sets }) { "Themes without colours: ${themes.map { it[0] }.filter { (it to false) !in sets || (it to true) !in sets }}" }
        fun colours(id: String, light: Boolean): String {
            val v = sets["alcova" to light].orEmpty() + sets.getValue(id to light)
            return "Colours(" + listOf("bg", "bg2", "up", "ink", "dim", "accent", "accent2", "on", "bad", "glass", "line", "accent3").joinToString { argb(v.getValue("--$it")) } + ")"
        }
        out.get().file("ThemeList.kt").asFile.writeText("package io.github.mrx31415.alcova.core\n\ninternal val themeList = listOf(\n" + themes.joinToString("") { l -> val (id, name, hint, group) = l; val (night, morning) = l.drop(4)
            val corner = (sets.getValue(id to false)["--r"] ?: "12px").removeSuffix("px").toInt()
            // How narrow headings are, how round the rest is beside the corners, and capitals.
            val v = sets.getValue(id to false); val tight = (v["--tight"] ?: "74%").removeSuffix("%"); val round = v["--rs"] ?: "1"; val capitals = v["--case"] == "uppercase"
            "    Theme(\"$id\", \"$name\", \"$hint\", \"$group\", $corner, $tight, ${round}f, $capitals, ${colours(id, false)}, ${colours(id, true)}, \"$night\", \"${morning.ifEmpty { night }}\"),\n"
        } + ")\n/** The paintings, and which part of them a narrow screen shows. */\ninternal val focusList = mapOf(" + Regex("""([a-z]+): \[(\d{3,4}), """).findAll(paintings.get().asFile.readText()).joinToString { "\"${it.groupValues[1]}\" to ${it.groupValues[2]}" } + ")\n")
    }
}
val themes = tasks.register<Themes>("themes") {
    val web = rootProject.layout.projectDirectory.dir("../server/web/src")
    names = web.file("lib/themes.ts"); colours = web.file("themes.css"); first = web.file("app.css"); paintings = web.file("lib/paintings.ts")
}
androidComponents.onVariants { it.sources.kotlin!!.addGeneratedSourceDirectory(themes, Themes::out) }
dependencies {
    api(platform(libs.compose.bom))
    api(libs.compose.runtime)
    api(libs.okhttp)
    api(libs.exoplayer)
    api(libs.coroutines)
    implementation(libs.media3.okhttp)
    api(libs.json)
    testImplementation(libs.junit)
    testImplementation(libs.mockwebserver)
}
