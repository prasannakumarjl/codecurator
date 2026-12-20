package dev.codecurator.jetbrains

import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import com.intellij.testFramework.fixtures.TempDirTestFixture
import com.intellij.testFramework.fixtures.impl.TempDirTestFixtureImpl
import java.io.File

/** Runs the plugin in a headless IDE against the real `curator` binary. */
class CuratorPluginTest : BasePlatformTestCase() {
    // Files on disk: the plugin only curates files in the local file system.
    override fun createTempDirTestFixture(): TempDirTestFixture = TempDirTestFixtureImpl()

    private val input = """
        import {b} from './b';
        import {useState} from 'react';

        export function Counter() {
          const onClick = () => setCount(count + 1);
          const [count, setCount] = useState(0);
          return <button onClick={onClick}>{count}</button>;
        }
    """.trimIndent() + "\n"

    private val expected = """
        import {useState} from 'react';

        export function Counter() {
          const [count, setCount] = useState(0);

          const onClick = () => setCount(count + 1);

          return <button onClick={onClick}>{count}</button>;
        }
    """.trimIndent() + "\n"

    private val notes = mutableListOf<String>()

    override fun setUp() {
        super.setUp()
        project.messageBus.connect(testRootDisposable).subscribe(
            com.intellij.notification.Notifications.TOPIC,
            object : com.intellij.notification.Notifications {
                override fun notify(n: com.intellij.notification.Notification) {
                    notes += n.content
                }
            },
        )
        val bin = System.getProperty("curator.bin")
        assertTrue("build the curator binary first: $bin", File(bin).canExecute())
        CuratorSettings.get().apply {
            curatorPath = bin
            passes = "all"
            runOnSave = false
        }
    }

    fun testRunner() {
        myFixture.configureByText("Counter.tsx", input)
        val file = myFixture.file.virtualFile
        assertTrue("supports ${file.path}", CuratorRunner.supports(file))
        val result = CuratorRunner.run(input, file.path, project)
        assertEquals(expected, result.output)
    }

    fun testCurateFileAction() {
        myFixture.configureByText("Counter.tsx", input)
        assertTrue(myFixture.file.virtualFile.isInLocalFileSystem)
        myFixture.performEditorAction("Curator.CurateFile")
        assertEquals("notifications: $notes", expected, myFixture.editor.document.text)
    }

    fun testCurateOnSave() {
        CuratorSettings.get().runOnSave = true
        myFixture.configureByText("Counter.tsx", input)
        val document = myFixture.editor.document
        // An edit, so there is something to save.
        WriteCommandAction.runWriteCommandAction(project) {
            document.setText(input.replace("useState(0)", "useState(1)"))
        }
        FileDocumentManager.getInstance().saveDocument(document)
        val saved = expected.replace("useState(0)", "useState(1)")
        assertEquals("notifications: $notes", saved, document.text)
        assertEquals(saved, String(myFixture.file.virtualFile.contentsToByteArray()))
    }

    fun testUnsupportedFileIsLeftAlone() {
        myFixture.configureByText("notes.txt", input)
        myFixture.performEditorAction("Curator.CurateFile")
        assertEquals(input, myFixture.editor.document.text)
    }

    fun testFindsAGlobalInstallOutsideThePath() {
        // An nvm-style global install the IDE's PATH does not include.
        val home = java.nio.file.Files.createTempDirectory("home").toFile()
        val bin = File(home, ".nvm/versions/node/v22.18.0/bin").apply { mkdirs() }
        File(home, ".nvm/versions/node/v9.0.0/bin").mkdirs()
        val launcher = File(bin, "curator").apply { writeText("#!/bin/sh\n"); setExecutable(true) }
        val found = CuratorRunner.installed(home.path)
        // A real `curator` on the PATH wins; otherwise the nvm one is found.
        assertTrue("found $found", found == launcher.path || (found != null && File(found).canExecute()))
    }

    fun testOnboardingFindsAgentsAndShipsThePrompt() {
        val dir = java.nio.file.Files.createTempDirectory("agents").toFile()
        assertEquals(emptyList<String>(), CuratorOnboarding.agentsIn(dir.path))
        File(dir, "CLAUDE.md").writeText("# x\n")
        File(dir, ".cursor").mkdirs()
        assertEquals(listOf("Claude Code", "Cursor"), CuratorOnboarding.agentsIn(dir.path))
        assertEquals("Claude Code and Cursor", CuratorOnboarding.names(listOf("Claude Code", "Cursor")))
        assertTrue(CuratorOnboarding.setupPrompt.contains("curator init --ai"))
    }

    fun testSharesContextThroughTheCli() {
        val dir = java.nio.file.Files.createTempDirectory("share").toFile()
        File(dir, "CLAUDE.md").writeText("# Project\n")
        val out = CuratorRunner.cli(listOf("ai", "setup", "--yes"), dir.path, project)
        assertTrue(out, out.contains("added the curator MCP server to .mcp.json"))
        assertTrue(File(dir, "CLAUDE.md").readText().contains("curator:start"))
        val status = CuratorRunner.cli(listOf("ai", "status", "--json"), dir.path, project)
        assertTrue(status, status.contains("\"complete\": true"))
    }
}
