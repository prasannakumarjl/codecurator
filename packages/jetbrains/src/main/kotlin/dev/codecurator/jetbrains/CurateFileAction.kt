package dev.codecurator.jetbrains

import com.intellij.notification.NotificationType
import com.intellij.openapi.actionSystem.ActionUpdateThread
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.progress.ProgressManager
import com.intellij.openapi.util.ThrowableComputable

/** Code | Curate File: runs Curator on the open file and applies the result (one undo step). */
class CurateFileAction : AnAction() {
    override fun getActionUpdateThread() = ActionUpdateThread.BGT

    /** The file of the event, or of its editor when the context has no file. */
    private fun fileOf(e: AnActionEvent) =
        e.getData(CommonDataKeys.VIRTUAL_FILE) ?: e.getData(CommonDataKeys.EDITOR)?.virtualFile

    override fun update(e: AnActionEvent) {
        val file = fileOf(e)
        e.presentation.isEnabledAndVisible = e.project != null && file != null && CuratorRunner.supports(file)
    }

    override fun actionPerformed(e: AnActionEvent) {
        val project = e.project ?: return
        val file = fileOf(e) ?: return
        val document = e.getData(CommonDataKeys.EDITOR)?.document
            ?: FileDocumentManager.getInstance().getDocument(file)
            ?: return
        val text = document.text
        val result = try {
            ProgressManager.getInstance().runProcessWithProgressSynchronously(
                ThrowableComputable<CuratorRunner.Result, CuratorException> {
                    CuratorRunner.run(text, file.path, project)
                },
                "Curating ${file.name}",
                false,
                project,
            )
        } catch (err: CuratorException) {
            Curate.notify(project, err.message ?: "Curator failed", NotificationType.ERROR)
            return
        }
        val output = result.output
        if (output != null && output != text && document.text == text) {
            WriteCommandAction.runWriteCommandAction(project, "Curate File", null, { Curate.replace(document, output) })
        }
        Curate.problems(result)?.let { Curate.notify(project, it, NotificationType.WARNING) }
        if (output == null && Curate.problems(result) == null) {
            Curate.notify(project, "${file.name} is already curated", NotificationType.INFORMATION)
        }
    }
}
