"""Мирная локация: чат не читается вообще (ни голд, ни покупки)."""

import unittest

from loottrack.engine import chat_enabled


class ChatPauseTests(unittest.TestCase):
    def test_chat_disabled_in_town(self):
        self.assertFalse(chat_enabled(True))
        self.assertTrue(chat_enabled(False))


if __name__ == "__main__":
    unittest.main()
