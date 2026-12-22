#include "efi.h"

/* Use GOP's fill operation, independent of framebuffer format and stride.
   Firmware text remains usable on a serial-only machine. */
typedef struct { u32 version, width, height; } Info;
typedef struct { u32 max, current; Info *info; } Mode;
typedef struct Graphics Graphics;
struct Graphics {
    void *query, *set;
    Status (*blit)(Graphics *, u32 *, u32, u64, u64, u64, u64, u64, u64, u64);
    Mode *mode;
};

static void logo(Boot *bs)
{
    static const Guid gop = {0x9042a9de,0x23dc,0x4a38,{0x96,0xfb,0x7a,0xde,0xd0,0x80,0x51,0x6a}};
    static const u16 rows[] = {
        0x0180, 0x03c0, 0x07e0, 0x0ff0, 0x1ff8, 0x3ffc, 0x7ffe, 0x7ffe,
        0xe7e7, 0xe7e7, 0xffff, 0xf81f, 0x7c3e, 0x7ffe, 0x3ffc, 0x0ff0
    };
    void *p;
    if (bs->locate(&gop, 0, &p))
        return;
    Graphics *g = p;
    if (!g->mode || !g->mode->info)
        return;
    Info *info = g->mode->info;
    if (info->width < 640 || info->height < 400)
        return;
    u32 scale = info->height / 96;
    if (scale > info->width / 64)
        scale = info->width / 64;
    u32 x = (info->width - 16 * scale) / 2;
    u32 y = info->height / 2;
    u32 green = 0x75ee76;
    for (u32 r = 0; r < 16; ++r)
        for (u32 c = 0; c < 16; ++c)
            if ((rows[r] & (0x8000 >> c)) &&
                g->blit(g, &green, 0, 0, 0, x+c*scale, y+r*scale, scale, scale, 0))
                return;
}

Status menu(System *st, const u16 *title, Selection *choice)
{
    Output *out = st->out;
    Boot *bs = st->boot;
    out->color(out, 7);
    out->clear(out);
    out->color(out, 10);
    out->print(out, u"\r\n    SlopBoot  /  ");
    out->print(out, title);
    out->color(out, 7);
    if (choice->live) {
        out->print(out, u"\r\n\r\n    [G] Graphical desktop with terminal\r\n");
        out->color(out, 10);
        out->print(out, u"    [T] Text console (default)\r\n");
        out->color(out, 7);
        out->print(out, u"\r\n    [Enter] Text    [V] Verbose text    [Esc] Return to firmware\r\n");
    } else {
        out->print(out, u"\r\n\r\n    [Enter] Boot now    [V] Verbose    [Esc] Return to firmware\r\n");
    }
    logo(bs);
    out->print(out, choice->live ? u"\r\n    Starting automatically in 8 seconds...\r\n" :
                                  u"\r\n    Starting automatically in 2 seconds...\r\n");
    for (u32 i = 0; i < (choice->live ? 160u : 40u); ++i) {
        Key key;
        Status rc = st->in ? st->in->key(st->in, &key) : UNSUPPORTED;
        if (!rc) {
            if (key.scan == 23 || key.character == 27)
                return ABORTED;
            if (key.character == 'v' || key.character == 'V') {
                choice->verbose = 1;
                break;
            }
            if (choice->live && (key.character == 'g' || key.character == 'G')) {
                choice->graphical = 1;
                break;
            }
            if (choice->live && (key.character == 't' || key.character == 'T'))
                break;
            if (key.character == '\r')
                break;
        } else if (rc != NOT_READY) {
            break;
        }
        if (bs->stall(50000))
            break;
    }
    if (choice->live)
        out->print(out, choice->graphical ? u"    Graphical desktop\r\n" : u"    Text console\r\n");
    out->print(out, choice->verbose ? u"    Loading Linux (verbose)...\r\n" :
                               u"    Loading Linux...\r\n");
    return 0;
}
