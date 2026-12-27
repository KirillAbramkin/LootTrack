"""Предобработка кадра перед OCR. Только C-реализации PIL, без попиксельных циклов."""

from __future__ import annotations

from PIL import Image, ImageEnhance, ImageOps, ImageStat

try:
    RESAMPLE = Image.Resampling.LANCZOS
except AttributeError:  # Pillow < 9.1
    RESAMPLE = Image.LANCZOS


def mean_luma(gray: Image.Image) -> float:
    return ImageStat.Stat(gray).mean[0]


def _binarize(gray: Image.Image, mean: float) -> Image.Image:
    threshold = 118 if mean < 100 else 128
    return gray.point(lambda v: 255 if v > threshold else 0, mode="1").convert("L")


def for_chat(image: Image.Image, scale: int = 2) -> Image.Image:
    if scale != 1:
        image = image.resize(
            (image.width * scale, image.height * scale), RESAMPLE
        )
    gray = image.convert("L")
    mean = mean_luma(gray)
    inverted = ImageOps.invert(gray)
    inverted = ImageEnhance.Contrast(inverted).enhance(3.0 if mean < 100 else 2.0)
    inverted = ImageEnhance.Sharpness(inverted).enhance(2.0)
    return _binarize(inverted, mean)


def for_location(image: Image.Image, scale: int = 3) -> Image.Image:
    if scale != 1:
        image = image.resize(
            (image.width * scale, image.height * scale), RESAMPLE
        )
    gray = image.convert("L")
    mean = mean_luma(gray)
    inverted = ImageOps.invert(gray)
    inverted = ImageEnhance.Contrast(inverted).enhance(3.5 if mean < 100 else 2.5)
    return _binarize(inverted, mean)
