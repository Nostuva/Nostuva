import java.io.File
import org.apache.tools.ant.taskdefs.condition.Os
import org.gradle.api.DefaultTask
import org.gradle.api.GradleException
import org.gradle.api.logging.LogLevel
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.TaskAction
import javax.inject.Inject
import org.gradle.process.ExecOperations

private val ABI_BY_TARGET = mapOf(
    "aarch64" to "arm64-v8a",
    "armv7" to "armeabi-v7a",
    "i686" to "x86",
    "x86_64" to "x86_64",
)

abstract class BuildTask : DefaultTask() {
    @get:Inject
    abstract val execOperations: ExecOperations

    @Input
    var rootDirRel: String? = null
    @Input
    var projectDir: String? = null
    @Input
    var target: String? = null
    @Input
    var release: Boolean? = null

    @TaskAction
    fun assemble() {
        if (usePrebuiltLibrary()) return
        val executable = """bun""";
        try {
            runTauriCli(executable)
        } catch (e: Exception) {
            if (Os.isFamily(Os.FAMILY_WINDOWS)) {
                // Try different Windows-specific extensions
                val fallbacks = listOf(
                    "$executable.exe",
                    "$executable.cmd",
                    "$executable.bat",
                )

                var lastException: Exception = e
                for (fallback in fallbacks) {
                    try {
                        runTauriCli(fallback)
                        return
                    } catch (fallbackException: Exception) {
                        lastException = fallbackException
                    }
                }
                throw lastException
            } else {
                throw e;
            }
        }
    }

    // `tauri android build` has already compiled and linked this library. A second cargo pass
    // here is not a no-op on a clean checkout: tauri and wry watch the Kotlin files their build
    // scripts write, so it rebuilds them and the app crate (tauri-apps/tauri#15910).
    // The release job opts in with NOSTUVA_ANDROID_PREBUILT_LIB=1.
    private fun usePrebuiltLibrary(): Boolean {
        if (System.getenv("NOSTUVA_ANDROID_PREBUILT_LIB") != "1" || release != true) return false
        val abi = ABI_BY_TARGET[target] ?: throw GradleException("no ABI known for target $target")
        val libraries = File(projectDir, "src/main/jniLibs/$abi")
            .listFiles { file -> file.name.endsWith(".so") && file.exists() }
            .orEmpty()
        if (libraries.isEmpty()) {
            throw GradleException("NOSTUVA_ANDROID_PREBUILT_LIB is set but src/main/jniLibs/$abi holds no built library")
        }
        logger.lifecycle("Using the library tauri android build linked: ${libraries.joinToString { it.name }} ($abi)")
        return true
    }

    fun runTauriCli(executable: String) {
        val rootDirRel = rootDirRel ?: throw GradleException("rootDirRel cannot be null")
        val target = target ?: throw GradleException("target cannot be null")
        val release = release ?: throw GradleException("release cannot be null")
        val args = listOf("tauri", "android", "android-studio-script");

        execOperations.exec {
            workingDir(File(projectDir, rootDirRel))
            executable(executable)
            args(args)
            if (logger.isEnabled(LogLevel.DEBUG)) {
                args("-vv")
            } else if (logger.isEnabled(LogLevel.INFO)) {
                args("-v")
            }
            if (release) {
                args("--release")
            }
            args(listOf("--target", target))
        }.assertNormalExitValue()
    }
}