#!/usr/bin/env python3
"""Ship pictures for EDUP-Shipyard from EDHM-UI's: mirrored, cut out of their blue backdrop onto black, and drawn as cel-shaded illustrations.

    python make.py <EDHM-UI Ships folder> <out folder> --upscaler <realesrgan-ncnn-vulkan> [--also <file.jpg> ...] [--sheet sheet.png]

`--also` takes ships EDHM-UI has no picture of: in its form, or as a 1024x576 .png that is cut out already (own/). Needs numpy, opencv, scipy
and Real-ESRGAN's program (https://github.com/xinntao/Real-ESRGAN/releases, with its models folder). The sources are 256x144; its model for
drawn pictures makes them four times as large with clean lines. All share one backdrop, so what differs is the ship.
"""
import argparse
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

import cv2
import numpy as np
from scipy import ndimage

LIFT = 0.62             # the pictures are lifted by this gamma before they are enlarged: dark hulls would lose their detail otherwise
# White hulls are nearly blown out in the sources: a curve that spreads their highlights and lifts the dark glass in them.
WHITE = ((0, 0.04, 0.12, 0.30, 0.60, 0.80, 0.87, 0.93, 1.0), (0, 0.15, 0.26, 0.38, 0.46, 0.55, 0.65, 0.80, 1.0))
OUT = (224, 126)        # twice the size of the picture in the list, for scaled displays


def navy(img):
    """How far a pixel's colour is from the backdrop's own ramp from black to blue."""
    f = img.astype(np.float32)
    blue = f[..., 0]
    green, red = np.interp(blue, RAMP[0], RAMP[1]), np.interp(blue, RAMP[0], RAMP[2])
    return np.maximum(np.abs(f[..., 1] - green), np.abs(f[..., 2] - red))


# Blue of the backdrop, and the green and red it has there (measured on the pictures' upper edge).
RAMP = ([0, 20, 40, 60, 80, 110, 140, 255], [0, 4, 10, 17, 26, 42, 60, 130], [0, 3, 5, 8, 11, 15, 22, 60])


def backdrops(images):
    """{name: backdrop}. There are two renders of it; the pictures of one have the same upper left corner."""
    out, groups = {}, {}
    for n, i in images.items():
        groups.setdefault(i[:20].astype(np.float32).mean() > 23, []).append(n)
    for bright, names in groups.items():
        stack = np.stack([images[n] for n in names]).astype(np.float32)
        away = np.stack([navy(images[n]) for n in names])
        # At each pixel the middle of those pictures that show the backdrop there; rows filled in where too few do.
        stack[away > 9] = np.nan
        with np.errstate(all="ignore"):
            import warnings
            warnings.simplefilter("ignore")
            mid = np.nanpercentile(stack, 30, axis=0)
        few = (away <= 9).sum(0) < max(3, len(names) // 5)
        mid[few] = 0
        hole = (few | np.isnan(mid).any(2)).astype(np.uint8)
        base = cv2.inpaint(np.nan_to_num(mid).clip(0, 255).astype(np.uint8), hole, 5, cv2.INPAINT_TELEA)
        base = cv2.GaussianBlur(base, (0, 0), 1.6).astype(np.float32)
        for n in names:
            # Each picture has its own light: a smooth factor, from where it surely shows the backdrop.
            i = images[n].astype(np.float32)
            sure = (navy(images[n]) < 6).astype(np.float32)
            sure[34:118, 46:210] *= 0.05
            num, den = cv2.GaussianBlur(i[..., 0] * sure, (0, 0), 18), cv2.GaussianBlur(base[..., 0] * sure, (0, 0), 18)
            out[n] = base * ((num + 1) / (den + 1)).clip(0.6, 1.6)[..., None]
    return out


def matte(img, back):
    """0..1: how much a pixel is ship: off the backdrop's ramp of blues, or another light than the backdrop has there."""
    light = cv2.GaussianBlur(np.abs(img.astype(np.float32) - back), (0, 0), 0.7)
    streaky = np.interp(np.arange(img.shape[0]), (0, 26, 40), (3.0, 2.2, 1.0))[:, None]      # the streaks of light are at the top
    d = np.maximum(cv2.GaussianBlur(navy(img), (0, 0), 0.6) * 1.15, light.max(2) / streaky * 0.62)
    core = ndimage.binary_opening(d > 11, iterations=1)
    # Straight, wide and at the very top: a streak and not a ship.
    lab_n, n = ndimage.label(ndimage.binary_dilation(core, iterations=2))
    keep = np.zeros_like(core)
    if n:
        colour = ndimage.sum(np.where(core, navy(img), 0), lab_n, range(1, n + 1))
        main = 1 + int(np.argmax(colour))
        keep = core & (lab_n == main)
        for k in range(1, n + 1):
            part = core & (lab_n == k)
            if k != main and part.sum() > 12 and np.median(navy(img)[part]) > 14:
                keep |= part
    near = ndimage.binary_dilation(keep, iterations=5)
    mask = np.full(img.shape[:2], cv2.GC_BGD, np.uint8)
    mask[near] = cv2.GC_PR_BGD
    mask[ndimage.binary_closing(keep, iterations=3) & near] = cv2.GC_PR_FGD
    mask[ndimage.binary_erosion(keep, iterations=1)] = cv2.GC_FGD
    cv2.setRNGSeed(1)
    shown = (img.astype(np.float32) - back * 0.85 + 20).clip(0, 255).astype(np.uint8)      # without the backdrop's light
    cv2.grabCut(shown, mask, None, np.zeros((1, 65)), np.zeros((1, 65)), 4, cv2.GC_INIT_WITH_MASK)
    m = (mask == cv2.GC_FGD) | (mask == cv2.GC_PR_FGD)
    m &= ~((d < 5) & ~ndimage.binary_erosion(m, iterations=6))
    # What is as smooth and as blue as the backdrop, and is reached from outside without crossing an edge, is backdrop.
    grey = cv2.GaussianBlur(img, (0, 0), 0.8).astype(np.float32)
    step = np.maximum(np.abs(cv2.Sobel(grey, cv2.CV_32F, 1, 0, ksize=3)), np.abs(cv2.Sobel(grey, cv2.CV_32F, 0, 1, ksize=3))).max(2) / 4
    plain = (navy(img) < 8) & (step < 3.2) & (light.max(2) < 34)
    lab_n, _ = ndimage.label(plain | ~m)
    outside = np.unique(np.concatenate([lab_n[0], lab_n[-1], lab_n[:, 0], lab_n[:, -1]]))
    m &= ~np.isin(lab_n, outside[outside > 0])
    # A hull that is not blue itself: any deep blue that touches the outside is backdrop too, streak or not.
    hue = img.astype(np.float32)
    deep = (navy(img) < 15) & (hue[..., 0] > 1.9 * hue[..., 2] + 8) & (hue[..., 0] > 1.35 * hue[..., 1])
    if deep[m].mean() < 0.30:
        for _ in range(12):
            m &= ~(deep & ndimage.binary_dilation(~m, iterations=2))
    m = ndimage.binary_opening(m, iterations=1) | (m & (navy(img) > 16))
    m = ndimage.binary_closing(m, iterations=1)
    # Small holes are hull; a large one is what is seen between hull and wing.
    holes, n = ndimage.label(ndimage.binary_fill_holes(m) & ~m)
    for k in range(1, n + 1):
        h = holes == k
        if h.sum() < 60 or np.median(d[h]) > 7:
            m |= h
    lab_n, n = ndimage.label(m)
    if n > 1:
        sizes = ndimage.sum(m, lab_n, range(1, n + 1))
        m = np.isin(lab_n, 1 + np.flatnonzero(sizes > 0.015 * sizes.max()))
    return m.astype(np.float32)


# Outlines by hand, in pixels of the source, for what is as dark as the backdrop behind it.
OUTLINE = {"mev_rhino": [(58.5, 73), (61, 69), (80, 58.5), (99, 50), (103, 47), (110, 48), (122, 46.5), (126, 48.5), (161, 51), (168.5, 55), (168.5, 67),
                         (167, 81), (174.5, 83), (179.5, 88), (180.5, 96.5), (178, 103), (174, 104), (171, 111), (166, 114), (160, 113), (154, 124),
                         (150, 129), (144, 131), (130, 131), (126, 127), (122, 117), (123, 106), (118, 97), (113, 97), (98, 109), (98, 112), (93, 112),
                         (70, 101), (66, 96)],
           "dolphin": [(59, 113.3), (65, 91.7), (73.3, 81.7), (86.7, 69.3), (96.7, 65.5), (106.7, 64.5), (133.3, 57), (140, 55.5), (165, 60.2), (174, 58.7),
                       (171.7, 62.7), (156.7, 66), (155, 73.3), (165, 75), (163.3, 77.3), (155.7, 79.3), (154.3, 88.3), (148.3, 89), (144, 83.3), (140, 85),
                       (135, 94), (146, 97.3), (144, 102.7), (118.3, 107.3), (90, 113.3), (76.7, 119.3), (65, 119)]}


def ink(grey, sigma, sharp=0.985, eps=0.0, phi=0.10):
    """Lines where the light changes (an extended difference of Gaussians). 1 is no ink."""
    a = cv2.GaussianBlur(grey, (0, 0), sigma)
    b = cv2.GaussianBlur(grey, (0, 0), sigma * 1.6)
    d = a - sharp * b
    return np.where(d >= eps, 1.0, 1.0 + np.tanh(phi * (d - eps))).clip(0, 1)


def is_white(img, back):
    if back is None:
        return False
    m = matte(img, back) > 0.5
    return np.percentile(img[m].min(1), 70) > 205          # dark windows can be half of it


CUT = {}                # {name: matte} of the pictures that come cut out already


def disc(r):
    return cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (2 * r + 1, 2 * r + 1))


def fine_matte(name, img, back, up):
    if name in CUT:
        return CUT[name]
    """The matte at the size of the enlarged picture: the small one says where to look, the edge is found again in the large one."""
    height, width = up.shape[:2]
    if name in OUTLINE:
        m = np.zeros((height, width), np.uint8)
        cv2.fillPoly(m, [np.round(np.array(OUTLINE[name]) * 4).astype(np.int32)], 1)
    else:
        m = cv2.GaussianBlur(cv2.resize(matte(img, back), (width, height), interpolation=cv2.INTER_CUBIC), (0, 0), 2.2) > 0.5
    m = m.astype(np.uint8)
    near = cv2.dilate(m, disc(7))
    mask = np.full((height, width), cv2.GC_BGD, np.uint8)
    mask[near > 0] = cv2.GC_PR_BGD
    mask[m > 0] = cv2.GC_PR_FGD
    mask[cv2.erode(m, disc(9)) > 0] = cv2.GC_FGD
    x, y, w, h = cv2.boundingRect(near)
    box = np.s_[max(0, y - 6):y + h + 6, max(0, x - 6):x + w + 6]
    part = mask[box].copy()
    cv2.setRNGSeed(1)
    cv2.grabCut(up[box], part, None, np.zeros((1, 65)), np.zeros((1, 65)), 3, cv2.GC_INIT_WITH_MASK)
    r = np.zeros((height, width), np.uint8)
    r[box] = (part == cv2.GC_FGD) | (part == cv2.GC_PR_FGD)
    r = cv2.morphologyEx(cv2.morphologyEx(r, cv2.MORPH_OPEN, disc(2)), cv2.MORPH_CLOSE, disc(3)) > 0
    if name in OUTLINE:
        r |= cv2.erode(m, disc(2)) > 0
    parts, n = ndimage.label(r)
    size = ndimage.sum(r, parts, range(1, n + 1))
    r = np.isin(parts, 1 + np.flatnonzero(size > 0.01 * size.max()))
    holes, n = ndimage.label(ndimage.binary_fill_holes(r) & ~r)
    r |= (holes > 0) & (np.append(0, ndimage.sum(holes > 0, holes, range(1, n + 1)))[holes] < 250)
    soft = cv2.GaussianBlur(r.astype(np.float32), (0, 0), 2.0)
    return ((soft - 0.5) * 2.6 + 0.42).clip(0, 1)


def draw(name, img, back, up):
    white = is_white(img, back)
    alpha = fine_matte(name, img, back, up)[:, ::-1].copy()
    f = (up[:, ::-1] / 255).astype(np.float32) ** (1 if white else 1 / LIFT)
    inside = alpha > 0.6
    light = cv2.cvtColor(f, cv2.COLOR_BGR2GRAY)
    # Dark hulls are brought up to a middle light, white ones down to where their panels show.
    lo, hi = np.percentile(light[inside], (1, 99.3)) * (0.6, 1)
    middle = max((np.median(light[inside]) - lo) / (hi - lo), 1e-3)
    gamma = np.clip(np.log(np.clip(middle, 0.40, 0.66)) / np.log(min(middle, 0.98)), 0.50, 1.6)
    tone = (((light - lo) / (hi - lo)).clip(0, 1) ** gamma * 0.97).astype(np.float32)
    # Cel shading: six flat steps with narrow soft edges, laid half over the light as it is.
    steps = cv2.bilateralFilter(tone, 9, 0.10, 5) * 6
    t = ((steps % 1 - 0.5) / 0.16 + 0.5).clip(0, 1)
    shade = 0.45 * tone + 0.55 * (np.floor(steps) + t * t * (3 - 2 * t)) / 6
    colour = cv2.bilateralFilter((f / np.maximum(light, 0.02)[..., None]).clip(0, 3), 7, 0.25, 3)
    # The backdrop's blue shines onto the hull, most at its edge.
    dist = cv2.distanceTransform((alpha > 0.5).astype(np.uint8), cv2.DIST_L2, 5)
    colour[..., 0] = np.minimum(colour[..., 0], np.interp(dist, (0, 7, 16), (1.0, 1.12, 1.32)) * colour[..., 1:].max(2))
    colour = (1 + (colour - 1) * 1.12).clip(0, 3)
    lines = ink(cv2.GaussianBlur(tone, (0, 0), 0.8) * 255, 1.5, 0.985, 0.0, 0.12)
    specks, n = ndimage.label(lines < 0.75)
    size = ndimage.sum(np.ones_like(lines), specks, range(n + 1))
    lines = cv2.GaussianBlur(np.where((specks > 0) & (size[specks] < 60), 1, lines).astype(np.float32), (0, 0), 0.6)
    pic = colour * (shade * (0.45 + 0.55 * lines))[..., None]
    # A faint rim of light keeps dark hulls apart from the black behind them.
    rim = cv2.GaussianBlur(((dist > 0.4) & (dist < 3)).astype(np.float32), (0, 0), 0.8)[..., None]
    pic = np.maximum(pic, pic * (1 - rim) + rim * (0.21 * cv2.GaussianBlur(colour, (0, 0), 6) + 0.18))
    return pic.clip(0, 1) * alpha[..., None], alpha


def frame(pic, m):
    """The ship centred, all of about the same weight to the eye: a long thin one is wider, a compact one not as large as would fit."""
    ys, xs = np.nonzero(m > 0.5)
    y0, y1, x0, x1 = ys.min(), ys.max() + 1, xs.min(), xs.max() + 1
    w, h = OUT[0] - 8, OUT[1] - 8
    s = min(w / (x1 - x0), h / (y1 - y0), np.sqrt(0.46 * OUT[0] * OUT[1] / len(xs)))
    # Half way between the middle of its outline and its centre of mass, so that a gun or a mast does not push it aside.
    cx, cy = (x0 + x1) / 4 + xs.mean() / 2, (y0 + y1) / 4 + ys.mean() / 2
    tx = np.clip(OUT[0] / 2 - cx * s, 3 - x0 * s, OUT[0] - 3 - x1 * s)
    ty = np.clip(OUT[1] / 2 - cy * s, 3 - y0 * s, OUT[1] - 3 - y1 * s)
    if y1 >= len(m) - 2:                                        # cut off below, as a bust is: it stands on the lower edge
        s = (OUT[1] - 4) / (y1 - y0)
        tx, ty = OUT[0] / 2 - cx * s, OUT[1] - (y1 - 2) * s
    over = 4                                                    # drawn larger and averaged down
    turn = np.array([[s * over, 0, tx * over], [0, s * over, ty * over]], np.float32)
    out = cv2.warpAffine(pic.astype(np.float32), turn, (OUT[0] * over, OUT[1] * over), flags=cv2.INTER_CUBIC)
    out = cv2.resize(out, OUT, interpolation=cv2.INTER_AREA)
    return (out.clip(0, 1) * 255 + 0.5).astype(np.uint8)


def enlarge(images, back, program):
    with tempfile.TemporaryDirectory() as tmp:
        small, large = os.path.join(tmp, "small"), os.path.join(tmp, "large")
        os.mkdir(small), os.mkdir(large)
        for n, img in images.items():
            lifted = np.interp(img / 255, *WHITE) if is_white(img, back[n]) else (img / 255) ** LIFT
            cv2.imwrite(os.path.join(small, n + ".png"), (lifted * 255 + 0.5).astype(np.uint8))
        subprocess.run([os.path.abspath(program), "-i", small, "-o", large, "-n", "realesrgan-x4plus-anime", "-s", "4"],
                       cwd=os.path.dirname(os.path.abspath(program)), check=True, capture_output=True)
        return {n: cv2.imread(os.path.join(large, n + ".png")) for n in images}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("source"), p.add_argument("out"), p.add_argument("--upscaler", required=True)
    p.add_argument("--also", nargs="*", default=[]), p.add_argument("--sheet"), p.add_argument("--only", nargs="*", help="draw these alone")
    a = p.parse_args()
    files = {n[:-4]: os.path.join(a.source, n) for n in sorted(os.listdir(a.source)) if n.endswith(".jpg") and n[0] != "@"}
    files.update({os.path.basename(f)[:-4]: f for f in a.also})
    own = {n: cv2.imread(f, cv2.IMREAD_UNCHANGED) for n, f in files.items() if f.endswith(".png")}
    CUT.update({n: i[..., 3].astype(np.float32) / 255 for n, i in own.items()})
    images = {n: cv2.imread(f) for n, f in files.items() if n not in own}
    images = {n: i if i.shape[:2] == (144, 256) else cv2.resize(i, (256, 144), interpolation=cv2.INTER_AREA) for n, i in images.items()}
    back = backdrops(images) | dict.fromkeys(own)
    images.update({n: cv2.resize(i[..., :3], (256, 144), interpolation=cv2.INTER_AREA) for n, i in own.items()})
    images = {n: i for n, i in images.items() if not a.only or n in a.only}
    os.makedirs(a.out, exist_ok=True)
    large = enlarge(images, back, a.upscaler)
    cv2.setNumThreads(1)
    with ThreadPoolExecutor(8) as pool:
        done = dict(zip(images, pool.map(lambda n: frame(*draw(n, images[n], back[n], large[n])), images)))
    if "sidewinder" in done:                                   # what a ship is shown as that is newer than these pictures
        done["unknown"] = np.where(done["sidewinder"].max(2, keepdims=True) > 24, np.uint8([[[74, 67, 54]]]), np.uint8(0))
        done["unknown"] = cv2.morphologyEx(done["unknown"], cv2.MORPH_CLOSE, disc(4))
    for n in done:
        cv2.imwrite(os.path.join(a.out, n + ".png"), done[n], [cv2.IMWRITE_PNG_COMPRESSION, 9])
    if a.sheet:
        cols, gap = 8, 6
        rows = (len(done) + cols - 1) // cols
        sheet = np.full((rows * (OUT[1] + gap), cols * (OUT[0] + gap), 3), 60, np.uint8)
        for i, pic in enumerate(done.values()):
            y, x = i // cols * (OUT[1] + gap), i % cols * (OUT[0] + gap)
            sheet[y:y + OUT[1], x:x + OUT[0]] = pic
        cv2.imwrite(a.sheet, sheet)
    print(len(done), "pictures,", sum(os.path.getsize(os.path.join(a.out, n + ".png")) for n in done) // 1024, "KB")


if __name__ == "__main__":
    sys.exit(main())
