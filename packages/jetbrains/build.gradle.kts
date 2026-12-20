// Curator for JetBrains IDEs (IntelliJ IDEA, WebStorm, Android Studio, …).
// Build: `gradle buildPlugin` (Gradle 8.13+, JDK 17) → build/distributions/curator-jetbrains-<version>.zip.
import org.jetbrains.intellij.platform.gradle.IntelliJPlatformType
import org.jetbrains.intellij.platform.gradle.TestFrameworkType

plugins {
    id("org.jetbrains.kotlin.jvm") version "2.1.20"
    id("org.jetbrains.intellij.platform") version "2.11.0"
}

group = "dev.codecurator"
version = "0.1.4"

repositories {
    mavenCentral()
    intellijPlatform {
        defaultRepositories()
    }
}

dependencies {
    intellijPlatform {
        // 2024.3 (build 243): the oldest platform supported; Android Studio Meerkat is on it too.
        intellijIdeaCommunity("2024.3.5")
        testFramework(TestFrameworkType.Platform)
    }
    testImplementation("junit:junit:4.13.2")
}

tasks.test {
    // The tests run the real binary: `cargo build --release` at the repository root first.
    systemProperty("curator.bin", rootDir.resolve("../../target/release/curator").absolutePath)
    systemProperty("curator.fixtures", rootDir.resolve("../../fixtures").absolutePath)
}

kotlin {
    jvmToolchain(17)
}

intellijPlatform {
    pluginConfiguration {
        ideaVersion {
            sinceBuild = "243"
            untilBuild = provider { null }
        }
    }
    buildSearchableOptions = false
    // `gradle publishPlugin` (the release workflow): a JetBrains Marketplace token in PUBLISH_TOKEN.
    publishing {
        token = providers.environmentVariable("PUBLISH_TOKEN")
    }
    // `gradle verifyPlugin`: the oldest supported IDE and the newest IntelliJ IDEA. More IDEs unpacked locally:
    // `-PverifyIdes=/path/to/android-studio,/path/to/other` (Android Studio cannot be downloaded by this
    // plugin version on macOS: it picks the .dmg; use the Linux .tar.gz, the verifier only reads jars).
    pluginVerification {
        ides {
            create(IntelliJPlatformType.IntellijIdeaCommunity, "2024.3.5")
            create(IntelliJPlatformType.IntellijIdeaUltimate, "2026.3.2")
            providers.gradleProperty("verifyIdes").orNull
                ?.split(",")
                ?.filter { it.isNotBlank() }
                ?.forEach { local(file(it.trim())) }
        }
    }
}

// The setup prompt for coding agents is the repository's docs/setup-prompt.md (one copy for the CLI,
// the editors and the docs).
tasks.processResources {
    from(rootDir.resolve("../../docs/setup-prompt.md")) { into("curator") }
}
