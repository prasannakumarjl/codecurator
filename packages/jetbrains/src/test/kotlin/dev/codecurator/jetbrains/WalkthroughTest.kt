package dev.codecurator.jetbrains

import com.intellij.notification.Notification
import com.intellij.notification.NotificationType
import com.intellij.notification.Notifications
import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.command.undo.UndoManager
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.fileEditor.ex.FileEditorManagerEx
import com.intellij.openapi.fileEditor.impl.text.TextEditorProvider
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import com.intellij.testFramework.fixtures.TempDirTestFixture
import com.intellij.testFramework.fixtures.impl.TempDirTestFixtureImpl
import java.io.File

/** What a person trying the plugin does, step by step, in a headless IDE with the real binary. */
class WalkthroughTest : BasePlatformTestCase() {
    override fun createTempDirTestFixture(): TempDirTestFixture = TempDirTestFixtureImpl()

    private val notes = mutableListOf<Notification>()
    private val fixtures = File(System.getProperty("curator.fixtures"))

    override fun setUp() {
        super.setUp()
        project.messageBus.connect(testRootDisposable).subscribe(
            Notifications.TOPIC,
            object : Notifications {
                override fun notify(n: Notification) {
                    notes += n
                }
            },
        )
        CuratorSettings.get().apply {
            curatorPath = System.getProperty("curator.bin")
            passes = "organise"
            runOnSave = false
        }
    }

    private fun curate() = myFixture.performEditorAction("Curator.CurateFile")

    private fun notesText() = notes.joinToString { "${it.type}: ${it.content}" }

    /** Each language's fixture, opened and curated with the action: the editor shows the expected output. */
    fun testEveryLanguageThroughTheAction() {
        val cases = listOf(
            "kitchen-sink" to "tsx",
            "angular-component" to "ts",
            "vue-script-setup" to "vue",
            "svelte-runes" to "svelte",
            "flutter-stateful" to "dart",
            "swiftui-view" to "swift",
            "compose-screen" to "kt",
            "kotlin-class" to "kt",
            "python-class" to "py",
            "java-class" to "java",
            "go-file" to "go",
        )
        for ((case, ext) in cases) {
            val dir = File(fixtures, "organise/out-of-order/$case")
            val input = File(dir, "input.$ext").readText()
            val expected = File(dir, "output.$ext").readText()
            myFixture.configureByText("Sample$case.$ext", input)
            curate()
            assertEquals("$case (${notesText()})", expected, myFixture.editor.document.text)
            // Running it again changes nothing and says so.
            notes.clear()
            curate()
            assertEquals(expected, myFixture.editor.document.text)
            assertTrue("$case: ${notesText()}", notes.any { it.content.contains("already curated") })
        }
    }

    fun testCleanAndOrganiseThenUndo() {
        CuratorSettings.get().passes = "all"
        val input = """
            import {b} from './b';
            import {useEffect, useState} from 'react';

            export function Counter() {
              const onClick = () => setCount(count + 1);
              useEffect(() => {}, []);
              const [count, setCount] = useState(0);
              return <button onClick={onClick}>{count}</button>;
            }
        """.trimIndent() + "\n"
        myFixture.configureByText("Counter.tsx", input)
        curate()
        val curated = myFixture.editor.document.text
        assertFalse("unused import removed: $curated", curated.contains("./b"))
        assertFalse("empty effect removed: $curated", curated.contains("useEffect(() => {}"))
        assertTrue(curated.indexOf("useState(0)") < curated.indexOf("const onClick"))
        // One Edit | Undo brings the file back.
        val editor = TextEditorProvider.getInstance().getTextEditor(myFixture.editor)
        val undo = UndoManager.getInstance(project)
        assertTrue(undo.isUndoAvailable(editor))
        undo.undo(editor)
        assertEquals(input, myFixture.editor.document.text)
    }

    fun testOnSaveOnlyWhenEnabled() {
        val dir = File(fixtures, "organise/out-of-order/python-class")
        val input = File(dir, "input.py").readText()
        val expected = File(dir, "output.py").readText()
        myFixture.configureByText("order.py", input)
        val document = myFixture.editor.document
        // A real edit each time (text equal to the file on disk counts as unmodified, and is not saved).
        fun editAndSave(tax: String) {
            WriteCommandAction.runWriteCommandAction(project) {
                document.setText(document.text.replace(Regex("TAX = [0-9.]+"), "TAX = $tax"))
            }
            FileDocumentManager.getInstance().saveDocument(document)
        }
        editAndSave("0.25")
        assertEquals("off by default", input.replace("TAX = 0.2", "TAX = 0.25"), document.text)
        CuratorSettings.get().runOnSave = true
        editAndSave("0.3")
        val saved = expected.replace("TAX = 0.2", "TAX = 0.3")
        assertEquals(notesText(), saved, document.text)
        assertEquals(saved, String(myFixture.file.virtualFile.contentsToByteArray()))
    }

    fun testMissingBinary() {
        CuratorSettings.get().curatorPath = "/nonexistent/curator"
        myFixture.configureByText("Counter.tsx", "export const a = 1;\n")
        curate()
        assertEquals("export const a = 1;\n", myFixture.editor.document.text)
        val error = notes.single()
        assertEquals(NotificationType.ERROR, error.type)
        assertTrue(error.content, error.content.contains("could not find or run") && error.content.contains("Settings | Tools | Curator"))
        // On save: one warning for the session, not one per save.
        notes.clear()
        CuratorSettings.get().runOnSave = true
        val document = myFixture.editor.document
        repeat(3) {
            WriteCommandAction.runWriteCommandAction(project) { document.insertString(0, " ") }
            FileDocumentManager.getInstance().saveDocument(document)
        }
        assertTrue(notesText(), notes.size <= 1)
    }

    fun testSettingsPage() {
        val page = CuratorConfigurable()
        try {
            assertNotNull(page.createComponent())
            page.reset()
            assertFalse(page.isModified)
            page.apply()
            assertEquals("organise", CuratorSettings.get().passes)
            assertEquals(System.getProperty("curator.bin"), CuratorSettings.get().curatorPath)
        } finally {
            page.disposeUIResources()
        }
    }

    fun testActionHiddenForOtherFiles() {
        myFixture.configureByText("notes.md", "# notes\n")
        val presentation = myFixture.testAction(
            com.intellij.openapi.actionSystem.ActionManager.getInstance().getAction("Curator.CurateFile"),
        )
        assertFalse(presentation.isEnabledAndVisible)
        assertTrue(FileEditorManagerEx.getInstanceEx(project).openFiles.isNotEmpty())
    }
}
