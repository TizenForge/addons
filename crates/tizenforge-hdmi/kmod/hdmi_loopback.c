/* One-shot kernel module that controls the HDMI-in eARC loopback of sdp_hdmi.ko.
 *
 * On the Samsung S90C (PontusM, Tizen 7, kernel 5.4.77, armv7) the stock firmware
 * has no path that sends a DTS bitstream from an HDMI input to the eARC transmitter.
 * The driver carries the control but never turns it on. This module turns it on.
 *
 * TF_OP selects the operation at build time: 0 reads and logs only, 1 enables the
 * loopback, 2 disables it and restores the stock audio path, 3 clears the flag
 * without access to the registers, for standby. The module returns -ENOENT from
 * init so it never stays resident.
 *
 * The loading method, the pointer discovery and the enable sequence follow
 * vetro-audio-bridge (https://github.com/swiezaczek/vetro-audio-bridge, MIT),
 * helper/KoHollower.cs (BuildLoopbackModule) and helper/HdmiKernelDiscovery.cs.
 *
 * The vermagic string and the .gnu.linkonce.this_module template are placeholders
 * here. The Rust loader fills them at load time from the live sdp_hdmi.ko, so a
 * firmware change does not load a module with a wrong layout. */

#ifndef TF_OP
#define TF_OP 0
#endif

extern int printk(const char *fmt, ...);
extern void tztv_hdmi_stc_earc_arc_loopback_ctrl(int, int);
extern int down_interruptible(void *sem);
extern void up(void *sem);

#define KBASE 0x80000000u

/* PontusM offsets, confirmed by reverse engineering and by the read-only probe. */
#define OFF_SEM        0x22078u
#define OFF_EARC_STATE 0x229B0u
#define OFF_HALT       0x22C1Cu
#define OFF_FLAG       0x22C24u
#define OFF_ISOCL      0x000Au
#define SDP_LP_OFF     0x000E0u
#define SDP_HMON_OFF   0x23238u
#define SDP_SETST_OFF  0x4A494u
#define ENTRY_INSN     0xE1A0C00Du /* MOV R12, SP */

#define TAG "tf_hdmi_loop: "

static inline unsigned int rd32(unsigned int a) { return *(volatile unsigned int *)a; }
static inline unsigned char rd8(unsigned int a) { return *(volatile unsigned char *)a; }
static inline void wr8(unsigned int a, unsigned char v) { *(volatile unsigned char *)a = v; }

__attribute__((section(".init.text"))) int init_module(void)
{
	unsigned int lp = (unsigned int)(void *)&tztv_hdmi_stc_earc_arc_loopback_ctrl;
	unsigned int w = rd32(lp + 0x0C); /* MOVW Rx, #:lower16:gst_drv_handle_p */
	unsigned int t = rd32(lp + 0x14); /* MOVT Rx, #:upper16:gst_drv_handle_p */
	unsigned int gdhp = ((((w >> 16) & 0xF) << 12) | (w & 0xFFF)) |
			    (((((t >> 16) & 0xF) << 12) | (t & 0xFFF)) << 16);
	unsigned int handle, ctx, earc_state;
	unsigned int sdp_base = lp - SDP_LP_OFF;
	unsigned int fn_hmon = sdp_base + SDP_HMON_OFF;
	unsigned int fn_setst = sdp_base + SDP_SETST_OFF;

	if (gdhp < KBASE) { printk("\0014" TAG "gdhp bad\n"); return -22; }
	handle = rd32(gdhp);
	if (handle < KBASE) { printk("\0014" TAG "handle bad\n"); return -19; }
	ctx = rd32(handle + 0xB0C);
	if (ctx < KBASE) { printk("\0014" TAG "ctx bad\n"); return -19; }

	/* One Connect guard: reject a One Connect box path. */
	if (rd8(ctx + OFF_ISOCL) != 0) { printk("\0014" TAG "is_ocl set\n"); return -19; }

	if (rd32(fn_hmon) != ENTRY_INSN) { printk("\0014" TAG "hmon guard\n"); return -22; }
	if (rd32(fn_setst) != ENTRY_INSN) { printk("\0014" TAG "setst guard\n"); return -22; }

#if TF_OP == 0
	earc_state = rd32(ctx + OFF_EARC_STATE);
	printk("\0016" TAG "lp=%px gdhp=%08x handle=%08x ctx=%08x\n", (void *)lp, gdhp, handle, ctx);
	printk("\0016" TAG "earc_state=%x halt=%x flag=%x is_ocl=%x\n", earc_state,
	       rd8(ctx + OFF_HALT), rd8(ctx + OFF_FLAG), rd8(ctx + OFF_ISOCL));
#else
	{
		void *sem = (void *)(ctx + OFF_SEM);

		if (down_interruptible(sem) != 0) { printk("\0014" TAG "sem busy\n"); return -16; }
		earc_state = rd32(ctx + OFF_EARC_STATE);
#if TF_OP == 3
		wr8(ctx + OFF_FLAG, 0);
#else
		{
			void (*hmon)(unsigned int, int, int) = (void *)fn_hmon;
			void (*set_state)(unsigned int, int) = (void *)fn_setst;

			if (rd8(ctx + OFF_HALT) != 0) { up(sem); printk("\0014" TAG "halted\n"); return -16; }

			wr8(ctx + OFF_FLAG, (TF_OP == 1) ? 1 : 0);
			/* Re-run HMON with is_earc_en=1 so the driver switches the clock mux. */
			hmon(ctx, 0, 1);
			/* eARC already disconnected: re-mute HMON now that the clock mux is back. */
			if (TF_OP == 2 && earc_state == 0)
				hmon(ctx, 0, 0);
			/* eARC in [CONFIG_DMAC .. NORMAL]: kick a reacquire so the state is not stale. */
			else if (earc_state >= 4 && earc_state <= 7)
				set_state(ctx, 1);
		}
#endif
		up(sem);
	}
#endif

	printk("\0016" TAG "op=%d earc_state=%x ctx=%08x\n", (int)TF_OP, earc_state, ctx);
	return -2; /* -ENOENT: one-shot, never resident. */
}

__attribute__((section(".exit.text"))) void cleanup_module(void) {}

/* struct module template. The Rust loader overwrites these 512 bytes at load time
 * with the live sdp_hdmi.ko template, keeping our name and the init and exit
 * relocation addends. clang emits the two R_ARM_ABS32 relocations from the
 * function pointers below. */
struct tf_this_module {
	unsigned char head[0x0C];
	char name[60];
	unsigned char mid[0xD8 - 0x0C - 60];
	int (*init)(void);
	unsigned char mid2[0x1D8 - 0xD8 - 4];
	void (*exit)(void);
	unsigned char tail[0x200 - 0x1D8 - 4];
};
static struct tf_this_module __this_module
	__attribute__((section(".gnu.linkonce.this_module"), aligned(64), used)) = {
		.name = "tf_hdmi_loop",
		.init = init_module,
		.exit = cleanup_module,
	};

/* The Rust loader overwrites the vermagic value. The padding gives room for any
 * real vermagic and becomes a harmless unknown modinfo token after the loader
 * writes the NUL terminator. */
static const char _vermagic[] __attribute__((section(".modinfo"), used, aligned(1))) =
	"vermagic=0000000000000000000000000000000000000000000000000000000000000000000000000000";
static const char _license[] __attribute__((section(".modinfo"), used, aligned(1))) = "license=GPL";
static const char _name[] __attribute__((section(".modinfo"), used, aligned(1))) = "name=tf_hdmi_loop";
static const char _depends[] __attribute__((section(".modinfo"), used, aligned(1))) = "depends=sdp_hdmi";

/* The ARM module loader needs these section headers so it can size the PLT
 * veneers for far calls. The kernel grows them during load. */
static char _plt[1] __attribute__((section(".plt"), used)) = { 0 };
static char _init_plt[1] __attribute__((section(".init.plt"), used)) = { 0 };
