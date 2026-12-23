import java.io.FileInputStream
import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

// Release signing configuration (doc 12):
//   * Prefer android/key.properties (git-ignored; standard Flutter keys
//     storeFile/storePassword/keyAlias/keyPassword), OR
//   * Environment variables LIORA_KEYSTORE_PATH, LIORA_KEYSTORE_PASSWORD,
//     LIORA_KEY_ALIAS, LIORA_KEY_PASSWORD (used by CI release builds).
// If no keystore is configured the release build falls back to the debug key
// with a loud warning so local test builds still install. Never commit a
// keystore or passwords; the Android release build of record must be signed
// with the real key.
val keystoreProperties = Properties()
val keystorePropertiesFile = rootProject.file("key.properties")
if (keystorePropertiesFile.exists()) {
    FileInputStream(keystorePropertiesFile).use { keystoreProperties.load(it) }
}

fun signingValue(property: String, env: String): String? {
    val fromEnv = System.getenv(env)?.trim()
    if (!fromEnv.isNullOrEmpty()) return fromEnv
    val fromProps = keystoreProperties.getProperty(property)?.trim()
    return fromProps?.takeIf { it.isNotEmpty() }
}

val releaseStorePath = signingValue("storeFile", "LIORA_KEYSTORE_PATH")
val releaseStorePassword = signingValue("storePassword", "LIORA_KEYSTORE_PASSWORD")
val releaseKeyAlias = signingValue("keyAlias", "LIORA_KEY_ALIAS")
val releaseKeyPassword = signingValue("keyPassword", "LIORA_KEY_PASSWORD")
val hasReleaseKeystore = listOf(
    releaseStorePath,
    releaseStorePassword,
    releaseKeyAlias,
    releaseKeyPassword,
).all { it != null }

android {
    namespace = "app.liora"
    compileSdk = 36
    ndkVersion = "30.0.16248370"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "app.liora"
        // mobile_scanner requires API 23+; Liora targets modern Android (8.0+).
        minSdk = 26
        targetSdk = 36
        versionCode = flutter.versionCode
        versionName = flutter.versionName
        ndk {
            // Liora ships native Rust FFI (libliora_ffi.so) for 64-bit ARM devices and x86_64 emulators.
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    signingConfigs {
        if (hasReleaseKeystore) {
            create("release") {
                storeFile = rootProject.file(releaseStorePath!!)
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
                enableV1Signing = true
                enableV2Signing = true
                enableV3Signing = true
            }
        }
    }

    packaging {
        jniLibs {
            // Extract native libraries so DynamicLibrary.open("libliora_ffi.so") works on every API level.
            useLegacyPackaging = true
        }
    }

    buildTypes {
        release {
            if (hasReleaseKeystore) {
                signingConfig = signingConfigs.getByName("release")
            } else {
                logger.warn(
                    "Liora: No release keystore configured (android/key.properties or LIORA_KEYSTORE_* env vars). " +
                        "Falling back to the DEBUG signing key — do not distribute this APK as a final release."
                )
                signingConfig = signingConfigs.getByName("debug")
            }
            isMinifyEnabled = false
            isShrinkResources = false
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}
