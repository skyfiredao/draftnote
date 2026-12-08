#!/usr/bin/env python3
from pathlib import Path
import shutil


root = Path(__file__).resolve().parents[1] / "rust-tauri" / "src-tauri"
source = root / "android" / "StoragePlugin.kt"
android = root / "gen" / "android" / "app" / "src" / "main"
manifest = android / "AndroidManifest.xml"
target = android / "java" / "com" / "draftnote" / "desktop" / "StoragePlugin.kt"

text = manifest.read_text()
permission = '<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE" />'
if permission not in text:
    marker = '<uses-permission android:name="android.permission.INTERNET" />'
    if text.count(marker) != 1:
        raise ValueError("Unexpected Android manifest: INTERNET permission missing")
    manifest.write_text(text.replace(marker, marker + "\n    " + permission))

target.parent.mkdir(parents=True, exist_ok=True)
shutil.copyfile(source, target)

gradle = root / "gen" / "android" / "app" / "build.gradle.kts"
text = gradle.read_text()
marker = '        getByName("release") {'
signing = '            signingConfig = signingConfigs.getByName("debug")'
if signing not in text:
    if text.count(marker) != 1:
        raise ValueError("Unexpected Android Gradle config: release build type missing")
    gradle.write_text(text.replace(marker, marker + "\n" + signing))

text = gradle.read_text()
verifier = '''
val rustlsPlatformVerifierVersion = providers.fileContents(
    layout.projectDirectory.file("../../../Cargo.lock")
).asText.map { lock ->
    Regex("""(?m)^name = "rustls-platform-verifier-android"\\r?\\nversion = "([^"]+)"""")
        .find(lock)?.groupValues?.get(1)
        ?: error("rustls-platform-verifier-android not found in Cargo.lock")
}

repositories {
    maven {
        url = uri("https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven/")
    }
}

dependencies {
    implementation("org.rustls:rustls-platform-verifier:${rustlsPlatformVerifierVersion.get()}")
}

android.buildTypes.getByName("release") {
    proguardFiles("rustls-platform-verifier.pro")
}
'''
if "val rustlsPlatformVerifierVersion =" not in text:
    gradle.write_text(text + "\n" + verifier)

(gradle.parent / "rustls-platform-verifier.pro").write_text(
    "-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }\n"
)
