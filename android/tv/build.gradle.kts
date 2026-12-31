plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose)
}
android {
    namespace = "io.github.mrx31415.alcova.tv"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "io.github.mrx31415.alcova.tv"
        minSdk = 26
        targetSdk = 36
        versionName = rootProject.file("../version.txt").readText().trim()
        versionCode = versionName!!.split('.').fold(0) { n, x -> n * 1000 + x.toInt() }
        // Another place only to try an update: -Preleases=URL
        buildConfigField("String", "RELEASES", "\"${providers.gradleProperty("releases").getOrElse("https://api.github.com/repos/mrx-31415/alcova/releases/latest")}\"")
    }
    buildFeatures { buildConfig = true }
    // Only a release has the real key: see .github/workflows/release.yml. Everywhere else it is this computer's own for trials.
    val key = providers.environmentVariable("ALCOVA_ANDROID_KEY").orNull
    if (key != null) signingConfigs.create("release") {
        storeFile = file(key); storeType = "pkcs12"; keyAlias = "alcova"
        storePassword = providers.environmentVariable("ALCOVA_ANDROID_KEY_PASSWORD").get(); keyPassword = storePassword
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // Speed is only judged on this build.
            signingConfig = signingConfigs.getByName(if (key != null) "release" else "debug")
        }
    }
}
kotlin { jvmToolchain(17) }
dependencies {
    implementation(project(":core"))
    implementation(libs.compose.foundation)
    implementation(libs.activity)
    implementation(libs.tv)
    implementation(libs.coil)
    implementation(libs.coil.okhttp)
    implementation(libs.qr)
}
