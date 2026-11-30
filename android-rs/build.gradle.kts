// Packages the all-Rust app: libaerofast_app.so (built from app-rs/ with cargo-ndk into build/rustJniLibs)
plugins {
  alias(libs.plugins.android.application)
}

android {
  namespace = "com.aistudio.aerofast.rust"
  compileSdk { version = release(36) { minorApiLevel = 1 } }

  defaultConfig {
    // Installs next to the current app while the Rust app is a preview
    applicationId = "com.aistudio.aerofast.trmst.rust"
    // Slint's Android backend loads its helper with InMemoryDexClassLoader (API 26)
    minSdk = 26
    targetSdk = 36
    versionCode = 1
    versionName = "2.0-preview"
  }

  signingConfigs {
    create("debugConfig") {
      storeFile = file("${rootDir}/debug.keystore")
      storePassword = "android"
      keyAlias = "androiddebugkey"
      keyPassword = "android"
    }
  }
  buildTypes {
    debug {
      if (file("${rootDir}/debug.keystore").exists()) {
        signingConfig = signingConfigs.getByName("debugConfig")
      }
    }
  }
  sourceSets {
    getByName("main") { jniLibs.directories.add(layout.buildDirectory.dir("rustJniLibs").get().asFile.path) }
  }
}

dependencies {
  // On-phone text reading of drawings (the same ML Kit model the Kotlin app used)
  implementation("com.google.android.gms:play-services-mlkit-text-recognition:19.0.1")
}
