package dev.codecurator.jetbrains

import com.google.gson.JsonParser
import com.intellij.ide.BrowserUtil
import com.intellij.ide.util.PropertiesComponent
import com.intellij.notification.Notification
import com.intellij.notification.NotificationAction
import com.intellij.notification.NotificationGroupManager
import com.intellij.notification.NotificationType
import com.intellij.openapi.actionSystem.ActionUpdateThread
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.ide.CopyPasteManager
import com.intellij.openapi.options.ShowSettingsUtil
import com.intellij.openapi.progress.ProgressIndicator
import com.intellij.openapi.progress.Task
import com.intellij.openapi.project.Project
import com.intellij.openapi.startup.ProjectActivity
import java.awt.datatransfer.StringSelection
import java.io.File

/** What Curator shares with AI agents, and how a new user hears about it. */
object CuratorOnboarding {
    const val DOCS = "https://prasannakumarjl.github.io/codecurator/"

    /** Files that show an AI agent is set up in a project (the same list as `curator ai status`). */
    private val MARKERS = linkedMapOf(
        "Claude Code" to listOf("CLAUDE.md", ".claude", ".mcp.json"),
        "Cursor" to listOf(".cursor", ".cursorrules"),
        "GitHub Copilot" to listOf(".github/copilot-instructions.md", ".github/instructions", ".vscode/mcp.json"),
        "Windsurf" to listOf(".windsurfrules", ".windsurf"),
        "AGENTS.md agents" to listOf("AGENTS.md"),
    )

    fun agentsIn(dir: String): List<String> =
        MARKERS.filter { (_, files) -> files.any { File(dir, it).exists() } }.keys.toList()

    fun names(list: List<String>): String =
        if (list.size <= 1) list.joinToString("") else list.dropLast(1).joinToString(", ") + " and " + list.last()

    /** The prompt for any coding agent: install Curator, set it up, share its context (docs/setup-prompt.md). */
    val setupPrompt: String by lazy {
        CuratorOnboarding::class.java.getResource("/curator/setup-prompt.md")?.readText() ?: "npm i -D codecurator && npx curator init --ai"
    }

    fun copyPrompt(project: Project?) {
        CopyPasteManager.getInstance().setContents(StringSelection(setupPrompt))
        Curate.notify(
            project,
            "Setup prompt copied. Paste it into Claude Code, Cursor, Copilot or any coding agent: it installs Curator, writes the config and shares Curator's context with your agents.",
            NotificationType.INFORMATION,
        )
    }

    private fun group() = NotificationGroupManager.getInstance().getNotificationGroup("Curator")

    /** `curator ai setup --yes` in the background, then what it did. */
    fun share(project: Project) {
        val dir = project.basePath ?: return
        object : Task.Backgroundable(project, "Curator: sharing context with AI agents", false) {
            override fun run(indicator: ProgressIndicator) {
                try {
                    CuratorRunner.cli(listOf("ai", "setup", "--yes"), dir, project)
                    Curate.notify(
                        project,
                        "Your AI agents now start with the project's rules, codebase map (CODEMAP.md), folder summaries and the curator MCP server.",
                        NotificationType.INFORMATION,
                    )
                } catch (e: CuratorException) {
                    group().createNotification("Curator", e.message ?: "Could not share context", NotificationType.WARNING)
                        .addAction(NotificationAction.createSimpleExpiring("Copy setup prompt") { copyPrompt(project) })
                        .notify(project)
                }
            }
        }.queue()
    }

    /** Whether `curator ai status --json` says everything is shared (false when the CLI cannot be run). */
    private fun sharedAlready(project: Project, dir: String): Boolean = try {
        JsonParser.parseString(CuratorRunner.cli(listOf("ai", "status", "--json"), dir, project, 30_000))
            .asJsonObject.get("complete")?.asBoolean == true
    } catch (e: Exception) {
        false
    }

    /** First run after install: what Curator does and where to start. */
    fun welcome(project: Project) {
        val props = PropertiesComponent.getInstance()
        if (props.getBoolean("curator.welcomed")) return
        props.setValue("curator.welcomed", true)
        group().createNotification(
            "Curator is installed",
            "<b>Code | Curate File</b> organises a file into one standard layout and removes unused code safely " +
                "(or on save: Settings | Tools | Curator). Curator also keeps TODOs and history next to the code " +
                "and gives AI agents a map of your project.",
            NotificationType.INFORMATION,
        )
            .addAction(NotificationAction.createSimple("Share with AI agents") { share(project) })
            .addAction(NotificationAction.createSimple("Copy setup prompt") { copyPrompt(project) })
            .addAction(NotificationAction.createSimple("Settings") {
                ShowSettingsUtil.getInstance().showSettingsDialog(project, CuratorConfigurable::class.java)
            })
            .addAction(NotificationAction.createSimple("Docs") { BrowserUtil.browse(DOCS) })
            .notify(project)
    }

    /** A project with AI agents that do not have Curator's context yet: offer it, until told not to. */
    fun offer(project: Project) {
        val dir = project.basePath ?: return
        val props = PropertiesComponent.getInstance(project)
        if (props.getValue("curator.aiOffer") == "never") return
        val agents = agentsIn(dir)
        if (agents.isEmpty() || sharedAlready(project, dir)) return
        group().createNotification(
            "Share Curator's context with ${names(agents)}?",
            "Rules, codebase map, folder summaries, the curator MCP server and the after-edit hook, written into " +
                "the project so your agents have them from their first session.",
            NotificationType.INFORMATION,
        )
            .addAction(NotificationAction.createSimpleExpiring("Share") { share(project) })
            .addAction(object : NotificationAction("Don't ask for this project") {
                override fun actionPerformed(e: AnActionEvent, notification: Notification) {
                    props.setValue("curator.aiOffer", "never")
                    notification.expire()
                }
            })
            .notify(project)
    }
}

/** On project open: the welcome once, then the offer to share context with the project's agents. */
class CuratorStartup : ProjectActivity {
    override suspend fun execute(project: Project) {
        if (ApplicationManager.getApplication().isUnitTestMode) return
        CuratorOnboarding.welcome(project)
        ApplicationManager.getApplication().executeOnPooledThread { CuratorOnboarding.offer(project) }
    }
}

class ShareWithAgentsAction : AnAction() {
    override fun getActionUpdateThread() = ActionUpdateThread.BGT
    override fun update(e: AnActionEvent) {
        e.presentation.isEnabledAndVisible = e.project?.basePath != null
    }
    override fun actionPerformed(e: AnActionEvent) {
        e.project?.let { CuratorOnboarding.share(it) }
    }
}

class CopySetupPromptAction : AnAction() {
    override fun getActionUpdateThread() = ActionUpdateThread.BGT
    override fun actionPerformed(e: AnActionEvent) = CuratorOnboarding.copyPrompt(e.project)
}
