#!/usr/bin/env python3
"""Plot the K210 SD-card optimization timeline from results.csv."""

import argparse
import csv
from datetime import datetime
from pathlib import Path

import matplotlib.pyplot as plt


HERE = Path(__file__).resolve().parent


def load_results(path: Path) -> list[dict[str, object]]:
    def optional_int(value: str) -> int | None:
        return int(value) if value else None

    results = []
    with path.open(newline="", encoding="utf-8") as source:
        for row in csv.DictReader(source):
            write = optional_int(row["write_kib_s"])
            read = optional_int(row["read_kib_s"])
            if write is None and read is None:
                continue
            results.append(
                {
                    "iteration": row["iteration"],
                    "timestamp": datetime.fromisoformat(row["timestamp"]),
                    "write": write,
                    "read": read,
                    "mode": row["mode"],
                    "optimization": row["optimization"],
                    "status": row["status"],
                }
            )
    if not results:
        raise SystemExit(f"no measured results in {path}")
    return results


def plot(results: list[dict[str, object]], output: Path) -> None:
    raw = [item for item in results if item["mode"] != "easy-fs-read"]
    filesystem = [item for item in results if item["mode"] == "easy-fs-read"]
    figure, axes = plt.subplots(2, 1, figsize=(13, 9), layout="constrained")

    plot_group(axes[0], raw, "Raw block-device benchmark", include_write=True)
    plot_group(axes[1], filesystem, "EasyFS usertests file read", include_write=False)
    figure.suptitle("K210 SD-card optimization timeline", fontsize=16)
    figure.savefig(output, dpi=180)


def plot_group(axis, results: list[dict[str, object]], title: str, include_write: bool) -> None:
    positions = list(range(len(results)))
    reads = [item["read"] for item in results]
    axis.plot(positions, reads, "o-", linewidth=2, label="Read")
    if include_write:
        writes = [item["write"] for item in results]
        axis.plot(positions, writes, "s-", linewidth=2, label="Write")
    else:
        writes = [None] * len(results)

    for index, item in enumerate(results):
        for value in (reads[index], writes[index]):
            if value is not None:
                axis.annotate(
                    str(value),
                    (positions[index], value),
                    xytext=(0, 7),
                    textcoords="offset points",
                    ha="center",
                    fontsize=8,
                )
                if item["status"] != "verified":
                    axis.scatter(
                        positions[index],
                        value,
                        marker="x",
                        s=90,
                        linewidths=2,
                        color="red",
                        zorder=5,
                    )

    labels = [
        f"{item['iteration']}\n{item['timestamp'].strftime('%H:%M:%S')}" for item in results
    ]
    axis.set_xticks(positions, labels, rotation=20, ha="right")
    axis.set_title(title)
    axis.set_ylabel("Throughput (KiB/s)")
    axis.grid(True, alpha=0.25)
    axis.legend()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", type=Path, default=HERE / "results.csv")
    parser.add_argument("--output", type=Path, default=HERE / "timeline.png")
    args = parser.parse_args()
    plot(load_results(args.input), args.output)
    print(args.output)


if __name__ == "__main__":
    main()
