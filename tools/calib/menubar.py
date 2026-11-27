"""menubar.py crop.png: print the y (screen pixels) of the centre of Bryce's menu bar in a screenshot crop
of the top of the screen (Wine draws it as a light grey strip, about 17 px tall, once the mouse is at
the top edge), or -1 when no such strip is visible."""
import sys
import numpy as np
from PIL import Image

a = np.asarray(Image.open(sys.argv[1]).convert('RGB'), int)
# A menu-bar row: most of the row is the same light grey (Wine's ButtonFace, about (212, 208, 200)).
grey = (a.min(axis=2) > 180) & (a.max(axis=2) - a.min(axis=2) < 30)
rows = np.where(grey.mean(axis=1) > 0.6)[0]
print(int((rows.min() + rows.max()) // 2) if len(rows) else -1)
