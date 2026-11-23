import sys, numpy as np
from PIL import Image, ImageFilter
def edges(p, size):
    im = Image.open(p).convert('L').resize(size)
    e = np.asarray(im.filter(ImageFilter.FIND_EDGES).filter(ImageFilter.GaussianBlur(4)), float)
    return (e - e.mean()) / (e.std() + 1e-6)
ref = sys.argv[1]; s = Image.open(ref).size
r = edges(ref, s)
for p in sys.argv[2:]:
    print(f'{p.split("/")[-1]:40} corr {float((r * edges(p, s)).mean()):.3f}')
