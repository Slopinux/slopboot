#ifndef SLOPBOOT_EFI_H
#define SLOPBOOT_EFI_H

/* UEFI 2.10, x64 ABI. Omitted protocol members occupy one pointer slot. */
typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef unsigned long long u64;
typedef u64 Status;
typedef void *Handle;
typedef struct { u32 a; u16 b, c; u8 d[8]; } Guid;
typedef struct { u8 type, subtype; u16 length; } Node;
typedef struct { u16 scan, character; } Key;
typedef struct Input Input;
typedef struct Output Output;
typedef struct File File;
typedef struct Fs Fs;
typedef struct System System;
typedef struct LoadFile LoadFile;

#define ERROR(n) ((1ULL << 63) | (n))
#define INVALID ERROR(2)
#define UNSUPPORTED ERROR(3)
#define TOO_SMALL ERROR(5)
#define NOT_READY ERROR(6)
#define IO_ERROR ERROR(7)
#define ABORTED ERROR(21)
#define OFFSET(s, m) __builtin_offsetof(s, m)

struct Input {
    void *reset;
    Status (*key)(Input *, Key *);
};
struct Output {
    void *reset;
    Status (*print)(Output *, const u16 *);
    void *skip[3];
    Status (*color)(Output *, u64);
    Status (*clear)(Output *);
};
struct File {
    u64 revision;
    Status (*open)(File *, File **, const u16 *, u64, u64);
    Status (*close)(File *);
    void *remove;
    Status (*read)(File *, u64 *, void *);
    void *write;
    Status (*position)(File *, u64 *);
    Status (*seek)(File *, u64);
};
struct Fs {
    u64 revision;
    Status (*root)(Fs *, File **);
};
struct LoadFile {
    Status (*load)(LoadFile *, Node *, u8, u64 *, void *);
};
typedef struct {
    u32 revision;
    Handle parent;
    System *system;
    Handle device;
    Node *file;
    void *reserved;
    u32 options_size;
    u16 *options;
} Image;
typedef struct {
    u8 header[24];
    void *skip0[16];
    Status (*protocol)(Handle, const Guid *, void **);
    void *skip1[5];
    Status (*load)(u8, Handle, Node *, void *, u64, Handle *);
    Status (*start)(Handle, u64 *, u16 **);
    void *exit;
    Status (*unload)(Handle);
    void *skip2[2];
    Status (*stall)(u64);
    Status (*watchdog)(u64, u64, u64, u16 *);
    void *skip3[7];
    Status (*locate)(const Guid *, void *, void **);
    Status (*install)(Handle *, ...);
    Status (*uninstall)(Handle, ...);
} Boot;
struct System {
    u8 header[24];
    u16 *vendor;
    u32 revision;
    Handle keyboard;
    Input *in;
    Handle display;
    Output *out;
    Handle error_handle;
    Output *err;
    void *runtime;
    Boot *boot;
};
_Static_assert(OFFSET(System, boot) == 96 && OFFSET(Boot, load) == 200 &&
               OFFSET(Boot, install) == 328 && OFFSET(Image, options) == 56,
               "UEFI x64 layout");

typedef struct { u8 live, graphical, verbose; } Selection;
Status menu(System *, const u16 *, Selection *);
#endif
