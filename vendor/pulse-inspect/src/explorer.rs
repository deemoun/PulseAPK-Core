//! Framework-specific inventories, kept separate from runtime detection.
use crate::{
    Category, Confidence, Detection, Entry, Error, Progress, Technology as T, VersionInfo, version,
};
use apkscope::{Apk, Dex, Limits};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Grouped paths relative to the APK root.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Explorer {
    /// Flutter assets including fonts and package assets.
    pub flutter_assets: Vec<String>,
    /// Font files in the Flutter asset tree.
    pub fonts: Vec<String>,
    /// Packages visible through namespaced assets only.
    pub packages: BTreeSet<String>,
    /// Snapshot or kernel paths and their declared sizes in bytes.
    pub dart_payloads: BTreeMap<String, u64>,
    /// Observable Unity scripting backend(s).
    pub unity_backends: BTreeSet<String>,
    /// Loose managed DLLs.
    pub assemblies: Vec<String>,
    /// Player metadata including IL2CPP metadata.
    pub unity_metadata: Vec<String>,
    /// Other Unity player data.
    pub unity_resources: Vec<String>,
    /// Bundle path to detected format or unknown.
    pub bundles: BTreeMap<String, String>,
    /// UTF-8 prefixes of recognized JS bundles, 4096 bytes each by default.
    pub js_previews: BTreeMap<String, String>,
    /// SDK to representative archive path per signal.
    pub sdks: BTreeMap<String, BTreeSet<String>>,
    /// Optional probes that could not run.
    pub incomplete: Vec<String>,
}

const SDK: &[(&str, &str)] = &[
    ("Firebase", "Lcom/google/firebase/"),
    ("Sentry", "Lio/sentry/"),
    ("Adjust", "Lcom/adjust/sdk/"),
    ("AppsFlyer", "Lcom/appsflyer/"),
    ("AdMob", "Lcom/google/android/gms/ads/"),
    ("Facebook SDK", "Lcom/facebook/appevents/"),
    ("Amplitude", "Lcom/amplitude/"),
    ("Mixpanel", "Lcom/mixpanel/android/"),
    ("OneSignal", "Lcom/onesignal/"),
    ("Google Maps", "Lcom/google/android/gms/maps/"),
    ("Crashlytics", "Lcom/google/firebase/crashlytics/"),
    ("ML Kit", "Lcom/google/mlkit/"),
];

fn signal(hits: &mut Vec<Detection>, technology: T, reason: &str, path: &str) {
    if let Some(d) = hits.iter_mut().find(|d| d.technology == technology) {
        if !d.signals.iter().any(|s| s == reason) {
            d.signals.push(reason.into());
            d.evidence.push(path.into());
            d.confidence = Confidence::Likely;
        }
    } else {
        hits.push(Detection {
            technology,
            confidence: Confidence::Possible,
            signals: vec![reason.into()],
            evidence: vec![path.into()],
        });
    }
}

impl Explorer {
    fn sdk(&mut self, name: &str, path: &str) {
        self.sdks
            .entry(name.into())
            .or_default()
            .insert(path.into());
    }
    fn paths(&mut self, e: &Entry, flutter: bool) {
        let p = e.path.as_str();
        if let Some(rel) = p.strip_prefix("assets/flutter_assets/") {
            self.flutter_assets.push(p.into());
            if rel.rsplit_once('.').is_some_and(|(_, x)| {
                matches!(
                    x.to_ascii_lowercase().as_str(),
                    "ttf" | "otf" | "woff" | "woff2"
                )
            }) {
                self.fonts.push(p.into());
            }
            if let Some((pkg, _)) = rel
                .strip_prefix("packages/")
                .and_then(|s| s.split_once('/'))
            {
                self.packages.insert(pkg.into());
            }
            if matches!(
                rel,
                "kernel_blob.bin"
                    | "isolate_snapshot_data"
                    | "vm_snapshot_data"
                    | "isolate_snapshot_instr"
                    | "vm_snapshot_instr"
            ) {
                self.dart_payloads.insert(p.into(), e.unpacked);
            }
        }
        if flutter && crate::library(p).is_some_and(|(_, n)| n == "libapp.so") {
            self.dart_payloads.insert(p.into(), e.unpacked);
        }
        if let Some(rel) = p.strip_prefix("assets/bin/Data/") {
            if rel.ends_with(".dll") {
                self.assemblies.push(p.into());
            } else if rel.starts_with("Managed/Metadata/")
                || matches!(
                    rel,
                    "globalgamemanagers"
                        | "boot.config"
                        | "ScriptingAssemblies.json"
                        | "RuntimeInitializeOnLoads.json"
                )
            {
                self.unity_metadata.push(p.into());
            } else {
                self.unity_resources.push(p.into());
            }
        }
        if e.unpacked == 0 {
            return;
        }
        let sdk = match p {
            s if !s.contains('/') && s.starts_with("firebase-") && s.ends_with(".properties") => {
                "Firebase"
            }
            "sentry-debug-meta.properties" | "sentry.properties" => "Sentry",
            "play-services-ads.properties" | "play-services-ads-lite.properties" => "AdMob",
            "play-services-maps.properties" => "Google Maps",
            "adjust_config.properties" => "Adjust",
            _ => return,
        };
        self.sdk(sdk, p)
    }
}

pub(crate) fn scan(
    apk: &Apk<'_>,
    limits: Limits,
    entries: &[Entry],
    hits: &mut Vec<Detection>,
    versions: &mut Vec<VersionInfo>,
    js_preview_bytes: usize,
    progress: &mut impl FnMut(Progress) -> bool,
) -> Result<Explorer, Error> {
    let mut x = Explorer::default();
    let has = |t| hits.iter().any(|d| d.technology == t);
    if has(T::Unity) {
        if has(T::Il2Cpp) {
            x.unity_backends.insert("IL2CPP".into());
        }
        if has(T::Mono) {
            x.unity_backends.insert("Mono".into());
        }
    }
    let flutter = has(T::Flutter);
    let mut buf = Vec::new();
    let mut dex_budget = 96u64 << 20;
    let mut bundle_budget = 64u64 << 20;
    let mut dex_count = 0;
    let mut bundles = 0;
    for (i, e) in entries.iter().enumerate() {
        let path = e.path.as_str();
        let dex = e.category == Category::Dex;
        let html = matches!(path, "assets/www/index.html" | "assets/public/index.html");
        let bundle = path.starts_with("assets/")
            && (path.ends_with(".bundle") || path.ends_with(".hbc") || path.ends_with(".jsbundle"));
        if (i % 512 == 0 || dex || bundle) && !progress(Progress::Frameworks(i, entries.len())) {
            return Err(Error::Cancelled);
        }
        x.paths(e, flutter);
        if path == "assemblies/assemblies.manifest" {
            let Some(data) = version::payload(apk, path, limits, 2 << 20, &mut buf) else {
                x.incomplete.push(path.into());
                continue;
            };
            let Ok(text) = std::str::from_utf8(&data) else {
                x.incomplete.push(path.into());
                continue;
            };
            for line in text.lines() {
                match line.split_ascii_whitespace().next_back() {
                    Some("Microsoft.Maui") => signal(hits, T::Maui, "MAUI runtime", path),
                    Some("Microsoft.Maui.Controls") => signal(hits, T::Maui, "MAUI controls", path),
                    Some("Xamarin.Forms.Core") => signal(hits, T::Xamarin, "Forms", path),
                    Some("Xamarin.Essentials") => signal(hits, T::Xamarin, "Essentials", path),
                    _ => {}
                }
            }
            continue;
        }
        if !dex && !bundle && !html {
            continue;
        }
        let cost = e.packed.max(e.unpacked);
        let allowed = if dex {
            dex_count += 1;
            dex_count <= 16 && cost <= 32 << 20 && cost <= dex_budget
        } else if html {
            cost <= 1 << 20
        } else {
            bundles += 1;
            bundles <= 32 && cost <= 48 << 20 && cost <= bundle_budget
        };
        if bundle {
            x.bundles.insert(path.into(), "Unknown".into());
        }
        if !allowed {
            x.incomplete.push(path.into());
            continue;
        }
        if dex {
            dex_budget -= cost;
        } else if bundle {
            bundle_budget -= cost;
        }
        let Some(data) = version::payload(apk, path, limits, cost, &mut buf) else {
            x.incomplete.push(path.into());
            continue;
        };
        let contains = |pat: &[u8]| memchr::memmem::find(&data, pat).is_some();
        if html {
            if contains(b"<ion-app") || contains(b"<ion-router-outlet") {
                signal(hits, T::Ionic, "web components", path);
            }
        } else if bundle {
            let format = if let Some(version) = version::hermes(&data) {
                versions.push(VersionInfo {
                    component: "Hermes bytecode".into(),
                    version,
                    source: path.into(),
                });
                signal(hits, T::Hermes, "bytecode", path);
                "Hermes"
            } else if data.starts_with(&[0xe5, 0xd1, 0x0b, 0xfb]) && data.len() >= 12 {
                "Metro RAM"
            } else if std::str::from_utf8(&data).is_ok() && !data.contains(&0) && !data.is_empty() {
                if contains(b"__d(") && (contains(b"__r(") || contains(b"metroRequire")) {
                    "Metro JavaScript"
                } else if path.ends_with(".jsbundle") || path.ends_with("index.android.bundle") {
                    "JavaScript text"
                } else {
                    "Unknown"
                }
            } else {
                "Unknown"
            };
            if js_preview_bytes > 0
                && format.contains("JavaScript")
                && let Ok(js) = std::str::from_utf8(&data)
            {
                let mut end = js.len().min(js_preview_bytes);
                while !js.is_char_boundary(end) {
                    end -= 1;
                }
                x.js_previews.insert(path.into(), js[..end].into());
            }
            if format.starts_with("Metro") {
                signal(hits, T::ReactNative, "Metro", path);
            }
            x.bundles.insert(path.into(), format.into());
        } else {
            let Ok((dex, _)) = Dex::parse_with(&data, &limits.with_string_bytes(4096)) else {
                x.incomplete.push(path.into());
                continue;
            };
            if !versions.iter().any(|v| v.component == "React Native")
                && let Some(version) = crate::react::from_dex(&data, &dex)
            {
                signal(hits, T::ReactNative, "version map", path);
                versions.push(VersionInfo {
                    component: "React Native".into(),
                    version,
                    source: path.into(),
                });
            }
            for (j, class) in dex.classes().enumerate() {
                if j % 2048 == 0 && !progress(Progress::Frameworks(i, entries.len())) {
                    return Err(Error::Cancelled);
                }
                let Ok(desc) = class.descriptor() else {
                    continue;
                };
                let raw = desc.raw();
                for &(name, prefix) in SDK {
                    if raw.starts_with(prefix.as_bytes()) {
                        x.sdk(name, path);
                    }
                }
            }
        }
    }
    hits.sort_by_key(|d| d.technology);
    Ok(x)
}
