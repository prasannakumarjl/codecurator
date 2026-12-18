package dev.codecurator.jetbrains

import com.intellij.notification.NotificationType
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.command.CommandProcessor
import com.intellij.openapi.editor.Document
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.fileEditor.FileDocumentManagerListener
import com.intellij.openapi.project.ProjectLocator

/**
 * Curates a file as it is saved, when enabled in Settings | Tools | Curator (like "strip trailing spaces
 * on save": the change is applied to the document just before it is written, undo-transparent).
 */
class CuratorOnSave : FileDocumentManagerListener {
    private var running = false
    private var reported = false

    override fun beforeDocumentSaving(document: Document) {
        if (running || !CuratorSettings.get().runOnSave) return
        val file = FileDocumentManager.getInstance().getFile(document) ?: return
        if (!CuratorRunner.supports(file)) return
        val project = ProjectLocator.getInstance().guessProjectForFile(file)
        val text = document.text
        val result = try {
            CuratorRunner.run(text, file.path, project, timeoutMs = 3_000)
        } catch (err: CuratorException) {
            // Once per session: a missing binary should not nag on every save.
            if (!reported) {
                reported = true
                Curate.notify(project, err.message ?: "Curator failed", NotificationType.WARNING)
            }
            return
        }
        val output = result.output ?: return
        if (output == text) return
        running = true
        try {
            CommandProcessor.getInstance().runUndoTransparentAction {
                ApplicationManager.getApplication().runWriteAction { Curate.replace(document, output) }
            }
        } finally {
            running = false
        }
    }
}
