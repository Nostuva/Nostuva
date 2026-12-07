import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val onnxRuntimeAar = file("../../../models/onnxruntime-android-1.24.3.aar")
val onnxRuntimeJniLibsDir = layout.buildDirectory.dir("generated/onnxruntimeJniLibs")

val extractOnnxRuntimeJniLibs by tasks.registering(Copy::class) {
    from(zipTree(onnxRuntimeAar)) {
        include("jni/**/libonnxruntime.so")
        eachFile {
            relativePath = RelativePath(true, *relativePath.segments.drop(1).toTypedArray())
        }
        includeEmptyDirs = false
    }
    into(onnxRuntimeJniLibsDir)
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

val releaseKeystoreProperties = Properties().apply {
    val propFile = file("../keystore.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}
val hasReleaseSigning = releaseKeystoreProperties.getProperty("storeFile") != null
val unsignedRelease = System.getenv("NOKOZU_UNSIGNED_RELEASE") == "1"

android {
    compileSdk = 37
    ndkVersion = "29.0.14206865"
    buildToolsVersion = "36.1.0"
    namespace = "com.nostuva.app"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.nostuva.app"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        minSdk = 24
        targetSdk = 37
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                keyAlias = releaseKeystoreProperties.getProperty("keyAlias")
                    ?: error("keystore.properties is missing keyAlias")
                keyPassword = releaseKeystoreProperties.getProperty("keyPassword")
                    ?: releaseKeystoreProperties.getProperty("password")
                    ?: error("keystore.properties is missing password")
                storeFile = file(
                    releaseKeystoreProperties.getProperty("storeFile")
                        ?: error("keystore.properties is missing storeFile"),
                )
                storePassword = releaseKeystoreProperties.getProperty("storePassword")
                    ?: releaseKeystoreProperties.getProperty("password")
                    ?: error("keystore.properties is missing password")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            // A second dev build installs beside the first with its own bundle.android.debugApplicationIdSuffix (--config) and ORG_GRADLE_PROJECT_nostuvaLabel.
            applicationIdSuffix = ".dev"
            manifestPlaceholders["appLabel"] = providers.gradleProperty("nostuvaLabel").orNull ?: "Nostuva"
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false

        }
        getByName("release") {
            manifestPlaceholders["appLabel"] = "Nostuva"
            signingConfigs.findByName("release")?.let { signingConfig = it }
            optimization {
               enable = true
            }
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    buildFeatures {
        buildConfig = true
    }
    sourceSets {
        getByName("main") {
            jniLibs.srcDir(onnxRuntimeJniLibsDir.get().asFile)
        }
    }
}

androidComponents {
    onVariants(selector().withBuildType("debug")) { variant ->
        variant.packaging.jniLibs.keepDebugSymbols.addAll(
            listOf("*/arm64-v8a/*.so", "*/armeabi-v7a/*.so", "*/x86/*.so", "*/x86_64/*.so"),
        )
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.16.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    implementation("androidx.core:core-splashscreen:1.2.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = file("tauri.build.gradle.kts"))

tasks.matching {
    it.name.startsWith("merge") && it.name.endsWith("JniLibFolders")
}.configureEach {
    dependsOn(extractOnnxRuntimeJniLibs)
}

gradle.taskGraph.whenReady(object : Action<TaskExecutionGraph> {
    override fun execute(graph: TaskExecutionGraph) {
        if (unsignedRelease && hasReleaseSigning) {
            throw GradleException("unsigned packaging must not receive keystore.properties")
        }
        if (!hasReleaseSigning && !unsignedRelease && graph.allTasks.any { it.name.contains("Release") }) {
            throw GradleException("release builds require a signed ../keystore.properties")
        }
    }
})
