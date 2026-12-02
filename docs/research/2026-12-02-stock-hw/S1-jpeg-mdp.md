# S1: hardware JPEG decoder and MDP on MT6582 (stock 3.2.8-fm)

## Verdict
The MT6582 has **no hardware JPEG decoder**. It has a JPEG **encoder** and an MDP (RDMA, RSZ0/RSZ1, TDSHP,
WROT, WDMA). Stock's "JPEG HW decode" in Skia runs Huffman and IDCT in software (libmtkjpeg) and only hands
YUV→RGB conversion and resizing to the MDP. Reborn already decodes covers at a reduced IDCT scale (up to 1/8)
on a worker thread and caches them, so offloading would gain little (an estimated few ms per cover). Not
worth doing. Confidence: stock-code (high) for the missing decoder, inferred for the gain.

## Evidence: no JPEG decoder (stock-code)
- `jpeg_drv_dec_power_on@c0509dbc` and `jpeg_drv_dec_power_off@c0509dcc` are empty (16-byte prologue and
  return). `jpeg_drv_enc_power_on@c0509ddc` calls enable_clock(0xa0), enable_clock(0xa9) and
  enable_clock(0x60). 0x60 = DISP0 bit 0 = SMI_COMMON (matches Y2Linux mm-clocks.c). 0xa0/0xa9 = IMAGE group
  bits 0 and 9 (LARB2_SMI, and probably VENC/JPGENC; inferred from the group numbering).
- `jpeg_probe@c0509c00` requests only the encoder IRQ: request_threaded_irq(0xad = GIC hwirq 173 → GIC_SPI 141,
  jpeg_drv_enc_isr, flags 8 = level low, "jpeg_enc_driver"). No decoder IRQ is requested. The ioctl "IRQ wait"
  polls `jpeg_isr_dec_lisr` from `jpeg_dec_ioctl@c050965c`.
- The decoder code addresses VA 0xF5009000 (PA 0x15009000). On MT6582 that is the **VENC** block (the same base
  as VENC DCM in `dcm_enable` / `dcm_dump_regs`). The encoder is at 0xF500A000 (PA 0x1500A000).
- The M4U port list (`m4u_get_port_name@c04cd630`) has no JPGDEC port. larb0: DISP_OVL_0, DISP_RDMA, DISP_WDMA,
  MM_CMDQ, MDP_RDMA, MDP_WDMA, MDP_ROTO/ROTCO/ROTVO. larb1: VDEC_*. larb2: CAM_*, JPGENC_RDMA, JPGENC_BSDMA, VENC_*.
- The DEVAPC module list has IMGSYS_CONFIG, SMI_LARB2, CAM0, CAM1, SENINF, VENC, JPGENC and MIPI_RX, and no
  JPGDEC.
- The dead decoder code still uses the mainline mt8173/mt2701 `mtk_jpeg_dec_reg.h` layout: RESET 0x90,
  DEST_ADDR0_Y/U/V 0x140/0x144/0x148, FILE_ADDR 0x200, TRIG 0x240, INTERRUPT_STATUS 0x274 (mask 0x37). It is the
  same IP family's driver, but the block itself is not on this chip.

## JPEG encoder (exists; not useful for covers)
PA 0x1500A000, GIC_SPI 141. Its offsets match mainline `mtk_jpeg_enc_hw.h` ("mediatek,mtk-jpgenc"): RSTB 0x100,
CTRL 0x104 (start = |5), INT_STS 0x11c (mask 0x13), DST_ADDR0 0x120, STALL_ADDR0 0x128, plus 0x138/0x16c/0x314
(`jpeg_drv_enc_reset@c0508104`, `jpeg_drv_enc_start@c05080dc`, `jpeg_drv_enc_set_dst_buff@c05085fc`).
Userspace reaches it through `/dev/mtk_jpeg` and `/dev/ion` (libJpgEncPipe.so). Its DMA goes through the M4U
(ports JPGENC_RDMA/BSDMA).

## MDP (exists)
- MMSYS VA→PA 0x1400_0000 + n·0x1000, from the CMDQ MDP dump `cmdq_core_dump_mdp_status`:
  - 0x14001000 RDMA
  - 0x14002000 RSZ0
  - 0x14003000 RSZ1
  - 0x14004000 WDMA
  - 0x14005000 ROT/WROT
  - 0x14006000 TDSHP
  - 0x14007000.. DISP_OVL, then RDMA, WDMA, BLS, COLOR, DSI, DPI, MUTEX
  - 0x1400F000 CMDQ
  - 0x14010000 SMI_LARB0
  - 0x14011000 SMI_COMMON

  The clock gates match Y2Linux mm-clocks.c bits 9..14.
- The kernel has no MDP engine driver and no MDP IRQ. libdpframework.so does the whole tile (tpipe)
  calculation and programs the engines in userspace (DpEngine_RDMA/SCL/TDSHP/WROT/WDMA, DpTileEngine). It
  submits command buffers through `/proc/mtk_mdp_cmdq` (`cmdqInitialize@c053b8ac`, cmdq_proc_unlocked_ioctl) and
  gets buffer addresses as M4U MVAs through `/proc/M4U_device` (libm4u.so; "DpMmuHandler: can't allocate mva").
- Stock decode chain: SkJPEGImageDecoder::onDecodeHW → libmhalImageCodec (mHalJpeg) → libJpgDecPipe (JpgDecHal
  = JpgSwDec via libSwJpgCodec/libmtkjpeg, plus "GDMA" scaling) → libGdmaScalerPipe (ImgCdpPipe, DpFragStream,
  YUV2RGB) → libdpframework/MDP. Skia also has a limit for oversized progressive images ("too Large Progressive
  Image").

## Mainline Linux 6.18
- mtk-jpeg: compatibles mt8173-jpgdec, mt2701-jpgdec (mt7623/mt8188 fall back to it), mtk-jpgenc,
  mt8195-jpg{enc,dec}. Kconfig depends on MTK_IOMMU(_V1) and MTK_SMI, and the binding requires `iommus`.
  - The decoder is moot here: the block is absent.
  - The encoder is register-compatible (offsets above match).
- mtk-mdp (mt8173) needs the MT8173 VPU firmware co-processor (`vpu_get_plat_device`), and mdp3 needs SCP,
  MTK_CMDQ and mtk-mmsys. MT6582 has neither a VPU nor an SCP. Neither driver fits; it would be a new driver
  plus a port of the tile calculator.
- Y2Linux has no M4U/IOMMU and no SMI driver, and CONFIG_MTK_CMDQ=n. VDEC already runs with the M4U unused on
  physically contiguous CMA buffers (kernel/config/production.config:78), so an MDP experiment could use CMA
  too.

## Reborn today (repo)
- crates/reborn-media/native/media.c `decode_art` / `artwork_lowres` (lines ~1605-1700): FFmpeg MJPEG with
  `lowres` (1/2, 1/4, 1/8 IDCT, kept while both edges stay at or above the output side), then swscale (Lanczos)
  to RGBA, thread_count 1.
- Output sizes: ART_SIZE 180 (crates/reborn-graphics/src/lib.rs:93), thumbnails 128, 4:2:0 thumbnail cache
  (commit 4895db4). JPEG decode is capped at 16 Mpx.
- Player measurement (Y2Linux docs/validation/Y2-PLATFORM-V1-GRAPHICS.md:141,
  evidence/platform-v1-graphics/physical.json:1022): 4096² fixture decode + scale to 160², median CPU
  492.6 ms → 75.3 ms with lowres. The Reborn FFmpeg doc timings are host x86_64.
- Estimate (inferred): 1000–1500 px covers cost about 5–15 ms on the A7 with lowres, dominated by Huffman
  decoding, which no MT6582 block can offload. The swscale step, the only part the MDP could do, is about 1 ms.

## Work size if pursued anyway
MDP offload means a new MT6582 MDP V4L2 m2m driver (RDMA→RSZ→WDMA, single-tile path for ≤ 1 tile width), CMA
buffers, mm clocks, and a Reborn path. That is roughly 2–4 kLOC and weeks of work, for no visible user gain.
The Mali-400 (Lima, already used) can do YUV→RGB and scaling far more cheaply if it is ever needed.
Undetermined: exact IMAGE bit 9 name, MDP max widths, CMDQ IRQ.

## On-player checks (read-only)
- `devmem2 0x15000000 w` (IMG_CG_CON, IMGSYS powered) and `cat /proc/iomem`: no JPGDEC claim expected.
- `devmem2 0x1500A000+0x100..0x11c` only with IMGSYS powered and the clock on (otherwise the bus may hang).
  Skip unless the IMG power domain is known to be on.
