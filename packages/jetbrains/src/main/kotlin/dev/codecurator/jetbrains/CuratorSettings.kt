package dev.codecurator.jetbrains

import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.components.PersistentStateComponent
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.State
import com.intellij.openapi.components.Storage

/** IDE-wide settings: where the binary is, whether to run on save, which passes. */
@Service(Service.Level.APP)
@State(name = "CuratorSettings", storages = [Storage("curator.xml")])
class CuratorSettings : PersistentStateComponent<CuratorSettings.Options> {
    class Options {
        /** Empty: the project's `node_modules/.bin/curator`, else `curator` on the PATH. */
        var curatorPath: String = ""
        var runOnSave: Boolean = false
        /** `all` (clean + organise), `organise` or `clean`. */
        var passes: String = "all"
    }

    private var options = Options()

    override fun getState(): Options = options

    override fun loadState(state: Options) {
        options = state
    }

    companion object {
        fun get(): Options = ApplicationManager.getApplication().getService(CuratorSettings::class.java).state
    }
}
