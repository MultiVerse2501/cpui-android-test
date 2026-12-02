import groovy.json.JsonSlurper

plugins {
    id("com.android.application")
}

// This Gradle project packages the crate one directory above `android/`.
val workspace = rootDir.resolve("..")
val rustPackage = "cpui-android-test"
val abis = providers.gradleProperty("cpui.abis").get().split(',').map(String::trim)
val minimumSdk = 26
val cargo = File(System.getProperty("user.home"), ".cargo/bin/cargo.exe")

// CPUI's activity and input view ship as Java source inside the cpui crate.
val cpuiJava = providers.exec {
    workingDir = workspace
    commandLine(cargo.path, "metadata", "--format-version", "1")
}.standardOutput.asText.get().let { metadata ->
    @Suppress("UNCHECKED_CAST")
    val packages = (JsonSlurper().parseText(metadata) as Map<String, Any>)["packages"] as List<Map<String, Any>>
    val manifest = packages.first { it["name"] == "cpui" }["manifest_path"] as String
    File(manifest).resolveSibling("android/java")
}

val rustLibraries = layout.buildDirectory.dir("rust").get().asFile

android {
    namespace = "dev.cpui.androidtest"
    compileSdk {
        version = release(37) {
            minorApiLevel = 0
        }
    }
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "dev.cpui.androidtest"
        minSdk = minimumSdk
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        ndk {
            abiFilters += abis
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }

    sourceSets {
        getByName("main") {
            java.srcDir(cpuiJava)
            jniLibs.srcDir(rustLibraries)
        }
    }

    buildTypes {
        debug {
            isDebuggable = true
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = false
        }
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }
}

// Release-optimized native code inside the debuggable APK. cargo-ndk points Cargo at the NDK linker.
// On a Windows host with no registered Windows Kit, kernel32 and the UCRT have to be added to LIB.
// Directories that are not present are skipped, so a machine with a normal LIB does not need them.
val hostLibs = listOf(
    File("C:/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231/lib/x64"),
    File("F:/AndroidSDK/winsdk-libs/c/um/x64"),
    File("F:/AndroidSDK/winsdk-libs/c/ucrt/x64"),
).filter { it.isDirectory }
val windowsLibs = (hostLibs.map { it.path } + listOfNotNull(System.getenv("LIB")))
    .joinToString(File.pathSeparator)

val cargoBuild = tasks.register<Exec>("cargoBuild") {
    workingDir = workspace
    environment("ANDROID_NDK_HOME", androidComponents.sdkComponents.ndkDirectory.get().asFile.path)
    environment("LIB", windowsLibs)
    commandLine(
        listOf(cargo.path, "ndk") +
            abis.flatMap { listOf("--target", it) } +
            listOf("--platform", minimumSdk.toString(), "--output-dir", rustLibraries.path) +
            listOf("build", "--release", "--package", rustPackage),
    )
    outputs.upToDateWhen { false }
}

// wrap.sh sits beside the library so the process starts with CPUI_TRACE=1.
// Copy the .so here as well: cargo-ndk's own copy lands in this build directory and a later
// Gradle clean of unregistered outputs can remove it before packaging.
val jniLibs = tasks.register<Copy>("jniLibs") {
    dependsOn(cargoBuild)
    from(layout.projectDirectory.file("wrap.sh"))
    from(workspace.resolve("target/aarch64-linux-android/release/libcpui_android_test.so"))
    into(rustLibraries.resolve("arm64-v8a"))
}

tasks.named("preBuild") {
    dependsOn(jniLibs)
}

tasks.configureEach {
    if (name.startsWith("merge") && name.contains("Jni")) {
        dependsOn(jniLibs)
    }
}
