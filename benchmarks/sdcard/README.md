# K210 SD-card performance log

The benchmark runs in the kernel before timer interrupts and userspace start.
It operates on 256 sectors (128 KiB), saves the original contents, verifies the
test pattern, restores the original contents, and verifies the restoration.

`results.csv` is the authoritative iteration log. Throughput values are printed
by the kernel and copied without post-processing.

Generate the timeline with:

```sh
uv run --with matplotlib python benchmarks/sdcard/plot_timeline.py
```

The default output is `benchmarks/sdcard/timeline.png`.

## Final measured result

All figures below are from `/dev/ttyUSB0` with the same K210 and SD card.

| Path | Baseline | Final | Change |
| --- | ---: | ---: | ---: |
| Raw single-block write | 276 KiB/s | 355 KiB/s | +29% |
| Raw single-block read | 743 KiB/s | 1855 KiB/s | +150% |
| Raw multi-block write | 2201 KiB/s at 25 MHz | 4037 KiB/s | +83% |
| Raw multi-block read | 2386 KiB/s at 25 MHz | 4359 KiB/s | +83% |
| EasyFS `usertests` read | 1064 KiB/s | 3426 KiB/s | +222% |

The retained configuration uses a 200 kHz initialization clock, a measured
50.375 MHz data clock after a verified CMD6 High Speed switch, correct
CMD18/CMD25 termination, confirmed card-ready polling, combined per-block SPI
transactions, and contiguous EasyFS reads. Cards that do not advertise or
successfully enter High Speed automatically remain at 25 MHz.

The K210 DMAC experiment is retained in the CSV as a failed iteration, but not
in the driver. SPI0 exposes each 8-bit frame through a 32-bit DMA word, so the
required uncached u32 staging reduced throughput and caused a later token
timeout. The polling FIFO path was both faster and stable on this workload.
