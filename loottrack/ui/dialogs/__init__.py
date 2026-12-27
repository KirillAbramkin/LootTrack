from .analytics import AnalyticsDialog
from .history import HistoryDialog
from .prices import PricesDialog
from .settings import SettingsDialog
from .unknown import MatcherDialog, UnknownDialog

REGISTRY = {
    "unknown": UnknownDialog,
    "prices": PricesDialog,
    "history": HistoryDialog,
    "analytics": AnalyticsDialog,
    "settings": SettingsDialog,
}

__all__ = [
    "REGISTRY",
    "AnalyticsDialog",
    "HistoryDialog",
    "MatcherDialog",
    "PricesDialog",
    "SettingsDialog",
    "UnknownDialog",
]
