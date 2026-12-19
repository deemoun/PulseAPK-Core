use crate::{Entry, library};
use serde::Serialize;
use std::{collections::BTreeMap, fmt};

/// A framework, runtime or web content family. Multiple hints may coexist.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Technology {
    /// Kotlin standard library or module metadata, including dependencies.
    Kotlin,
    /// Jetpack Compose runtime or UI version files.
    Compose,
    /// Flutter engine or Flutter asset tree.
    Flutter,
    /// React Native runtime or conventional Android bundle.
    ReactNative,
    /// Hermes JavaScript runtime.
    Hermes,
    /// Unity runtime or player data.
    Unity,
    /// IL2CPP runtime or metadata.
    Il2Cpp,
    /// Mono runtime, shared by several ecosystems.
    Mono,
    /// Android .NET runtime or assembly store.
    DotNet,
    /// Xamarin.Android binding.
    Xamarin,
    /// .NET MAUI assemblies.
    Maui,
    /// Apache Cordova web bridge.
    Cordova,
    /// Capacitor configuration.
    Capacitor,
    /// Godot engine or project.
    Godot,
    /// Packaged web entry point.
    Web,
    /// Multiplatform metadata, possibly from a dependency.
    KotlinMultiplatform,
    /// Ionic web components.
    Ionic,
    /// Epic Unreal Engine.
    Unreal,
    /// Cocos2d-x engine.
    Cocos2dX,
    /// Qt for Android.
    Qt,
    /// NativeScript runtime.
    NativeScript,
    /// Embedded Python.
    Python,
    /// Chaquopy Python integration.
    Chaquopy,
}
impl fmt::Display for Technology {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Technology::*;
        f.write_str(match self {
            Flutter => "Flutter",
            ReactNative => "React Native",
            Hermes => "Hermes",
            Unity => "Unity",
            Il2Cpp => "IL2CPP",
            Mono => "Mono",
            DotNet => ".NET for Android",
            Xamarin => "Xamarin.Android",
            Maui => ".NET MAUI",
            Cordova => "Cordova",
            Capacitor => "Capacitor",
            Godot => "Godot",
            KotlinMultiplatform => "Kotlin Multiplatform",
            Ionic => "Ionic",
            Unreal => "Unreal Engine",
            Cocos2dX => "Cocos2d-x",
            Qt => "Qt",
            NativeScript => "NativeScript",
            Python => "Python",
            Chaquopy => "Chaquopy",
            Web => "Web assets",
            Kotlin => "Kotlin metadata",
            Compose => "Jetpack Compose",
        })
    }
}
/// Strength of independent path hints, not a statistical probability.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    /// A single distinctive marker.
    Possible,
    /// At least two different marker families.
    Likely,
}
/// One technology and a representative file for each independent signal.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Detection {
    /// Technology suggested by the inventory.
    pub technology: Technology,
    /// Strength of the evidence.
    pub confidence: Confidence,
    /// Concrete archive paths, one per signal.
    pub signals: Vec<String>,
    /// Paths aligned with signals.
    pub evidence: Vec<String>,
}

/// Same engine in four ABI folders still counts as one marker.
/// The second map also keeps reports independent of ZIP entry order.
pub(super) fn detect(entries: &[Entry]) -> Vec<Detection> {
    use Technology::*;
    let mut hits = BTreeMap::<Technology, BTreeMap<&str, &str>>::new();
    for e in entries.iter().filter(|e| e.unpacked > 0) {
        let path = e.path.as_str();
        let mut add = |tech, key: &'static str| {
            hits.entry(tech).or_default().entry(key).or_insert(path);
        };
        if let Some((_, name)) = library(path) {
            match name {
                "libUE4.so" | "libUnreal.so" => add(Unreal, "engine"),
                "libcocos2dcpp.so" | "libcocos2djs.so" | "libcocos2d.so" => add(Cocos2dX, "engine"),
                "libNativeScript.so" | "libnativescript.so" => add(NativeScript, "runtime"),
                "libchaquopy_java.so" | "libchaquopy_common.so" => {
                    add(Chaquopy, "bridge");
                    add(Python, "bridge");
                }
                s if s.starts_with("libpython3.") => add(Python, "runtime"),
                s if ["libQt5Core", "libQt6Core", "libQt5Gui", "libQt6Gui"]
                    .iter()
                    .any(|p| {
                        s.strip_prefix(p)
                            .is_some_and(|tail| tail == ".so" || tail.starts_with('_'))
                    }) =>
                {
                    add(Qt, if s.contains("Core") { "core" } else { "gui" })
                }
                s if s.contains("Microsoft.Maui.") && s.starts_with("lib_") => {
                    add(Maui, "assembly");
                    add(DotNet, "maui");
                }
                "libflutter.so" => add(Flutter, "engine"),
                "libreactnative.so" | "libreactnativejni.so" => add(ReactNative, "runtime"),
                "libhermes.so" => add(Hermes, "runtime"),
                "libhermes_executor.so" => add(Hermes, "executor"),
                "libunity.so" => add(Unity, "player"),
                "libil2cpp.so" => add(Il2Cpp, "runtime"),
                "libmono.so" | "libmonobdwgc-2.0.so" | "libmonosgen-2.0.so" => add(Mono, "runtime"),
                "libmonodroid.so" | "libxamarin-app.so" => add(DotNet, "runtime"),
                "libgodot_android.so" | "libgodot.so" => add(Godot, "engine"),
                s if s.starts_with("libassembly-store-") => add(DotNet, "store"),
                _ => {}
            }
        }
        match path {
            "META-INF/kotlin-project-structure-metadata.json"
            | "kotlin-project-structure-metadata.json" => {
                add(KotlinMultiplatform, "project metadata")
            }
            s if s.starts_with("META-INF/") && s.ends_with(".kotlin_metadata") => {
                add(KotlinMultiplatform, "common metadata")
            }
            "assets/www/lib/ionic/js/ionic.bundle.js"
            | "assets/www/ionic.js"
            | "assets/public/ionic.js" => add(Ionic, "script"),
            s if (s.starts_with("assets/www/") || s.starts_with("assets/public/"))
                && s.contains("/ionic/")
                && s.ends_with(".css") =>
            {
                add(Ionic, "stylesheet")
            }
            "assets/app/tns_modules/tns-core-modules/package.json"
            | "assets/app/tns_modules/@nativescript/core/package.json"
            | "assets/metadata/treeNodeStream.dat" => add(NativeScript, "metadata"),
            "assets/main.obb.png" | "assets/UE4CommandLine.txt" | "assets/UECommandLine.txt" => {
                add(Unreal, "player data")
            }
            "assets/src/cocos2d-jsb.js" | "assets/cocos2d-js-min.js" => add(Cocos2dX, "script"),
            s if s.starts_with("assets/chaquopy/") => {
                add(Chaquopy, "assets");
                add(Python, "assets");
            }
            s if s.starts_with("assets/python/") && s.ends_with(".py") => add(Python, "scripts"),
            s if s.starts_with("assets/--Added-by-androiddeployqt--/") => add(Qt, "deployment"),
            s if s.starts_with("assemblies/") && s.ends_with("/Microsoft.Maui.dll") => {
                add(Maui, "assembly");
                add(DotNet, "maui");
            }
            "assemblies/Xamarin.Forms.Core.dll" => {
                add(Xamarin, "forms");
                add(DotNet, "forms");
            }
            COMPOSE_RUNTIME => add(Compose, "runtime"),
            COMPOSE_UI => add(Compose, "ui"),
            "kotlin/kotlin.kotlin_builtins" => add(Kotlin, "builtins"),
            s if s.starts_with("META-INF/") && s.ends_with(".kotlin_module") => {
                add(Kotlin, "module")
            }
            "assets/index.android.bundle" => add(ReactNative, "bundle"),
            "assets/bin/Data/globalgamemanagers" | "assets/bin/Data/data.unity3d" => {
                add(Unity, "data")
            }
            "assets/bin/Data/Managed/Metadata/global-metadata.dat" => {
                add(Il2Cpp, "metadata");
                add(Unity, "data");
            }
            "assets/bin/Data/Managed/mscorlib.dll" => {
                add(Mono, "assembly");
                add(Unity, "data");
            }
            "assemblies/assemblies.blob" | "assemblies/assemblies.manifest" => add(DotNet, "store"),
            "assemblies/Mono.Android.dll" => {
                add(DotNet, "binding");
                add(Xamarin, "binding");
            }
            "assemblies/Microsoft.Maui.dll" | "assemblies/Microsoft.Maui.Controls.dll" => {
                add(DotNet, "maui");
                add(Maui, "assembly");
            }
            "assets/www/cordova.js" => add(Cordova, "bridge"),
            "assets/www/cordova_plugins.js" => add(Cordova, "plugins"),
            "assets/capacitor.config.json" => add(Capacitor, "configuration"),
            "assets/capacitor.plugins.json" => add(Capacitor, "plugins"),
            "assets/project.binary" | "assets/project.godot" => add(Godot, "project"),
            "assets/www/index.html" | "assets/public/index.html" | "assets/index.html" => {
                add(Web, "index")
            }
            s if s.starts_with("assets/flutter_assets/") => add(Flutter, "assets"),
            _ => {}
        }
    }
    hits.into_iter()
        .map(|(technology, markers)| Detection {
            technology,
            confidence: if markers.len() > 1 {
                Confidence::Likely
            } else {
                Confidence::Possible
            },
            signals: markers.keys().map(|s| s.to_string()).collect(),
            evidence: markers.into_values().map(str::to_owned).collect(),
        })
        .collect()
}

const COMPOSE_RUNTIME: &str = "META-INF/androidx.compose.runtime_runtime.version";
const COMPOSE_UI: &str = "META-INF/androidx.compose.ui_ui.version";
