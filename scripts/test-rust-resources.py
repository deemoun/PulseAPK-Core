"""Compile an independent fixture with AAPT2, then verify the Rust rebuild."""
import difflib
import os
import re
from pathlib import Path
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def main():
    sdk = Path(os.environ.get("ANDROID_HOME") or os.environ["ANDROID_SDK_ROOT"])
    tools = sdk / "build-tools" / os.environ.get("PULSE_BUILD_TOOLS", "35.0.0")
    android = sdk / "platforms" / os.environ.get("PULSE_ANDROID_PLATFORM", "android-35") / "android.jar"
    aapt = tools / ("aapt2.exe" if os.name == "nt" else "aapt2")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        manifest = folder / "AndroidManifest.xml"
        manifest.write_text('''<manifest xmlns:android="http://schemas.android.com/apk/res/android"
          package="org.pulse.resources"><uses-sdk android:minSdkVersion="26" android:targetSdkVersion="35"/>
          <application android:hasCode="false" android:label="@string/title"/></manifest>''')
        files = {
            "values": """<resources>
              <string name="title">Shared</string><string name="copy">Shared</string>
              <string name="styled">Hello <b>bold</b> <i>world</i> 🎶</string>
              <string name="alias">@string/title</string>
              <bool name="active">true</bool><integer name="delta">-17</integer>
              <fraction name="scale">25%</fraction><dimen name="space">12.5dp</dimen>
              <color name="accent">#ffab3456</color>
              <attr name="itemColor" format="color"/>
              <attr name="caption" format="string"/>
              <attr name="mode"><enum name="compact" value="1"/><enum name="normal" value="2"/></attr>
              <attr name="features"><flag name="first" value="1"/><flag name="second" value="2"/></attr>
              <attr name="gap" format="dimension"/>
              <attr name="visible" format="boolean"/>
              <attr name="ratio" format="fraction"/>
              <attr name="highlight" format="reference"/>
              <attr name="tintChoice" format="reference"/>
              <style name="ThemeExample"><item name="itemColor">@color/accent</item></style>
              <plurals name="items"><item quantity="one">one</item><item quantity="other">many</item></plurals>
              <string-array name="words"><item>one</item><item>@string/title</item></string-array>
              <integer-array name="counts"><item>1</item><item>42</item></integer-array>
            </resources>""",
            "values-fr": '<resources><string name="title">Café</string></resources>',
            "values-night": '<resources><color name="accent">#111</color></resources>',
            "values-land-v28": '<resources><dimen name="space">8dp</dimen></resources>',
            "layout": '''<TextView xmlns:android="http://schemas.android.com/apk/res/android"
              android:layout_width="match_parent" android:layout_height="wrap_content"
              xmlns:ui="http://schemas.android.com/apk/res-auto"
              ui:itemColor="#ff001122" ui:caption="A &amp; B" ui:mode="compact"
              ui:features="first|second" ui:gap="16dp" ui:visible="true" ui:ratio="50%"
              ui:highlight="@android:color/white" ui:tintChoice="?android:attr/textColorPrimary"
              android:text="@string/title"/>''',
        }
        for directory, contents in files.items():
            sub = folder / "res" / directory
            sub.mkdir(parents=True)
            (sub / "sample.xml").write_text(contents, encoding="utf-8")
        archive = folder / "res.zip"
        subprocess.run([aapt, "compile", "--dir", folder / "res", "-o", archive], check=True)
        encodings = [("normal", []), ("sparse", ["--enable-sparse-encoding"])]
        help_text = subprocess.run([aapt, "link", "-h"], stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, check=False).stdout
        if b"--enable-compact-entries" in help_text:
            encodings.append(("compact", ["--enable-compact-entries"]))
        for encoding, flags in encodings:
            apk = folder / f"{encoding}.apk"
            out = folder / f"{encoding}-rebuilt.apk"
            subprocess.run([aapt, "link", "-I", android, "--manifest", manifest,
                            "-o", apk, *flags, archive], check=True)
            subprocess.run(["cargo", "test", "--locked", "-p", "pulse-platform",
                            "project::resource_fixture", "--", "--ignored"], cwd=ROOT, check=True,
                           env=dict(os.environ, PULSE_FRAMEWORK_APK=str(android), PULSE_RESOURCE_INPUT=str(apk), PULSE_RESOURCE_OUTPUT=str(out)))
            for args in [["resources"], ["badging"], ["xmltree", "--file", "res/layout/sample.xml"]]:
                def dump(path):
                    text = subprocess.check_output([aapt, "dump", *args, path]).decode()
                    if args[0] == "xmltree":
                        text = re.sub(r" \(line=\d+\)", "", text)
                    return text.splitlines()
                old, new = dump(apk), dump(out)
                if old != new:
                    raise AssertionError("\n".join(difflib.unified_diff(old, new)))
            with zipfile.ZipFile(out) as z:
                assert z.getinfo("resources.arsc").compress_type == zipfile.ZIP_STORED
            edited = out.with_suffix(".edited.apk")
            resources = subprocess.check_output([aapt, "dump", "resources", edited]).decode()
            for value in ("Shared", "Revised", "Bonjour", "Nuevo", "First", "Single", "Several",
                          "new_alias", "new_title", "20.000000dp", "#ff112233", "0.750000%", "[17, 23]", "() false", "() 99",
                          "style/ThemeChild", "#ff123456", "b:5,13", "i:10,13"):
                assert value in resources, (value, resources)
            assert "Café" not in resources
            labels = subprocess.check_output([aapt, "dump", "badging", edited]).decode()
            assert "application-label:'New title'" in labels and "application-label-es:'Nuevo'" in labels, labels
            layout = subprocess.check_output([aapt, "dump", "xmltree", "--file",
                                              "res/layout/sample.xml", edited]).decode()
            for key, value in [("badgeMode", "9"), ("badgeFlags", "0x00000005"), ("badgeColor", "@0x01")]:
                assert any(key in line and "=" + value in line for line in layout.splitlines()), layout
            print(encoding, "verified including XML additions and overrides", flush=True)


if __name__ == "__main__":
    main()
