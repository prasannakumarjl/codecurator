package dev.codecurator.jetbrains

import com.google.gson.JsonParser
import com.intellij.execution.ExecutionException
import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.execution.configurations.PathEnvironmentVariableUtil
import com.intellij.execution.process.CapturingProcessHandler
import com.intellij.openapi.project.Project
import com.intellij.openapi.util.SystemInfo
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.util.EnvironmentUtil
import java.io.File
import java.nio.charset.StandardCharsets

class CuratorException(message: String) : Exception(message)

/** Runs `curator [passes] --stdin-filepath <file> --json` on a document's text. */
object CuratorRunner {
    private val EXTENSIONS = setOf(
        "js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "vue", "svelte", "dart", "swift", "kt", "py", "java",
        "go",
    )

    data class Finding(val severity: String, val code: String, val message: String)

    /** `output` is null when Curator changes nothing. */
    data class Result(val output: String?, val findings: List<Finding>)

    fun supports(file: VirtualFile): Boolean =
        file.isInLocalFileSystem && file.extension?.lowercase() in EXTENSIONS && !file.name.endsWith(".d.ts")

    private fun binary(project: Project?): String {
        val configured = CuratorSettings.get().curatorPath.trim()
        if (configured.isNotEmpty()) return configured
        val base = project?.basePath
        if (base != null) {
            val local = File(base, "node_modules/.bin/curator")
            if (local.canExecute()) return local.path
        }
        // Also above the project (a monorepo whose IDE project is a package).
        var dir = base?.let { File(it).parentFile }
        while (dir != null) {
            val local = File(dir, "node_modules/.bin/curator")
            if (local.canExecute()) return local.path
            dir = dir.parentFile
        }
        return installed() ?: "curator"
    }

    private val NAMES = if (SystemInfo.isWindows) listOf("curator.cmd", "curator.exe", "curator") else listOf("curator")

    /**
     * A global install. An IDE opened from the Dock or Start menu does not get the PATH of the user's
     * shell, so `npm i -g codecurator` under nvm, Volta, Homebrew or pnpm is invisible to a bare
     * `curator`: look in the shell's PATH (the IDE loads it) and in the usual install folders.
     */
    internal fun installed(home: String = System.getProperty("user.home")): String? {
        for (name in NAMES) PathEnvironmentVariableUtil.findInPath(name)?.let { if (it.canExecute()) return it.path }
        val dirs = mutableListOf<File>()
        File(home, ".nvm/versions/node").listFiles()?.sortedWith { a, b -> compareVersions(version(b.name), version(a.name)) }?.forEach { dirs += File(it, "bin") }
        System.getenv("NVM_BIN")?.let { dirs.add(0, File(it)) }
        dirs += listOf(
            File(home, ".volta/bin"), File(home, ".npm-global/bin"), File(home, "Library/pnpm"),
            File(home, ".local/share/pnpm"), File(home, ".local/bin"), File(home, ".cargo/bin"),
            File("/opt/homebrew/bin"), File("/usr/local/bin"),
        )
        System.getenv("APPDATA")?.let { dirs += File(it, "npm") }
        for (dir in dirs) for (name in NAMES) {
            val f = File(dir, name)
            if (f.isFile && f.canExecute()) return f.path
        }
        return null
    }

    private fun version(name: String): List<Int> =
        name.removePrefix("v").split('.').map { it.toIntOrNull() ?: 0 }.let { it + List(3 - it.size.coerceAtMost(3)) { 0 } }
            .let { v -> listOf(v[0], v[1], v[2]) }

    private fun compareVersions(a: List<Int>, b: List<Int>) = a.zip(b).map { (x, y) -> x.compareTo(y) }.firstOrNull { it != 0 } ?: 0

    /** `curator <args>` in `dir`: its standard output, or a [CuratorException]. */
    fun cli(args: List<String>, dir: String, project: Project?, timeoutMs: Int = 120_000): String {
        val exe = binary(project)
        val command = GeneralCommandLine(exe).withCharset(StandardCharsets.UTF_8).withParameters(args)
            .withWorkDirectory(dir)
        File(exe).parentFile?.takeIf { File(exe).isAbsolute && it.isDirectory }?.let { bin ->
            val path = command.effectiveEnvironment["PATH"] ?: EnvironmentUtil.getValue("PATH") ?: ""
            command.withEnvironment("PATH", bin.path + File.pathSeparator + path)
        }
        val handler = try {
            CapturingProcessHandler(command)
        } catch (e: ExecutionException) {
            throw CuratorException("could not find or run `${command.exePath}`: ${e.message}. Install it with `npm i -g codecurator` (or add codecurator to the project), or set its full path in Settings | Tools | Curator.")
        }
        handler.processInput.close()
        val out = handler.runProcess(timeoutMs)
        if (out.isTimeout) throw CuratorException("`${command.exePath}` timed out")
        if (out.exitCode != 0) throw CuratorException("`${command.exePath} ${args.joinToString(" ")}` failed: ${out.stderr.trim()}")
        return out.stdout
    }

    fun run(text: String, path: String, project: Project?, timeoutMs: Int = 10_000): Result {
        val settings = CuratorSettings.get()
        val exe = binary(project)
        val command = GeneralCommandLine(exe).withCharset(StandardCharsets.UTF_8)
        // The npm launcher is `#!/usr/bin/env node`: under nvm, node sits next to it and is not on the
        // IDE's PATH, so put the launcher's folder first.
        File(exe).parentFile?.takeIf { File(exe).isAbsolute && it.isDirectory }?.let { bin ->
            val path = command.effectiveEnvironment["PATH"] ?: EnvironmentUtil.getValue("PATH") ?: ""
            command.withEnvironment("PATH", bin.path + File.pathSeparator + path)
        }
        if (settings.passes == "organise" || settings.passes == "clean") command.addParameter(settings.passes)
        command.addParameters("--stdin-filepath", path, "--json")
        // The file's folder: it exists (a project's base path may not), and Curator finds the config from
        // the file's path anyway.
        File(path).parentFile?.takeIf { it.isDirectory }?.let { command.withWorkDirectory(it) }
        val handler = try {
            CapturingProcessHandler(command)
        } catch (e: ExecutionException) {
            throw CuratorException("could not find or run `${command.exePath}`: ${e.message}. Install it with `npm i -g codecurator` (or add codecurator to the project), or set its full path in Settings | Tools | Curator (run `which curator` in a terminal to get it).")
        }
        // Curator reads all of stdin before it writes anything, so writing first cannot block.
        handler.processInput.use { it.write(text.toByteArray(StandardCharsets.UTF_8)) }
        val out = handler.runProcess(timeoutMs)
        if (out.isTimeout) throw CuratorException("`${command.exePath}` timed out")
        if (out.exitCode != 0) throw CuratorException("`${command.exePath}` failed: ${out.stderr.trim()}")
        return try {
            val json = JsonParser.parseString(out.stdout).asJsonObject
            val output = json.get("output")?.takeUnless { it.isJsonNull }?.asString
            val findings = json.getAsJsonArray("findings")?.map {
                val f = it.asJsonObject
                Finding(
                    f.get("severity")?.asString ?: "info",
                    f.get("code")?.asString ?: "",
                    f.get("message")?.asString ?: "",
                )
            } ?: emptyList()
            Result(output, findings)
        } catch (e: RuntimeException) {
            throw CuratorException("`${command.exePath}` printed no JSON (needs a Curator version with `--stdin-filepath --json`)")
        }
    }
}
