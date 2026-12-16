// Inside android { ... } in the application module's build.gradle.kts
providers.gradleProperty("pulseDebugAssets").orNull?.let { folder ->
    project.layout.buildDirectory.set(project.file(folder).resolveSibling("build"))
    sourceSets.getByName("debug").assets.srcDir(folder)
}
