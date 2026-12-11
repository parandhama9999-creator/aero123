// Packages the app: libaerofast_app.so (built from app-rs/ with cargo-ndk into build/rustJniLibs)
plugins {
  alias(libs.plugins.android.application)
}

android {
  namespace = "com.aistudio.aerofast.rust"
  compileSdk { version = release(36) { minorApiLevel = 1 } }

  defaultConfig {
    // The same id as the earlier Kotlin app, so this installs as its update and keeps the user's settings
    // (app-rs/src/migrate.rs reads them on first start). versionCode must stay above the Kotlin app's 1.
    applicationId = "com.aistudio.aerofast.trmst"
    // Slint's Android backend loads its helper with InMemoryDexClassLoader (API 26)
    minSdk = 26
    targetSdk = 36
    versionCode = 2
    versionName = "2.0"
  }

  // The same keys as the earlier Kotlin app: an update installs over the old app only when it is signed with
  // the key the old app was signed with.
  signingConfigs {
    create("release") {
      val keystorePath = System.getenv("KEYSTORE_PATH") ?: "${rootDir}/my-upload-key.jks"
      storeFile = file(keystorePath)
      storePassword = System.getenv("STORE_PASSWORD")
      keyAlias = "upload"
      keyPassword = System.getenv("KEY_PASSWORD")
    }
    create("debugConfig") {
      storeFile = file("${rootDir}/debug.keystore")
      storePassword = "android"
      keyAlias = "androiddebugkey"
      keyPassword = "android"
    }
  }
  buildTypes {
    release {
      isDebuggable = false
      // No R8: the Rust code calls AeroActivity's methods by name over JNI, and the Java part is a few small
      // classes (the size is in the native library, which is built stripped and with LTO).
      isMinifyEnabled = false
      signingConfig = signingConfigs.getByName("release")
    }
    debug {
      if (file("${rootDir}/debug.keystore").exists()) {
        signingConfig = signingConfigs.getByName("debugConfig")
      }
    }
  }
  sourceSets {
    getByName("main") { jniLibs.directories.add(layout.buildDirectory.dir("rustJniLibs").get().asFile.path) }
  }
  dependenciesInfo {
    includeInApk = false
    includeInBundle = true
  }
}

dependencies {
  // On-phone text reading of drawings (the ML Kit model downloads through Play Services on first use)
  implementation("com.google.android.gms:play-services-mlkit-text-recognition:19.0.1")
}
