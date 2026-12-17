"""Exports an LTP checkpoint's encoder + word-segmentation and POS heads to
ONNX for sidecar/neural_segmenter.py, optionally quantized to int8.

Needs PyTorch and LTP, which the app itself never ships — run it in a
throwaway environment:

    python3.12 -m venv /tmp/ltp-export
    /tmp/ltp-export/bin/pip install torch "transformers==4.44.2" "huggingface_hub<0.26" \
        ltp ltp-core ltp-extension onnx onnxruntime requests
    /tmp/ltp-export/bin/python scripts/export_neural_model.py LTP/base sidecar/neural_models/ltp-base --int8
    /tmp/ltp-export/bin/python scripts/export_neural_model.py LTP/small sidecar/neural_models/ltp-small --int8

Writes model.onnx, tokenizer.json and labels.json into the output folder.
LTP's licence: free for research by universities and individuals; other
uses need a licence from HIT-SCIR (see changes.md).
"""

import argparse
import json
import shutil
import sys
from pathlib import Path

import torch


class SegmentAndTag(torch.nn.Module):
    """Encoder + the two linear heads, applied at every character position
    (LTP applies the POS head at each word's first character, which is the
    same numbers picked out afterwards)."""

    def __init__(self, ltp_model):
        super().__init__()
        self.backbone = ltp_model.backbone
        self.cws = ltp_model.task_heads["cws"].classifier
        self.pos = ltp_model.task_heads["pos"].classifier

    def forward(self, input_ids, attention_mask, token_type_ids):
        hidden = self.backbone(
            input_ids=input_ids, attention_mask=attention_mask, token_type_ids=token_type_ids
        ).last_hidden_state[:, 1:-1]
        return self.cws(hidden), self.pos(hidden)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("model", help="LTP model id (LTP/small) or local folder")
    parser.add_argument("out", type=Path)
    parser.add_argument("--int8", action="store_true", help="quantize weights to int8")
    args = parser.parse_args()

    from huggingface_hub import snapshot_download
    from ltp import LTP

    src = Path(args.model)
    if not src.is_dir():
        src = Path(snapshot_download(args.model, allow_patterns=["*.json", "*.txt", "pytorch_model.bin"]))
    ltp = LTP(str(src))
    ltp.eval()
    cfg = json.loads((src / "config.json").read_text(encoding="utf-8"))
    for task in ("cws", "pos"):
        head = ltp.model.task_heads[task]
        if getattr(head, "crf", None) is not None or not isinstance(head.classifier, torch.nn.Module):
            sys.exit(f"{args.model}: the {task} head isn't a plain classifier; export not supported")

    args.out.mkdir(parents=True, exist_ok=True)
    module = SegmentAndTag(ltp.model).eval()
    sample = ltp.tokenizer("南京市长江大桥", return_tensors="pt")
    fp32 = args.out / ("model.fp32.onnx" if args.int8 else "model.onnx")
    torch.onnx.export(
        module,
        (sample["input_ids"], sample["attention_mask"], sample["token_type_ids"]),
        str(fp32),
        input_names=["input_ids", "attention_mask", "token_type_ids"],
        output_names=["cws_logits", "pos_logits"],
        dynamic_axes={
            "input_ids": {0: "batch", 1: "tokens"},
            "attention_mask": {0: "batch", 1: "tokens"},
            "token_type_ids": {0: "batch", 1: "tokens"},
            "cws_logits": {0: "batch", 1: "chars"},
            "pos_logits": {0: "batch", 1: "chars"},
        },
        opset_version=17,
        dynamo=False,
    )
    if args.int8:
        from onnxruntime.quantization import QuantType, quantize_dynamic

        quantize_dynamic(str(fp32), str(args.out / "model.onnx"), weight_type=QuantType.QInt8, per_channel=True)
        fp32.unlink()

    shutil.copy(src / "tokenizer.json", args.out / "tokenizer.json")
    labels = {
        "cws": cfg["vocabs"].get("cws", ["I-W", "B-W"]),
        "pos": cfg["vocabs"]["pos"],
        "source": args.model + (", int8" if args.int8 else ""),
    }
    (args.out / "labels.json").write_text(json.dumps(labels, ensure_ascii=False, indent=1), encoding="utf-8")
    size = (args.out / "model.onnx").stat().st_size / 1e6
    print(f"exported {args.model} → {args.out} ({size:.1f} MB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
