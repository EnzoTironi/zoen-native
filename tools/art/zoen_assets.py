"""Stable per-asset seeds, dark stills, and encoded animation files."""
import pathlib
import subprocess
import tempfile
import zlib

import numpy as np
from PIL import Image

BOIL_FPS = 10
DARK_MULTIPLY = (0.86, 0.84, 0.80)


def default_seed(slug: str) -> int:
    return zlib.crc32(slug.encode()) % 10000


def dark_variant(im: Image.Image):
    """Dim the warm paper for dark backgrounds."""
    pixels = np.asarray(im).astype(np.float32) / 255
    pixels = pixels * np.array(DARK_MULTIPLY, np.float32)
    return Image.fromarray((np.clip(pixels, 0, 1) * 255).astype(np.uint8))


def export_asset(frames, meta, outdir, slug, anim_size=384, still_sizes=(1024, 512)):
    """Write the stills and animation loops and return their manifest filenames."""
    directory = pathlib.Path(outdir)
    directory.mkdir(parents=True, exist_ok=True)
    files = {}
    for size in still_sizes:
        name = f"{slug}.png" if size == 1024 else f"{slug}@{size}.png"
        frames[0].resize((size, size), Image.LANCZOS).save(directory / name, optimize=True)
        files[f"still{size}"] = name

    name = f"{slug}-dark@512.png"
    dark_variant(frames[0].resize((512, 512), Image.LANCZOS)).save(directory / name, optimize=True)
    files["stillDark512"] = name

    small = [frame.resize((anim_size, anim_size), Image.LANCZOS) for frame in frames]
    duration = int(1000 / BOIL_FPS)
    name = f"{slug}.webp"
    small[0].save(directory / name, save_all=True, append_images=small[1:],
                  duration=duration, loop=0, quality=78, method=6)
    files["animWebP"] = name

    indexed = [
        frame.resize((256, 256), Image.LANCZOS).quantize(
            colors=128, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        for frame in frames
    ]
    name = f"{slug}.apng"
    indexed[0].save(directory / name, save_all=True, append_images=indexed[1:],
                    duration=duration, loop=0, format="PNG", optimize=True)
    files["animAPNG256"] = name

    name = f"{slug}.mp4"
    with tempfile.TemporaryDirectory() as temp:
        for index, frame in enumerate(small):
            frame.save(f"{temp}/f{index}.png")
        # Repeat the drawn cycle four times for the H.264 player loop.
        subprocess.run([
            "ffmpeg", "-y", "-loglevel", "error", "-stream_loop", "3",
            "-framerate", str(BOIL_FPS), "-i", f"{temp}/f%d.png",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "24",
            "-preset", "slow", "-r", "30", "-movflags", "+faststart",
            "-an", str(directory / name),
        ], check=True)
    files["animMP4"] = name
    return files
