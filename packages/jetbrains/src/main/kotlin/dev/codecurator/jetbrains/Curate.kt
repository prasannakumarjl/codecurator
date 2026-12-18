package dev.codecurator.jetbrains

import com.intellij.notification.NotificationGroupManager
import com.intellij.notification.NotificationType
import com.intellij.openapi.editor.Document
import com.intellij.openapi.project.Project

internal object Curate {
    /** Replaces only the part of the document that changed, so the caret and folding elsewhere stay. */
    fun replace(document: Document, output: String) {
        val text = document.charsSequence
        var start = 0
        val max = minOf(text.length, output.length)
        while (start < max && text[start] == output[start]) start++
        var endOld = text.length
        var endNew = output.length
        while (endOld > start && endNew > start && text[endOld - 1] == output[endNew - 1]) {
            endOld--
            endNew--
        }
        document.replaceString(start, endOld, output.substring(start, endNew))
    }

    fun notify(project: Project?, content: String, type: NotificationType) {
        NotificationGroupManager.getInstance()
            .getNotificationGroup("Curator")
            .createNotification("Curator", content, type)
            .notify(project)
    }

    /** Warnings and errors Curator reported, one per line. */
    fun problems(result: CuratorRunner.Result): String? =
        result.findings
            .filter { it.severity == "warning" || it.severity == "error" }
            .joinToString("<br>") { "${it.code}: ${escape(it.message)}" }
            .ifEmpty { null }

    private fun escape(s: String) = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
}
