"""Measure the indexed-color tradeoff with and without spatial pooling."""

from pathlib import Path

import numpy as np

from quality import cells, reference
from run import COLS, IMAGES, ROWS, execute, invocation


def psnr(a, b, block):
    def pool(image):
        h, w, c = image.shape
        return image.reshape(h // block, block, w // block, block, c).mean((1, 3))
    mse = np.mean((pool(a) - pool(b)) ** 2)
    return 10 * np.log10(255 ** 2 / mse)


def main():
    photos = [IMAGES / p for p in ("chelsea.png", "coffee.png", "rocket.jpg")]
    refs = [reference(path, COLS, ROWS) for path in photos]
    for mode in ("half", "quad"):
        for dither in (False, True):
            results = []
            for photo, ref in zip(photos, refs):
                binary = str(Path("target/release/silkcell").resolve())
                args, env = invocation("silkcell", mode, "256", photo, binary)
                if dither:
                    args.insert(1, "--dither")
                output = execute(args, env, capture=True)
                raster = cells(output, COLS, ROWS, "256").repeat(4, 0).repeat(2, 1)
                results.append([psnr(ref, raster, 1), psnr(ref, raster, 8), len(output)])
            print(mode, "dither" if dither else "plain", np.round(np.mean(results, 0), 2))


if __name__ == "__main__":
    main()
