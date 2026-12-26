//! SlopBoot: load one Linux EFI stub kernel from the boot volume, with an optional initramfs.

#![no_std]
#![no_main]
#![deny(unsafe_op_in_unsafe_fn)]

mod efi;
mod menu;

use core::convert::Infallible;
use core::ffi::c_void;
use core::fmt::Write;
use core::ptr::{from_ref, null_mut};

use efi::{
    File, Firmware, Guid, Handle, Image, LoadFile, Node, Status, System, ABORTED, DEVICE_PATH, END,
    INVALID, IO_ERROR, LOADED_IMAGE, TOO_SMALL, UNSUPPORTED,
};

const CONFIG: &str = "\\slopboot.conf";
const INITRD: &str = "\\initrd.gz";
const KERNEL: &str = "\\vmlinuz";
const INITRD_MAX: u64 = 512 * 1024 * 1024;

/// Linux EFI stub: vendor media device path for the initrd LoadFile2 provider.
#[repr(C)]
struct RamPath {
    vendor: Node,
    linux_id: Guid,
    end: Node,
}

static RAM_PATH: RamPath = RamPath {
    vendor: Node {
        kind: 4,
        subtype: 3,
        length: 20,
    },
    linux_id: Guid(
        0x5568e427,
        0x68fc,
        0x4f3d,
        [0xac, 0x74, 0xca, 0x55, 0x52, 0x31, 0xcc, 0x68],
    ),
    end: END,
};

/// The initramfs file behind a LoadFile2 interface. `protocol` comes first, so the
/// firmware's pointer to it is also a pointer to the whole provider.
#[repr(C)]
struct Provider {
    protocol: LoadFile,
    file: File,
    size: u64,
}

/// `LoadFile2.LoadFile()`, called by the Linux EFI stub.
unsafe extern "efiapi" fn supply(
    this: *mut LoadFile,
    tail: *const Node,
    policy: u8,
    size: *mut u64,
    data: *mut c_void,
) -> Status {
    if this.is_null() || tail.is_null() || size.is_null() {
        return INVALID;
    }
    // SAFETY: only `launch` installs this function, always inside a `Provider`.
    let provider = unsafe { &*this.cast::<Provider>() };
    // SAFETY: the caller passes a device path and a size, both checked for null.
    let (tail, size) = unsafe { (tail.read_unaligned(), &mut *size) };
    if policy != 0 || tail != END {
        return UNSUPPORTED;
    }
    let available = core::mem::replace(size, provider.size);
    if data.is_null() || available < provider.size {
        return TOO_SMALL;
    }
    // SAFETY: the caller's buffer holds `available` bytes, at least `provider.size`.
    let read = provider
        .file
        .seek(0)
        .and_then(|()| unsafe { provider.file.read_raw(size, data) });
    if read.is_err() || *size != provider.size {
        return IO_ERROR;
    }
    0
}

struct Config<'a> {
    title: &'a str,
    initrd: bool,
    live: bool,
    options: &'a [u8],
}

fn printable(text: &[u8]) -> bool {
    text.iter().all(|byte| matches!(byte, b' '..=b'~'))
}

/// Three LF-terminated lines: title, mode, kernel command line.
fn parse(text: &[u8]) -> Option<Config<'_>> {
    let text = text.strip_suffix(b"\n")?;
    let (title, rest) = text.split_at_checked(text.iter().position(|&byte| byte == b'\n')?)?;
    let [b'\n', mode @ (b'0' | b'1' | b'L'), b'\n', options @ ..] = rest else {
        return None;
    };
    if !(1..=63).contains(&title.len())
        || !(1..=2000).contains(&options.len())
        || !printable(title)
        || !printable(options)
    {
        return None;
    }
    Some(Config {
        title: core::str::from_utf8(title).ok()?,
        initrd: *mode != b'0',
        live: *mode == b'L',
        options,
    })
}

fn settings<'a>(root: &File, buffer: &'a mut [u8; 2049]) -> Result<Config<'a>, Status> {
    let file = root.open(CONFIG)?;
    let read = file.read(buffer);
    let (Ok(size), Ok(())) = (read, file.close()) else {
        return Err(IO_ERROR);
    };
    // A full buffer means that the file is over the limit of 2048 bytes.
    if size >= buffer.len() {
        return Err(INVALID);
    }
    buffer.get(..size).and_then(parse).ok_or(INVALID)
}

/// A bounded array. Running out of room is `INVALID`.
struct Buffer<T, const N: usize> {
    items: [T; N],
    used: usize,
}

impl<T: Copy + Default, const N: usize> Buffer<T, N> {
    fn new() -> Self {
        Self {
            items: [T::default(); N],
            used: 0,
        }
    }

    fn extend(&mut self, items: impl IntoIterator<Item = T>) -> Result<(), Status> {
        for item in items {
            *self.items.get_mut(self.used).ok_or(INVALID)? = item;
            self.used += 1;
        }
        Ok(())
    }
}

/// The device path of the kernel on the volume with device path `node`. Preserves the
/// entire firmware device prefix, including USB and CD nodes.
///
/// # Safety
/// `node` must point to a device path from the firmware.
unsafe fn kernel_path(mut node: *const u8) -> Result<Buffer<u8, 4096>, Status> {
    let mut path = Buffer::new();
    loop {
        // SAFETY: a device path has a whole header at every node up to its end node.
        let header = unsafe { node.cast::<Node>().read_unaligned() };
        let length = usize::from(header.length);
        if length < size_of::<Node>() {
            return Err(INVALID);
        }
        if header.kind == END.kind {
            if header != END {
                return Err(UNSUPPORTED);
            }
            break;
        }
        // SAFETY: the node is `length` bytes long and another one follows it.
        unsafe {
            path.extend(core::slice::from_raw_parts(node, length).iter().copied())?;
            node = node.add(length);
        }
    }
    // A media file path node with the NUL-terminated UTF-16 name, then the end node.
    path.extend([4, 4, 4 + 2 * (KERNEL.len() as u8 + 1), 0])?;
    path.extend(KERNEL.bytes().chain([0]).flat_map(|byte| [byte, 0]))?;
    path.extend([END.kind, END.subtype, 4, 0])?;
    Ok(path)
}

/// Boot Linux. Returns only on failure, with `stage` naming the failed step.
fn launch(parent: Handle, firmware: Firmware, stage: &mut &str) -> Result<Infallible, Status> {
    let boot = firmware.boot;
    *stage = "boot volume";
    let image: *mut Image = boot.protocol(parent, &LOADED_IMAGE)?;
    // SAFETY: the firmware returned this interface for the loaded image GUID.
    let volume = unsafe { (*image).device };
    // SAFETY: the firmware returned this interface for the device path GUID.
    let path = unsafe { kernel_path(boot.protocol(volume, &DEVICE_PATH)?) }?;
    let root = File::root(boot, volume)?;

    *stage = CONFIG;
    let mut buffer = [0; 2049];
    let config = settings(&root, &mut buffer)?;
    let mut provider = None;
    if config.initrd {
        *stage = INITRD;
        let file = root.open(INITRD)?;
        let size = file.size().map_err(|_| IO_ERROR)?;
        if !(1..=INITRD_MAX).contains(&size) {
            return Err(IO_ERROR);
        }
        provider = Some(Provider {
            protocol: LoadFile { load: supply },
            file,
            size,
        });
    }
    root.close().map_err(|_| IO_ERROR)?;

    *stage = "boot menu";
    let choice = menu::menu(firmware, config.title, config.live)?;
    let session = match (config.live, choice.graphical) {
        (false, _) => "",
        (true, true) => " slop.live=graphical",
        (true, false) => " slop.live=text",
    };
    let verbose = if choice.verbose { " loglevel=7" } else { "" };
    let mut options = Buffer::<u16, 2048>::new();
    for part in [
        config.options,
        session.as_bytes(),
        verbose.as_bytes(),
        b"\0",
    ] {
        options.extend(part.iter().copied().map(u16::from))?;
    }

    *stage = KERNEL;
    // SAFETY: `kernel_path` ends the path with an end node.
    let kernel = unsafe { boot.load(parent, &path.items) }?;
    let ram_path = from_ref(&RAM_PATH).cast::<Node>();
    // From the whole provider, not its first field: `supply` reads all of it.
    let interface = provider
        .as_ref()
        .map(|provider| from_ref(provider).cast::<LoadFile>());
    let prepared = boot
        .protocol::<Image>(kernel, &LOADED_IMAGE)
        .and_then(|image| {
            // SAFETY: the firmware returned this interface for the loaded image GUID, and
            // the kernel is not running yet.
            unsafe {
                (*image).options = options.items.as_ptr();
                (*image).options_size = (options.used * size_of::<u16>()) as u32;
            }
            let Some(interface) = interface else {
                return Ok(null_mut());
            };
            *stage = "initrd provider";
            // SAFETY: `RAM_PATH` is static. `provider` stays in place until this function
            // returns, which it does not do while the interface is installed.
            unsafe { boot.install(ram_path, interface) }
        });
    let device = match prepared {
        Ok(device) => device,
        Err(status) => {
            boot.unload(kernel);
            return Err(status);
        }
    };

    *stage = "Linux EFI stub";
    // SAFETY: `options` and `provider` outlive the call.
    let status = unsafe { boot.start(kernel) };
    if let Some(interface) = interface {
        if boot.uninstall(device, ram_path, interface).is_err() {
            // Firmware still references our provider: never unload its code.
            firmware
                .console
                .print("SlopBoot: provider cleanup failed. Reset required.\r\n");
            loop {
                let _ = boot.stall(1_000_000);
            }
        }
    }
    Err(if status == 0 { IO_ERROR } else { status })
}

#[no_mangle]
extern "efiapi" fn efi_main(parent: Handle, system: *mut System) -> Status {
    // SAFETY: the firmware calls the entry point with its system table.
    let mut firmware = unsafe { Firmware::new(system) };
    let mut stage = "";
    let Err(status) = launch(parent, firmware, &mut stage);
    if status != ABORTED {
        let _ = write!(
            firmware.console,
            "SlopBoot: failed at {stage} (0x{status:016X})\r\n"
        );
        let _ = firmware.boot.stall(3_000_000);
    }
    status
}

/// A panic is a bug, never input handling. Wait for the firmware watchdog or a reset.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
