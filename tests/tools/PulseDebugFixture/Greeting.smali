# PulseDebugFixture.MainActivity reads the title produced by its bundled script.
.method private pulseTitle()Ljava/lang/String;
    .locals 3
    new-instance v0, Ljava/io/File;
    invoke-virtual {p0}, Lorg/pulse/fixture/MainActivity;->getFilesDir()Ljava/io/File;
    move-result-object v1
    const-string v2, "pulse-title"
    invoke-direct {v0, v1, v2}, Ljava/io/File;-><init>(Ljava/io/File;Ljava/lang/String;)V
    invoke-virtual {v0}, Ljava/io/File;->toPath()Ljava/nio/file/Path;
    move-result-object v0
    invoke-static {v0}, Ljava/nio/file/Files;->readAllBytes(Ljava/nio/file/Path;)[B
    move-result-object v1
    new-instance v0, Ljava/lang/String;
    invoke-direct {v0, v1}, Ljava/lang/String;-><init>([B)V
    return-object v0
.end method
