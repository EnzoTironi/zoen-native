"""Run with the art requirements and FFmpeg installed: python -m unittest discover -s tools/art."""
import pathlib
import subprocess
import tempfile
import unittest

from PIL import Image

import build_set
import zoen_art
import zoen_style


class AssetTests(unittest.TestCase):
    def test_slug_seeds_match_the_delivered_set(self):
        for slug, expected in [("agent-fox-traveler", 3466), ("groupe-été", 1854)]:
            with self.subTest(slug=slug):
                self.assertEqual(zoen_art.default_seed(slug), expected)
                self.assertEqual(build_set.seed_of(slug), expected)

    def test_still_variants_and_encoded_loops(self):
        frames = [Image.new("RGB", (20, 20), color) for color in ("white", "blue")]
        with tempfile.TemporaryDirectory() as temp:
            directory = pathlib.Path(temp)
            files = zoen_style.export_asset(frames, {}, directory, "shape", anim_size=20, still_sizes=(32,))
            self.assertEqual(set(files), {"still32", "stillDark512", "animWebP", "animAPNG256", "animMP4"})
            with Image.open(directory / files["still32"]) as still:
                self.assertEqual(still.size, (32, 32))
            with Image.open(directory / files["stillDark512"]) as dark:
                self.assertEqual(dark.size, (512, 512))
                self.assertEqual(dark.getpixel((0, 0)), (219, 214, 204))
            for key, side in [("animWebP", 20), ("animAPNG256", 256)]:
                with Image.open(directory / files[key]) as animation:
                    self.assertEqual(animation.size, (side, side))
                    self.assertEqual(animation.n_frames, 2)
            raw = subprocess.check_output([
                "ffmpeg", "-loglevel", "error", "-i", str(directory / files["animMP4"]),
                "-f", "rawvideo", "-pix_fmt", "rgb24", "-",
            ])
            # Two 10-fps drawings are repeated four times at 30 video frames/s.
            self.assertEqual(len(raw), 24 * 20 * 20 * 3)
