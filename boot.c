#include "efi.h"

static const Guid loaded = {0x5b1b31a1,0x9562,0x11d2,{0x8e,0x3f,0,0xa0,0xc9,0x69,0x72,0x3b}};
static const Guid filesystem = {0x964e5b22,0x6459,0x11d2,{0x8e,0x39,0,0xa0,0xc9,0x69,0x72,0x3b}};
static const Guid device_path = {0x09576e91,0x6d3f,0x11d2,{0x8e,0x39,0,0xa0,0xc9,0x69,0x72,0x3b}};
static const Guid load_file2 = {0x4006c0c1,0xfcb3,0x403e,{0x99,0x6d,0x4a,0x6c,0x87,0x24,0xe0,0x6d}};
/* Linux EFI stub: vendor media device path for the initrd LoadFile2 provider. */
static struct { Node vendor; Guid linux_id; Node end; } ram_path = {
    {4, 3, 20}, {0x5568e427,0x68fc,0x4f3d,{0xac,0x74,0xca,0x55,0x52,0x31,0xcc,0x68}},
    {127, 255, 4}
};
static File *ram;
static u64 ram_size;
static u16 title[64], options[2048];
static u8 config[2049], path[4096];

static Status supply(LoadFile *self, Node *tail, u8 policy, u64 *size, void *data)
{
    if (!self || !tail || !size)
        return INVALID;
    if (policy || tail->type != 127 || tail->subtype != 255 || tail->length != 4)
        return UNSUPPORTED;
    if (!data || *size < ram_size) {
        *size = ram_size;
        return TOO_SMALL;
    }
    *size = ram_size;
    if (ram->seek(ram, 0) || ram->read(ram, size, data) || *size != ram_size)
        return IO_ERROR;
    return 0;
}
static LoadFile provider = {supply};

static Status settings(File *root, u8 *initrd, u32 *length)
{
    File *file;
    Status rc = root->open(root, &file, u"\\slopboot.conf", 1, 0);
    if (rc)
        return rc;
    u64 n = sizeof config;
    rc = file->read(file, &n, config);
    if (file->close(file) || rc)
        return IO_ERROR;
    if (n < 6 || n >= sizeof config || config[n-1] != '\n')
        return INVALID;
    u32 i = 0;
    while (i < n && config[i] != '\n') {
        if (i >= 63 || config[i] < 32 || config[i] > 126)
            return INVALID;
        title[i] = config[i];
        ++i;
    }
    if (!i || i + 4 >= n || config[i+2] != '\n' ||
        (config[i+1] != '0' && config[i+1] != '1' && config[i+1] != 'L'))
        return INVALID;
    *initrd = config[i+1] != '0' ? config[i+1] : 0;
    *length = 0;
    for (i += 3; i < n-1; ++i) {
        if (config[i] < 32 || config[i] > 126 || *length >= 2000)
            return INVALID;
        options[(*length)++] = config[i];
    }
    return 0;
}

/* Preserve the entire firmware device prefix, including USB and CD nodes. */
static Status kernel_path(const u8 *src)
{
    static const u16 name[] = u"\\vmlinuz";
    u32 used = 0;
    for (;;) {
        u32 n = src[2] | ((u32)src[3] << 8);
        if (n < 4 || n > sizeof path - used - sizeof name - 8)
            return INVALID;
        if (src[0] == 127) {
            if (src[1] != 255 || n != 4)
                return UNSUPPORTED;
            break;
        }
        for (u32 j = 0; j < n; ++j)
            path[used++] = src[j];
        src += n;
    }
    path[used++] = 4;
    path[used++] = 4;
    path[used++] = 4 + sizeof name;
    path[used++] = 0;
    for (u32 i = 0; i < sizeof name; ++i)
        path[used++] = ((const u8 *)name)[i];
    for (u32 i = 0; i < 4; ++i)
        path[used++] = src[i];
    return 0;
}

static Status launch(Handle parent, System *st, const u16 **stage)
{
    Boot *bs = st->boot;
    void *p;
    *stage = u"boot volume";
    Status rc = bs->protocol(parent, &loaded, &p);
    if (rc)
        return rc;
    Handle volume = ((Image *)p)->device;
    if ((rc = bs->protocol(volume, &device_path, &p)) || (rc = kernel_path(p)) ||
        (rc = bs->protocol(volume, &filesystem, &p)))
        return rc;
    Fs *fs = p;
    File *root;
    if ((rc = fs->root(fs, &root)))
        return rc;
    u8 initrd = 0;
    u32 len = 0;
    *stage = u"\\slopboot.conf";
    rc = settings(root, &initrd, &len);
    if (!rc && initrd) {
        *stage = u"\\initrd.gz";
        File *file;
        rc = root->open(root, &file, u"\\initrd.gz", 1, 0);
        if (!rc)
            ram = file;
        if (!rc && (ram->seek(ram, ~0ULL) || ram->position(ram, &ram_size) ||
                    !ram_size || ram_size > 512ULL * 1024 * 1024))
            rc = IO_ERROR;
    }
    if (root->close(root) && !rc)
        rc = IO_ERROR;
    if (rc)
        return rc;
    *stage = u"boot menu";
    Selection choice = {.live = initrd == 'L'};
    if ((rc = menu(st, title, &choice)))
        return rc;
    const u16 *extra[] = {
        choice.live ? (choice.graphical ? u" slop.live=graphical" : u" slop.live=text") : u"",
        choice.verbose ? u" loglevel=7" : u""
    };
    for (u32 j = 0; j < 2; ++j) {
        for (u32 i = 0; extra[j][i]; ++i) {
            if (len + 1 >= sizeof options / sizeof *options)
                return INVALID;
            options[len++] = extra[j][i];
        }
    }
    *stage = u"\\vmlinuz";
    Handle kernel = 0, device = 0;
    if ((rc = bs->load(0, parent, (Node *)path, 0, 0, &kernel)))
        return rc;
    rc = bs->protocol(kernel, &loaded, &p);
    if (!rc) {
        Image *image = p;
        image->options = options;
        image->options_size = (len + 1) * sizeof(u16);
        if (initrd) {
            *stage = u"initrd provider";
            rc = bs->install(&device, &device_path, &ram_path, &load_file2, &provider, (void *)0);
        }
    }
    if (rc) {
        bs->unload(kernel);
        return rc;
    }
    *stage = u"Linux EFI stub";
    rc = bs->start(kernel, 0, 0);
    if (initrd && bs->uninstall(device, &device_path, &ram_path, &load_file2, &provider, (void *)0)) {
        /* Firmware still references our provider: never unload its code. */
        st->out->print(st->out, u"SlopBoot: provider cleanup failed. Reset required.\r\n");
        for (;;)
            bs->stall(1000000);
    }
    return rc ? rc : IO_ERROR;
}

Status efi_main(Handle parent, System *st)
{
    const u16 *stage;
    Status rc = launch(parent, st, &stage);
    if (ram)
        ram->close(ram);
    if (rc != ABORTED) {
        u16 code[] = u" (0x0000000000000000)\r\n";
        for (u32 i = 0; i < 16; ++i)
            code[4+i] = u"0123456789ABCDEF"[(rc >> (60 - 4*i)) & 15];
        st->out->print(st->out, u"SlopBoot: failed at ");
        st->out->print(st->out, stage);
        st->out->print(st->out, code);
        st->boot->stall(3000000);
    }
    return rc;
}
