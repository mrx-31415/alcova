plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.compose)
}
// What the TV and the phone have in common beyond the server: being signed in, the lists, the player and the look. Neither one's controls.
android {
    namespace = "io.github.mrx31415.alcova.shared"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig { minSdk = 26 }
}
kotlin { jvmToolchain(17) }
dependencies {
    api(project(":core"))
    api(libs.compose.foundation)
    api(libs.activity)
    api(libs.coil)
    api(libs.coil.okhttp)
}
