package io.github.mrx31415.alcova.core

/** Each as 0xAARRGGBB, named as in the web app's app.css. */
data class Colours(val bg: Long, val panel: Long, val up: Long, val text: Long, val dim: Long, val accent: Long, val second: Long, val on: Long, val bad: Long, /** The bar, which lets a little through */ val glass: Long, val line: Long, /** Ratings */ val third: Long)
/** The list itself is made from the web app's files when this is built: see build.gradle.kts. */
data class Theme(val id: String, val name: String, val hint: String, val group: String, val corner: Int, /** How wide headings are, of 100 */ val tight: Int, /** For what is rounder than a card: times what the web app has there */ val round: Float, val capitals: Boolean, val dark: Colours, val light: Colours, private val night: String, private val morning: String) {
    /** The painting behind it. Null if it has none, or one that only the web app can draw. */
    fun painting(light: Boolean) = (if (light) morning else night).takeIf { it in focusList }
    companion object {
        /** The middle of what a narrow screen shows of a painting, of 1600 across. */
        fun focus(painting: String): Int = focusList[painting] ?: 800
        val all: List<Theme> = themeList
        /** One that is gone, or was never chosen, is Alcova's own look. */
        fun of(id: String?) = all.firstOrNull { it.id == id } ?: all.first()
    }
}
