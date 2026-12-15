"""Build a code-free APK in a temporary folder, then exercise the Rust workflow."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def main():
    sdk = Path(os.environ.get("ANDROID_HOME") or os.environ["ANDROID_SDK_ROOT"])
    version = os.environ.get("PULSE_BUILD_TOOLS", "35.0.0")
    platform = os.environ.get("PULSE_ANDROID_PLATFORM", "android-35")
    tools = sdk / "build-tools" / version
    aapt = tools / ("aapt2.exe" if os.name == "nt" else "aapt2")
    android = sdk / "platforms" / platform / "android.jar"
    if not aapt.is_file() or not android.is_file():
        raise SystemExit(f"Install Android SDK {platform} and build-tools {version}")
    if not shutil.which("java"):
        raise SystemExit("Java is required")
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        apk = folder / "fixture.apk"
        values = folder / "res/values"
        values.mkdir(parents=True)
        (values / "strings.xml").write_text(
            '<resources><string name="title">Pulse fixture</string></resources>'
        )
        manifest = folder / "AndroidManifest.xml"
        manifest.write_text(
            '<manifest xmlns:android="http://schemas.android.com/apk/res/android" '
            'package="org.pulse.fixture"><uses-sdk android:minSdkVersion="24" '
            'android:targetSdkVersion="35"/><application android:hasCode="false" '
            'android:label="@string/title"/></manifest>'
        )
        archive = folder / "res.zip"
        subprocess.run([aapt, "compile", "--dir", values.parent, "-o", archive], check=True)
        subprocess.run([aapt, "link", "-I", android, "--manifest", manifest,
                        "-o", apk, archive], check=True)
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "pulse-platform", "fixture_package", "--", "--ignored"],
            cwd=ROOT, check=True,
            env=dict(os.environ, PULSE_TEST_APK=str(apk))
        )
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "pulse-workflows", "--test",
             "roundtrip", "--", "--ignored", "--exact", "roundtrip"],
            cwd=ROOT, check=True,
            env=dict(os.environ, PULSE_TEST_APK=str(apk), PULSE_TEST_FRESH_TOOLS="1")
        )


if __name__ == "__main__":
    main()
