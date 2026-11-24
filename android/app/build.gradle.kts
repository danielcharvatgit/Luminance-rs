import java.io.File

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// The version comes from ../../Cargo.toml (build-apk.sh passes it as
// -PluminanceVersion); a plain Android Studio build reads the file itself.
val semver: String = (findProperty("luminanceVersion") as String?)
    ?: Regex("""(?m)^version = "(.*)"""").find(File(rootDir, "../Cargo.toml").readText())!!.groupValues[1]
val numeric = semver.substringBefore('-').substringBefore('+').split('.').map { it.toInt() }

android {
    namespace = "io.github.luminance_rs.luminance"
    compileSdk = 35

    defaultConfig {
        applicationId = "io.github.luminance_rs.luminance"
        minSdk = 26
        targetSdk = 35
        versionCode = numeric[0] * 10000 + numeric[1] * 100 + numeric[2]
        versionName = semver
    }

    signingConfigs {
        // A real release key, when given; otherwise the debug key (installable,
        // but not for an app store).
        val keystore = System.getenv("LUMINANCE_KEYSTORE")
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("LUMINANCE_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("LUMINANCE_KEY_ALIAS")
                keyPassword = System.getenv("LUMINANCE_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
}
