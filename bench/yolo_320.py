"""F0.3: porta yolov8n.onnx (esportato statico a 640) a 320 senza torch.

  uv run --directory bench --with onnx python yolo_320.py <yolov8n.onnx> <uscita 320.onnx>
Cambia: forma dell'ingresso, le Reshape della testa (8400 -> 2100 ancore) e le costanti delle ancore e degli
stride (rigenerate per 40x40+20x20+10x10). Per i tempi è equivalente a un export con imgsz=320; la qualità
della rete non è verificata (non serve alla misura).
"""
import sys

import numpy as np
import onnx
from onnx import numpy_helper as nh

SIZE = 320
src, dst = sys.argv[1:3]
m = onnx.load(src)
g = m.graph
dims = g.input[0].type.tensor_type.shape.dim
dims[2].dim_value = dims[3].dim_value = SIZE
del g.value_info[:]
for o in g.output:
    for i, d in enumerate(o.type.tensor_type.shape.dim):
        d.dim_param = f"{o.name}_{i}"

pts, strides = [], []
for s in (8, 16, 32):
    n = SIZE // s
    ys, xs = np.meshgrid(np.arange(n) + 0.5, np.arange(n) + 0.5, indexing="ij")
    pts.append(np.stack([xs.ravel(), ys.ravel()]))
    strides.append(np.full(n * n, s))
anchors = np.concatenate(pts, axis=1)[None].astype(np.float32)
stride_v = np.concatenate(strides)[None].astype(np.float32)
total = anchors.shape[2]

for node in g.node:
    if node.op_type != "Constant":
        continue
    t = node.attribute[0].t
    a = nh.to_array(t)
    new = None
    if a.shape == (1, 2, 8400):
        new = anchors.astype(a.dtype)
    elif a.shape == (1, 8400):
        new = stride_v.astype(a.dtype)
    elif a.dtype == np.int64 and 8400 in a.tolist():
        new = np.where(a == 8400, total, a).astype(np.int64)
    if new is not None:
        node.attribute[0].t.CopyFrom(nh.from_array(new, t.name))
onnx.save(m, dst)
