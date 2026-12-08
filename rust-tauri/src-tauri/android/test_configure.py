import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


PROJECT = Path(__file__).resolve().parents[3]
SCRIPT = PROJECT / "scripts" / "configure-android.py"
SOURCE = Path(__file__).with_name("StoragePlugin.kt")


class ConfigureAndroidTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.project = Path(self.temp.name)
        self.root = self.project / "rust-tauri" / "src-tauri"
        self.app = self.root / "gen" / "android" / "app"
        self.main = self.app / "src" / "main"
        self.main.mkdir(parents=True)
        (self.project / "scripts").mkdir()
        shutil.copyfile(SCRIPT, self.project / "scripts" / SCRIPT.name)
        (self.root / "android").mkdir()
        shutil.copyfile(SOURCE, self.root / "android" / SOURCE.name)
        (self.root / "Cargo.lock").write_text(
            'version = 4\n\n[[package]]\nname = "rustls-platform-verifier-android"\nversion = "0.2.0"\n'
        )
        self.manifest = self.main / "AndroidManifest.xml"
        self.manifest.write_text(
            '<manifest xmlns:android="http://schemas.android.com/apk/res/android">\n'
            '    <uses-permission android:name="android.permission.INTERNET" />\n'
            '    <application android:usesCleartextTraffic="${usesCleartextTraffic}" />\n'
            '</manifest>\n'
        )
        self.gradle = self.app / "build.gradle.kts"
        self.gradle.write_text(
            'plugins { id("com.android.application") }\n'
            'android {\n    buildTypes {\n        getByName("release") {\n'
            '            proguardFiles("proguard-rules.pro")\n        }\n    }\n}\n'
            'dependencies { implementation("androidx.webkit:webkit:1.14.0") }\n'
        )

    def run_script(self):
        return subprocess.run(
            ["python3", str(self.project / "scripts" / SCRIPT.name)],
            text=True,
            capture_output=True,
        )

    def test_cli_integrates_verifier_and_is_idempotent(self):
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        gradle = self.gradle.read_text()
        self.assertIn('org.rustls:rustls-platform-verifier:', gradle)
        self.assertIn('rustls-platform-verifier-android', gradle)
        self.assertIn('../../../Cargo.lock', gradle)
        self.assertIn('providers.fileContents', gradle)
        self.assertIn('maven-archive/android-release-support/maven/', gradle)
        self.assertIn('signingConfig = signingConfigs.getByName("debug")', gradle)
        self.assertIn('android.permission.MANAGE_EXTERNAL_STORAGE', self.manifest.read_text())
        plugin = self.main / "java" / "com" / "draftnote" / "desktop" / "StoragePlugin.kt"
        self.assertEqual(plugin.read_bytes(), SOURCE.read_bytes())
        self.assertIn('initializeTls(activity.applicationContext)', plugin.read_text())
        proguard = self.app / "rustls-platform-verifier.pro"
        self.assertIn('org.rustls.platformverifier.**', proguard.read_text())
        self.assertIn('proguardFiles("rustls-platform-verifier.pro")', gradle)
        before = {p: p.read_bytes() for p in (self.gradle, self.manifest, plugin, proguard)}
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(before, {p: p.read_bytes() for p in before})

    def test_missing_internet_permission_fails_without_writes(self):
        self.manifest.write_text('<manifest />\n')
        before = self.gradle.read_bytes()
        result = self.run_script()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('INTERNET permission missing', result.stderr)
        self.assertEqual(self.gradle.read_bytes(), before)

    def test_missing_release_build_type_fails(self):
        self.gradle.write_text('plugins {}\n')
        result = self.run_script()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('release build type missing', result.stderr)


if __name__ == "__main__":
    unittest.main()
