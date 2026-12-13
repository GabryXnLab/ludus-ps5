plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "com.nuvyx.ludus"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "com.nuvyx.ludus"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        // Solo le ABI per cui esiste la .so: l'AAR di JNA porterebbe anche mips/armeabi/x86.
        ndk { abiFilters += providers.gradleProperty("ludus.abis").orElse("arm64-v8a,x86_64").get().split(",") }
    }
    buildTypes {
        release {
            // R8 spento in v1 (JNA e binding vanno per riflessione). Firma di debug: installabile, non pubblicabile.
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    // libjnidispatch.so e libludus_proto_ffi.so su disco in nativeLibraryDir.
    // keepDebugSymbols: su dev-server (aarch64) il llvm-strip x86_64 di AGP non parte e lascia file «\001»;
    // la .so di ludus-proto-ffi è piccola (~1 MB) e arriva già in release.
    packaging { jniLibs { useLegacyPackaging = true; keepDebugSymbols += "**/*.so" } }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions.jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
}

dependencies {
    implementation(project(":proto-bindings"))
    implementation(libs.compose.runtime)
    implementation(libs.compose.foundation)
    implementation(libs.compose.ui)
    implementation(libs.compose.animation)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.runtime)
    implementation(libs.coroutines.android)
    implementation(libs.okhttp)
    testImplementation(libs.junit)
}
