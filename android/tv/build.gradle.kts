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
        versionCode = 1
        versionName = rootProject.file("../version.txt").readText().trim()
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // Speed is only judged on this build. Until there is a key for releases it is signed as a trial.
            signingConfig = signingConfigs.getByName("debug")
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
