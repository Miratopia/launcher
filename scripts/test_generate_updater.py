import base64
import importlib.util
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("updater", Path(__file__).with_name("generate-updater.py"))
updater = importlib.util.module_from_spec(spec)
spec.loader.exec_module(updater)


class UpdaterTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.release = {
            "tag_name": "app-v0.2.19",
            "html_url": "https://github.com/Miratopia/launcher/releases/tag/app-v0.2.19",
            "created_at": "2026-11-28T17:33:00Z",
            "assets": [],
        }
        for name in (
            "Miratopia_0.2.19_amd64.AppImage", "Miratopia_0.2.19_amd64.deb",
            "Miratopia-0.2.19-1.x86_64.rpm", "Miratopia_0.2.19_x64_en-US.msi",
            "Miratopia_0.2.19_x64-setup.exe", "Miratopia_x64.app.tar.gz",
            "Miratopia_aarch64.app.tar.gz",
        ):
            for filename in (name, name + ".sig"):
                self.release["assets"].append({
                    "name": filename, "state": "uploaded", "size": 100,
                    "browser_download_url": "https://github.com/Miratopia/launcher/releases/download/app-v0.2.19/" + filename,
                })
            (self.directory / (name + ".sig")).write_text(
                base64.b64encode(b"untrusted comment: fixture signature").decode()
            )

    def test_manifest_contains_linux_and_windows_after_parallel_uploads(self):
        platforms = updater.build_manifest(self.release, self.directory)["platforms"]
        self.assertEqual(len(platforms), 11)
        self.assertTrue(platforms["linux-x86_64"]["url"].endswith(".AppImage"))
        self.assertTrue(platforms["windows-x86_64"]["url"].endswith(".msi"))
        self.assertTrue(platforms["darwin-aarch64"]["signature"])

    def test_missing_linux_binary_or_windows_signature_prevents_publication(self):
        for filename in ("Miratopia_0.2.19_amd64.AppImage", "Miratopia_0.2.19_x64_en-US.msi.sig"):
            with self.subTest(filename=filename):
                release = {**self.release, "assets": [a for a in self.release["assets"] if a["name"] != filename]}
                with self.assertRaisesRegex(ValueError, "Missing or incomplete"):
                    updater.build_manifest(release, self.directory)

    def test_empty_signature_prevents_publication(self):
        (self.directory / "Miratopia_0.2.19_amd64.AppImage.sig").write_text("")
        with self.assertRaisesRegex(ValueError, "Invalid Tauri signature"):
            updater.build_manifest(self.release, self.directory)

    def test_asset_from_another_release_is_rejected(self):
        self.release["assets"][0]["browser_download_url"] = "https://example.com/old.AppImage"
        with self.assertRaisesRegex(ValueError, "outside this release"):
            updater.build_manifest(self.release, self.directory)


if __name__ == "__main__":
    unittest.main()
