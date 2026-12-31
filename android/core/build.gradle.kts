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
