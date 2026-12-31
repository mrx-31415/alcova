package io.github.mrx31415.alcova.core

import android.content.Context
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** Which server, and this device's token for it. In the app's private storage, which is left out of backups. */
class Keep(context: Context) {
    private val p = context.getSharedPreferences("alcova", Context.MODE_PRIVATE)
    val server: HttpUrl? get() = p.getString("server", null)?.toHttpUrlOrNull()
    val token: String? get() = p.getString("token", null)
    fun server(u: HttpUrl?) = p.edit().clear().apply { if (u != null) putString("server", u.toString()) }.apply()
    fun token(t: String?) = p.edit().apply { if (t == null) remove("token") else putString("token", t) }.apply()
}
