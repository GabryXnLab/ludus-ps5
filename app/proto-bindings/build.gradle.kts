import javax.inject.Inject

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
}

val abis = providers.gradleProperty("ludus.abis").orElse("arm64-v8a,x86_64").get()
    .split(',').map { it.trim() }.filter { it.isNotEmpty() }
val repoRoot = rootDir.resolve("..").canonicalFile
val jniDir = layout.buildDirectory.dir("jniLibs")

android {
    namespace = "com.nuvyx.ludus.proto"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        minSdk = 26
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets.getByName("main") {
        // Binding generati e versionati da crates/ludus-proto-ffi/build-android.sh: si compilano così come sono.
        // `ludus.bindingsDir` li ridirige (prove senza il file versionato).
        val dir = providers.gradleProperty("ludus.bindingsDir").orNull
            ?: repoRoot.resolve("crates/ludus-proto-ffi/bindings/kotlin").absolutePath
        java.srcDir(dir)
        jniLibs.srcDir(jniDir)
    }
}

kotlin {
    compilerOptions.jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
}

// Le .so del crate FFI: lo script compila con cargo-ndk per ogni ABI. Percorsi relativi negli input
// (build cache di Gradle condivisibile fra worktree).
abstract class ProtoJni @Inject constructor(private val execOps: ExecOperations) : DefaultTask() {
    @get:Internal abstract val script: Property<String>
    @get:Internal abstract val workDir: Property<String>
    @get:Input abstract val abiList: ListProperty<String>
    @get:OutputDirectory abstract val outDir: DirectoryProperty

    @TaskAction
    fun build() {
        val out = outDir.get().asFile
        out.deleteRecursively()
        execOps.exec {
            workingDir(workDir.get())
            environment("JNI_DIR", out.absolutePath)
            commandLine(listOf(script.get()) + abiList.get())
        }
    }
}

val buildProtoJni by tasks.registering(ProtoJni::class) {
    group = "ludus"
    description = "Compila libludus_proto_ffi.so per le ABI di ludus.abis"
    script.set(repoRoot.resolve("crates/ludus-proto-ffi/build-android.sh").absolutePath)
    workDir.set(repoRoot.absolutePath)
    abiList.set(abis)
    outDir.set(jniDir)
    inputs.files(
        fileTree(repoRoot.resolve("crates/ludus-proto")) { exclude("target/**") },
        fileTree(repoRoot.resolve("crates/ludus-proto-ffi")) { exclude("target/**", "bindings/**", "tests/**") },
    ).withPathSensitivity(PathSensitivity.RELATIVE).withPropertyName("protoSources")
    outputs.cacheIf { true }
}

tasks.named("preBuild") { dependsOn(buildProtoJni) }

dependencies {
    // L'AAR porta libjnidispatch.so per ogni ABI (il jar semplice no).
    api("${libs.jna.get().module}:${libs.jna.get().versionConstraint.requiredVersion}@aar")
}
