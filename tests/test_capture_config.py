import unittest

from loottrack.models import Region

from .base import TempDirCase

try:
    from loottrack.capture.config import CaptureConfig

    IMPORTS_OK = True
except ImportError:
    IMPORTS_OK = False


@unittest.skipUnless(IMPORTS_OK, "нужны pywin32 и Pillow")
class CaptureConfigTests(TempDirCase, unittest.TestCase):
    def make(self, data=None) -> CaptureConfig:
        path = self.tmp / "config.json"
        if data is not None:
            import json

            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        return CaptureConfig(path=path)

    def test_defaults(self):
        config = self.make()
        self.assertEqual(config.window_title, "Royal Quest")
        self.assertIsNone(config.chat)
        self.assertFalse(config.has_chat)
        self.assertEqual(config.calibrated_size, (0, 0))

    def test_plain_list_region(self):
        config = self.make({"regions": {"chat": [10, 20, 300, 120]}})
        self.assertEqual(config.chat, Region(10, 20, 300, 120))

    def test_dict_region_ignored(self):
        config = self.make({"regions": {"chat": {"rect": "мусор"}}})
        self.assertIsNone(config.chat)

    def test_set_region_writes_size(self):
        config = self.make()
        config.set_region("chat", Region(10, 20, 300, 120), (1920, 1080))
        self.assertEqual(config.calibrated_size, (1920, 1080))
        reloaded = self.make()
        self.assertEqual(reloaded.chat, Region(10, 20, 300, 120))

    def test_resolve_without_calibration(self):
        config = self.make({"regions": {"chat": [10, 20, 300, 120]}})
        self.assertEqual(config.resolve("chat", (3840, 2160)), Region(10, 20, 300, 120))

    def test_resolve_scales_to_current_window(self):
        config = self.make(
            {
                "game": {"client_size": [1920, 1080]},
                "regions": {"chat": {"rect": [960, 540, 1910, 1070], "client_size": [1920, 1080]}},
            }
        )
        scaled = config.resolve("chat", (3840, 2160))
        self.assertEqual(scaled, Region(1920, 1080, 3820, 2140))

    def test_resolve_same_size(self):
        region = Region(1, 2, 300, 400)
        config = self.make(
            {
                "game": {"client_size": [1920, 1080]},
                "regions": {"chat": region.as_list()},
            }
        )
        self.assertEqual(config.resolve("chat", (1920, 1080)), region)

    def test_window_title_migrated(self):
        config = self.make({"game": {"window_title": "Royal Quest HD"}})
        self.assertEqual(config.window_title, "Royal Quest HD")

    def test_reload_picks_up_file_changes(self):
        config = self.make()
        self.assertIsNone(config.chat)
        self.write_json("config.json", {"regions": {"chat": [5, 6, 300, 200]}})
        config.reload()
        self.assertEqual(config.chat, Region(5, 6, 300, 200))

    def test_invalid_rect_falls_back_to_none(self):
        config = self.make({"regions": {"chat": [0, 0, 3, 3]}})
        self.assertIsNone(config.chat)

    def test_exp_region_default_and_migration(self):
        config = self.make()
        self.assertIsNone(config.exp)
        old = self.make({"regions": {"chat": [10, 20, 300, 120]}})
        self.assertIsNone(old.exp)
        self.assertEqual(old.chat, Region(10, 20, 300, 120))

    def test_set_regions_writes_exp_and_keeps_optional(self):
        config = self.make()
        ok = config.set_regions(
            Region(10, 20, 300, 120),
            Region(400, 5, 800, 40),
            Region(10, 500, 600, 900),
            (1920, 1080),
        )
        self.assertTrue(ok)
        reloaded = self.make()
        self.assertEqual(reloaded.chat, Region(10, 20, 300, 120))
        self.assertEqual(reloaded.location, Region(400, 5, 800, 40))
        self.assertEqual(reloaded.exp, Region(10, 500, 600, 900))
        # Пропуск области опыта сохраняет null, не ломая чат и локацию.
        ok = config.set_regions(
            Region(10, 20, 300, 120), Region(400, 5, 800, 40), None, (1920, 1080)
        )
        self.assertTrue(ok)
        reloaded = self.make()
        self.assertIsNone(reloaded.exp)
        self.assertEqual(reloaded.location, Region(400, 5, 800, 40))


if __name__ == "__main__":
    unittest.main()
