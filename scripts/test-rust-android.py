"""Build a code-free APK in a temporary folder, then exercise the Rust workflow."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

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
        # A standalone, deliberately misaligned stored library exercises page alignment.
        # Keep it out of the rebuild fixture. It contains test bytes only.
        old = folder / "legacy.apk"
        manifest.write_text(manifest.read_text().replace('minSdkVersion="24"', 'minSdkVersion="21"'))
        subprocess.run([aapt, "link", "-I", android, "--manifest", manifest,
                        "-o", old, archive], check=True)
        with zipfile.ZipFile(old, "a") as z:
            z.writestr("lib/arm64-v8a/libfixture.so", b"alignment test" * 512, zipfile.ZIP_STORED)
        signed = folder / "legacy-signed.apk"
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "pulse-platform", "native_fixture", "--", "--ignored"],
            cwd=ROOT, check=True,
            env=dict(os.environ, PULSE_TEST_APK=str(old), PULSE_TEST_SIGNED=str(signed))
        )
        subprocess.run([tools / ("zipalign.exe" if os.name == "nt" else "zipalign"),
                        "-c", "-P", "16", "4", signed], check=True)
        check = subprocess.run([tools / ("apksigner.bat" if os.name == "nt" else "apksigner"),
                                "verify", "--verbose", signed],check=True,text=True,capture_output=True)
        for scheme in ("v1", "v2", "v3"):
            assert any(f"using {scheme} scheme" in line and line.endswith("true")
                       for line in check.stdout.splitlines()), check.stdout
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
