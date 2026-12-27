import unittest

from loottrack.config import DEFAULT_TIER, DEFAULT_TIERS, DEFAULTS, Settings
from loottrack.jsonio import read_json, write_json
from loottrack.models import Region

from .base import TempDirCase


class SettingsTests(TempDirCase, unittest.TestCase):
    def make(self, data=None) -> Settings:
        path = self.tmp / "settings.json"
        if data is not None:
            path.write_text(__import__("json").dumps(data, ensure_ascii=False), encoding="utf-8")
        return Settings(path=path)

    def test_defaults_on_empty_file(self):
        settings = self.make()
        self.assertEqual(settings.get("hud.opacity"), DEFAULTS["hud"]["opacity"])
        self.assertEqual(settings.get("engine.interval"), 0.25)
        self.assertEqual(settings.get("engine.ocr_workers"), "auto")

    def test_partial_file_is_merged_with_defaults(self):
        settings = self.make({"hud": {"x": 5}})
        self.assertEqual(settings.get("hud.x"), 5)
        self.assertEqual(settings.get("hud.opacity"), DEFAULTS["hud"]["opacity"])
        self.assertEqual(settings.get("engine.interval"), 0.25)

    def test_missing_key_returns_default(self):
        settings = self.make()
        self.assertEqual(settings.get("нет.такого.ключа", "запасное"), "запасное")
        self.assertIsNone(settings.get("нет.такого.ключа"))

    def test_set_writes_immediately(self):
        settings = self.make()
        settings.set("hud.x", 42)
        self.assertEqual(read_json(self.tmp / "settings.json", {})["hud"]["x"], 42)

    def test_set_without_save(self):
        settings = self.make()
        settings.set("hud.x", 42, save=False)
        self.assertEqual(settings.get("hud.x"), 42)
        self.assertNotIn("x", read_json(self.tmp / "settings.json", {}).get("hud", {}))
        settings.flush()
        self.assertEqual(read_json(self.tmp / "settings.json", {})["hud"]["x"], 42)

    def test_patch_is_deep(self):
        settings = self.make()
        settings.patch({"alerts": {"enabled": False}})
        self.assertFalse(settings.get("alerts.enabled"))
        self.assertEqual(len(settings.get("alerts.tiers")), len(DEFAULT_TIERS))

    def test_default_tier_created(self):
        settings = self.make()
        tiers = settings.get("alerts.tiers")
        self.assertEqual(len(tiers), len(DEFAULT_TIERS))
        self.assertEqual(tiers[0]["threshold"], DEFAULT_TIER["threshold"])
        self.assertEqual([t["threshold"] for t in tiers], [5000, 10000, 30000, 100000, 1000000])
        self.assertEqual(tiers[0]["animation"], "none")
        self.assertEqual(tiers[1]["animation"], "none")
        self.assertTrue(all(t["sound"] for t in tiers))
        self.assertTrue(all(t["animation"] != "none" for t in tiers[2:]))

    def test_empty_tier_list_replaced(self):
        settings = self.make({"alerts": {"tiers": []}})
        self.assertEqual(len(settings.get("alerts.tiers")), len(DEFAULT_TIERS))

    def test_reset_restores_defaults(self):
        settings = self.make()
        settings.set("hud.x", 999)
        settings.patch({"engine": {"interval": 9.0}})
        settings.reset()
        self.assertEqual(settings.get("hud.x"), DEFAULTS["hud"]["x"])
        self.assertEqual(settings.get("engine.interval"), DEFAULTS["engine"]["interval"])
        self.assertEqual(len(settings.get("alerts.tiers")), len(DEFAULT_TIERS))

    def test_data_is_copy(self):
        settings = self.make()
        data = settings.data
        data["hud"]["x"] = 12345
        self.assertNotEqual(settings.get("hud.x"), 12345)

    def test_ensure_file_creates_once(self):
        path = self.tmp / "fresh.json"
        settings = Settings(path=path)
        self.assertTrue(settings.ensure_file())
        self.assertTrue(path.exists())
        self.assertEqual(settings.get("hud.opacity"), DEFAULTS["hud"]["opacity"])

    def test_ensure_file_keeps_existing(self):
        path = self.tmp / "keep.json"
        write_json(path, {"hud": {"x": 777}})
        settings = Settings(path=path)
        self.assertFalse(settings.ensure_file())
        self.assertEqual(read_json(path, {})["hud"]["x"], 777)


class JsonIoTests(TempDirCase, unittest.TestCase):
    def test_roundtrip_unicode(self):
        path = self.tmp / "data.json"
        write_json(path, {"Ключ Каменный": 1500})
        self.assertEqual(read_json(path, {}), {"Ключ Каменный": 1500})

    def test_missing_file_returns_default(self):
        self.assertEqual(read_json(self.tmp / "нет.json", {"a": 1}), {"a": 1})

    def test_broken_file_returns_default(self):
        path = self.tmp / "broken.json"
        path.write_text("{ не json", encoding="utf-8")
        self.assertEqual(read_json(path, {"fallback": True}), {"fallback": True})

    def test_write_is_atomic_no_temp_left(self):
        path = self.tmp / "data.json"
        write_json(path, {"a": 1})
        self.assertEqual([p.name for p in self.tmp.iterdir()], ["data.json"])

    def test_write_creates_parent_dirs(self):
        target = self.tmp / "нет" / "папки" / "data.json"
        self.assertTrue(write_json(target, {"a": 1}))
        self.assertEqual(read_json(target, {}), {"a": 1})


class RegionTests(unittest.TestCase):
    def test_size_and_validity(self):
        region = Region(10, 20, 110, 70)
        self.assertEqual((region.width, region.height), (100, 50))
        self.assertTrue(region.is_valid)
        self.assertFalse(Region(0, 0, 4, 4).is_valid)

    def test_as_list_roundtrip(self):
        region = Region(10, 20, 110, 70)
        self.assertEqual(Region.from_value(region.as_list()), region)

    def test_from_value_rejects_garbage(self):
        self.assertIsNone(Region.from_value(None))
        self.assertIsNone(Region.from_value([1, 2]))
        self.assertIsNone(Region.from_value("строка"))
        self.assertIsNone(Region.from_value(["a", "b", "c", "d"]))
        self.assertIsNone(Region.from_value([0, 0, 4, 4]))

    def test_scaled(self):
        region = Region(0, 0, 1920, 1080)
        scaled = region.scaled(1920, 1080, 3840, 2160)
        self.assertEqual(scaled.as_list(), [0, 0, 3840, 2160])

    def test_scaled_same_size_returns_self(self):
        region = Region(1, 2, 3, 4)
        self.assertIs(region.scaled(100, 100, 100, 100), region)

    def test_scaled_keeps_aspect_offset(self):
        region = Region(100, 100, 500, 300)
        scaled = region.scaled(1000, 1000, 2000, 2000)
        self.assertEqual(scaled.as_list(), [200, 200, 1000, 600])


if __name__ == "__main__":
    unittest.main()
