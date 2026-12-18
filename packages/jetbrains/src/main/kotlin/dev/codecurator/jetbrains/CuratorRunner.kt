package dev.codecurator.jetbrains

import com.google.gson.JsonParser
import com.intellij.execution.ExecutionException
import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.execution.process.CapturingProcessHandler
import com.intellij.openapi.project.Project
import com.intellij.openapi.vfs.VirtualFile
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
        return "curator"
    }

    fun run(text: String, path: String, project: Project?, timeoutMs: Int = 10_000): Result {
        val settings = CuratorSettings.get()
        val command = GeneralCommandLine(binary(project)).withCharset(StandardCharsets.UTF_8)
        if (settings.passes == "organise" || settings.passes == "clean") command.addParameter(settings.passes)
        command.addParameters("--stdin-filepath", path, "--json")
        // The file's folder: it exists (a project's base path may not), and Curator finds the config from
        // the file's path anyway.
        File(path).parentFile?.takeIf { it.isDirectory }?.let { command.withWorkDirectory(it) }
        val handler = try {
            CapturingProcessHandler(command)
        } catch (e: ExecutionException) {
            throw CuratorException("could not run `${command.exePath}`: ${e.message}. Install codecurator or set its path in Settings | Tools | Curator.")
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
