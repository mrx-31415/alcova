package io.github.mrx31415.alcova.core

/** Each as 0xAARRGGBB, named as in the web app's app.css. */
data class Colours(val bg: Long, val panel: Long, val up: Long, val text: Long, val dim: Long, val accent: Long, val second: Long, val on: Long, val bad: Long)
/** The list itself is made from the web app's files when this is built: see build.gradle.kts. */
data class Theme(val id: String, val name: String, val hint: String, val group: String, val corner: Int, val dark: Colours, val light: Colours) {
    companion object {
        val all: List<Theme> = themeList
        /** One that is gone, or was never chosen, is Alcova's own look. */
        fun of(id: String?) = all.firstOrNull { it.id == id } ?: all.first()
    }
}
