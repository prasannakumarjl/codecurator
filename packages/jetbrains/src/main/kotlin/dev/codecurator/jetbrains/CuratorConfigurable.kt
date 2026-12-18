package dev.codecurator.jetbrains

import com.intellij.openapi.fileChooser.FileChooserDescriptorFactory
import com.intellij.openapi.options.BoundConfigurable
import com.intellij.openapi.ui.DialogPanel
import com.intellij.ui.dsl.builder.bindItem
import com.intellij.ui.dsl.builder.bindSelected
import com.intellij.ui.dsl.builder.bindText
import com.intellij.ui.dsl.builder.panel

/** Settings | Tools | Curator. */
class CuratorConfigurable : BoundConfigurable("Curator") {
    override fun createPanel(): DialogPanel {
        val options = CuratorSettings.get()
        return panel {
            row("Curator binary:") {
                textFieldWithBrowseButton(
                    FileChooserDescriptorFactory.createSingleFileNoJarsDescriptor().withTitle("Curator Binary"),
                    null,
                ).bindText(options::curatorPath)
                    .comment("Empty: the project's node_modules/.bin/curator, else curator on the PATH.")
            }
            row("Passes:") {
                comboBox(listOf("all", "organise", "clean"))
                    .bindItem({ options.passes }, { options.passes = it ?: "all" })
            }
            row {
                checkBox("Curate on save").bindSelected(options::runOnSave)
            }
        }
    }
}
