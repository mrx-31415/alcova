package io.github.mrx31415.alcova.core

import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.PBEKeySpec

/** A code of arrows and digits, for keeping children out. Any remote can press it, and nobody has to type. */
object Lock {
    const val SHORTEST = 4
    const val LONGEST = 12
    private const val ROUNDS = 20_000

    fun make(code: String): String { val salt = ByteArray(16).also { SecureRandom().nextBytes(it) }; return text(salt) + ":" + text(hash(code, salt)) }
    fun fits(code: String, lock: String): Boolean {
        val (salt, want) = lock.split(':').map { Base64.getDecoder().decode(it) }
        return MessageDigest.isEqual(hash(code, salt), want)
    }
    /** How long to wait after so many wrong ones, in milliseconds: nothing for the first four, then ever longer. */
    fun pause(wrong: Int): Long = if (wrong < 5) 0 else (30_000L shl (wrong - 5).coerceAtMost(5))

    private fun hash(code: String, salt: ByteArray) = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(PBEKeySpec(code.toCharArray(), salt, ROUNDS, 256)).encoded
    private fun text(b: ByteArray) = Base64.getEncoder().encodeToString(b)
}

/** The dots of a pattern, 1 to 9 by row, with one more on it. A dot that lies right between two is joined as well, so what one sees is what counts. */
fun joined(dots: String, next: Char): String {
    if (next in dots) return dots
    val a = (dots.lastOrNull() ?: return "$next") - '1'; val b = next - '1'
    val mid = if ((a / 3 + b / 3) % 2 == 0 && (a % 3 + b % 3) % 2 == 0) '1' + ((a / 3 + b / 3) / 2 * 3 + (a % 3 + b % 3) / 2) else null
    return dots + (if (mid != null && mid !in dots) "$mid" else "") + next
}
