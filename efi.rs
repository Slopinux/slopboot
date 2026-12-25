//! UEFI 2.10, x64 ABI. Protocol members SlopBoot does not use are `usize` slots.
//!
//! The wrappers keep raw pointers, because the firmware owns and may change what they
//! point to. SlopBoot only builds them from pointers the firmware handed out.

use core::ffi::c_void;
use core::fmt;
use core::mem::{offset_of, ManuallyDrop};
use core::ptr::{null, null_mut};

pub type Status = u64;
pub type Handle = *mut c_void;

const ERROR: Status = 1 << 63;
pub const INVALID: Status = ERROR | 2;
pub const UNSUPPORTED: Status = ERROR | 3;
pub const TOO_SMALL: Status = ERROR | 5;
pub const NOT_READY: Status = ERROR | 6;
pub const IO_ERROR: Status = ERROR | 7;
pub const ABORTED: Status = ERROR | 21;

fn check(status: Status) -> Result<(), Status> {
    if status == 0 {
        Ok(())
    } else {
        Err(status)
    }
}

#[repr(C)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

pub const LOADED_IMAGE: Guid = Guid(
    0x5b1b31a1,
    0x9562,
    0x11d2,
    [0x8e, 0x3f, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);
pub const FILESYSTEM: Guid = Guid(
    0x964e5b22,
    0x6459,
    0x11d2,
    [0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);
pub const DEVICE_PATH: Guid = Guid(
    0x09576e91,
    0x6d3f,
    0x11d2,
    [0x8e, 0x39, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
);
pub const LOAD_FILE2: Guid = Guid(
    0x4006c0c1,
    0xfcb3,
    0x403e,
    [0x99, 0x6d, 0x4a, 0x6c, 0x87, 0x24, 0xe0, 0x6d],
);
pub const GRAPHICS: Guid = Guid(
    0x9042a9de,
    0x23dc,
    0x4a38,
    [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a],
);

/// Header of a device path node.
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Node {
    pub kind: u8,
    pub subtype: u8,
    pub length: u16,
}

pub const END: Node = Node {
    kind: 127,
    subtype: 255,
    length: 4,
};

#[repr(C)]
#[derive(Default)]
pub struct Key {
    pub scan: u16,
    pub character: u16,
}

#[repr(C)]
struct Input {
    reset: usize,
    key: unsafe extern "efiapi" fn(*mut Input, *mut Key) -> Status,
}

#[repr(C)]
struct Output {
    reset: usize,
    print: unsafe extern "efiapi" fn(*mut Output, *const u16) -> Status,
    skip: [usize; 3],
    color: unsafe extern "efiapi" fn(*mut Output, u64) -> Status,
    clear: unsafe extern "efiapi" fn(*mut Output) -> Status,
}

#[repr(C)]
struct FileProtocol {
    revision: u64,
    open: unsafe extern "efiapi" fn(
        *mut FileProtocol,
        *mut *mut FileProtocol,
        *const u16,
        u64,
        u64,
    ) -> Status,
    close: unsafe extern "efiapi" fn(*mut FileProtocol) -> Status,
    remove: usize,
    read: unsafe extern "efiapi" fn(*mut FileProtocol, *mut u64, *mut c_void) -> Status,
    write: usize,
    position: unsafe extern "efiapi" fn(*mut FileProtocol, *mut u64) -> Status,
    seek: unsafe extern "efiapi" fn(*mut FileProtocol, u64) -> Status,
}

#[repr(C)]
struct Filesystem {
    revision: u64,
    root: unsafe extern "efiapi" fn(*mut Filesystem, *mut *mut FileProtocol) -> Status,
}

#[repr(C)]
pub struct LoadFile {
    pub load:
        unsafe extern "efiapi" fn(*mut LoadFile, *const Node, u8, *mut u64, *mut c_void) -> Status,
}

#[repr(C)]
pub struct Image {
    revision: u32,
    parent: Handle,
    system: *mut System,
    pub device: Handle,
    file: *mut Node,
    reserved: usize,
    pub options_size: u32,
    pub options: *const u16,
}

/// The two `protocol interfaces` calls are variadic in C. SlopBoot always passes two
/// pairs and the terminating null, and on x64 the calling convention is the same.
#[repr(C)]
struct BootServices {
    header: [u8; 24],
    skip0: [usize; 16],
    protocol: unsafe extern "efiapi" fn(Handle, *const Guid, *mut *mut c_void) -> Status,
    skip1: [usize; 5],
    load: unsafe extern "efiapi" fn(
        u8,
        Handle,
        *const Node,
        *const c_void,
        u64,
        *mut Handle,
    ) -> Status,
    start: unsafe extern "efiapi" fn(Handle, *mut u64, *mut *mut u16) -> Status,
    exit: usize,
    unload: unsafe extern "efiapi" fn(Handle) -> Status,
    skip2: [usize; 2],
    stall: unsafe extern "efiapi" fn(u64) -> Status,
    skip3: [usize; 8],
    locate: unsafe extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status,
    install: unsafe extern "efiapi" fn(
        *mut Handle,
        *const Guid,
        *const c_void,
        *const Guid,
        *const c_void,
        *const c_void,
    ) -> Status,
    uninstall: unsafe extern "efiapi" fn(
        Handle,
        *const Guid,
        *const c_void,
        *const Guid,
        *const c_void,
        *const c_void,
    ) -> Status,
}

#[repr(C)]
pub struct System {
    header: [u8; 24],
    vendor: *mut u16,
    revision: u32,
    keyboard: Handle,
    input: *mut Input,
    display: Handle,
    output: *mut Output,
    error_handle: Handle,
    error: *mut Output,
    runtime: usize,
    boot: *mut BootServices,
}

const _: () = assert!(
    offset_of!(System, boot) == 96
        && offset_of!(BootServices, load) == 200
        && offset_of!(BootServices, stall) == 248
        && offset_of!(BootServices, locate) == 320
        && offset_of!(BootServices, install) == 328
        && offset_of!(Image, options) == 56,
    "UEFI x64 layout"
);

/// Widen ASCII to NUL-terminated UTF-16, cut to fit.
fn wide<const N: usize>(text: &[u8]) -> [u16; N] {
    let mut buffer = [0; N];
    for (to, from) in buffer.iter_mut().take(N - 1).zip(text) {
        *to = u16::from(*from);
    }
    buffer
}

#[derive(Clone, Copy)]
pub struct Firmware {
    pub console: Console,
    pub keyboard: Keyboard,
    pub boot: Boot,
}

impl Firmware {
    /// # Safety
    /// `system` must be the system table given to the entry point, with boot services active.
    pub unsafe fn new(system: *const System) -> Self {
        // SAFETY: the caller passes the firmware's valid table.
        let system = unsafe { &*system };
        Self {
            console: Console(system.output),
            keyboard: Keyboard(system.input),
            boot: Boot(system.boot),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Console(*mut Output);

// Output errors are ignored: there is nowhere else to report them.
impl Console {
    /// Print ASCII text.
    pub fn print(self, text: &str) {
        for chunk in text.as_bytes().chunks(63) {
            // SAFETY: the firmware's console, and `wide` terminates the string.
            unsafe { ((*self.0).print)(self.0, wide::<64>(chunk).as_ptr()) };
        }
    }

    pub fn color(self, attribute: u64) {
        // SAFETY: the firmware's console.
        unsafe { ((*self.0).color)(self.0, attribute) };
    }

    pub fn clear(self) {
        // SAFETY: the firmware's console.
        unsafe { ((*self.0).clear)(self.0) };
    }
}

impl fmt::Write for Console {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.print(text);
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Keyboard(*mut Input);

impl Keyboard {
    /// The next key, or `NOT_READY` without waiting for one.
    pub fn key(self) -> Result<Key, Status> {
        if self.0.is_null() {
            return Err(UNSUPPORTED);
        }
        let mut key = Key::default();
        // SAFETY: the firmware's console input, checked above.
        check(unsafe { ((*self.0).key)(self.0, &mut key) })?;
        Ok(key)
    }
}

/// The firmware checks the handles passed to it, so a stale one is an error, not a fault.
#[derive(Clone, Copy)]
pub struct Boot(*mut BootServices);

impl Boot {
    /// `T` must be the interface type that `id` stands for.
    pub fn protocol<T>(self, handle: Handle, id: &Guid) -> Result<*mut T, Status> {
        let mut interface = null_mut();
        // SAFETY: boot services are active and both pointers are valid for the call.
        check(unsafe { ((*self.0).protocol)(handle, id, &mut interface) })?;
        Ok(interface.cast())
    }

    /// Like `protocol`, from whichever handle has it.
    pub fn locate<T>(self, id: &Guid) -> Result<*mut T, Status> {
        let mut interface = null_mut();
        // SAFETY: as in `protocol`.
        check(unsafe { ((*self.0).locate)(id, null_mut(), &mut interface) })?;
        Ok(interface.cast())
    }

    pub fn stall(self, microseconds: u64) -> Result<(), Status> {
        // SAFETY: boot services are active.
        check(unsafe { ((*self.0).stall)(microseconds) })
    }

    /// # Safety
    /// `path` must hold a complete device path.
    pub unsafe fn load(self, parent: Handle, path: &[u8]) -> Result<Handle, Status> {
        let mut image = null_mut();
        // SAFETY: the caller vouches for `path`; no source buffer is passed.
        check(unsafe { ((*self.0).load)(0, parent, path.as_ptr().cast(), null(), 0, &mut image) })?;
        Ok(image)
    }

    /// # Safety
    /// Everything `image` was given (options, protocols) must stay valid until this returns.
    pub unsafe fn start(self, image: Handle) -> Status {
        // SAFETY: the exit data pointers are optional.
        unsafe { ((*self.0).start)(image, null_mut(), null_mut()) }
    }

    /// Only for an image that has not been started.
    pub fn unload(self, image: Handle) {
        // SAFETY: boot services are active. A failure leaves nothing else to do.
        unsafe { ((*self.0).unload)(image) };
    }

    /// Publish a LoadFile2 provider under `path` on a new handle.
    ///
    /// # Safety
    /// `path` must start a complete device path. Both must stay valid and in place until
    /// `uninstall` succeeds.
    pub unsafe fn install(
        self,
        path: *const Node,
        provider: *const LoadFile,
    ) -> Result<Handle, Status> {
        let mut handle = null_mut();
        // SAFETY: the caller vouches for both interfaces.
        check(unsafe {
            ((*self.0).install)(
                &mut handle,
                &DEVICE_PATH,
                path.cast(),
                &LOAD_FILE2,
                provider.cast(),
                null(),
            )
        })?;
        Ok(handle)
    }

    /// Undo `install`, with the same arguments.
    pub fn uninstall(
        self,
        handle: Handle,
        path: *const Node,
        provider: *const LoadFile,
    ) -> Result<(), Status> {
        // SAFETY: the firmware only compares the interface pointers with the installed ones.
        check(unsafe {
            ((*self.0).uninstall)(
                handle,
                &DEVICE_PATH,
                path.cast(),
                &LOAD_FILE2,
                provider.cast(),
                null(),
            )
        })
    }
}

/// An open file or directory, closed when dropped.
pub struct File(*mut FileProtocol);

impl File {
    /// The root directory of a volume.
    pub fn root(boot: Boot, volume: Handle) -> Result<Self, Status> {
        let filesystem: *mut Filesystem = boot.protocol(volume, &FILESYSTEM)?;
        let mut root = null_mut();
        // SAFETY: the firmware returned this interface for the filesystem GUID.
        check(unsafe { ((*filesystem).root)(filesystem, &mut root) })?;
        Ok(Self(root))
    }

    /// Open `name` (ASCII, at most 31 characters) for reading.
    pub fn open(&self, name: &str) -> Result<Self, Status> {
        let mut file = null_mut();
        // SAFETY: `self` is open and `wide` terminates the name.
        check(unsafe {
            ((*self.0).open)(
                self.0,
                &mut file,
                wide::<32>(name.as_bytes()).as_ptr(),
                1,
                0,
            )
        })?;
        Ok(Self(file))
    }

    /// Read up to `size` bytes and set `size` to the number read.
    ///
    /// # Safety
    /// `data` must be valid for writing `size` bytes.
    pub unsafe fn read_raw(&self, size: &mut u64, data: *mut c_void) -> Result<(), Status> {
        // SAFETY: `self` is open and the caller vouches for the buffer.
        check(unsafe { ((*self.0).read)(self.0, size, data) })
    }

    pub fn read(&self, buffer: &mut [u8]) -> Result<usize, Status> {
        let mut size = buffer.len() as u64;
        // SAFETY: `buffer` is writable for `size` bytes.
        unsafe { self.read_raw(&mut size, buffer.as_mut_ptr().cast()) }?;
        Ok(size as usize)
    }

    pub fn seek(&self, position: u64) -> Result<(), Status> {
        // SAFETY: `self` is open.
        check(unsafe { ((*self.0).seek)(self.0, position) })
    }

    /// The file size. Leaves the position at the end.
    pub fn size(&self) -> Result<u64, Status> {
        self.seek(u64::MAX)?;
        let mut size = 0;
        // SAFETY: `self` is open.
        check(unsafe { ((*self.0).position)(self.0, &mut size) })?;
        Ok(size)
    }

    /// Close and report the result, which dropping ignores.
    pub fn close(self) -> Result<(), Status> {
        let file = ManuallyDrop::new(self);
        // SAFETY: the file is open, and `ManuallyDrop` prevents a second close.
        check(unsafe { ((*file.0).close)(file.0) })
    }
}

impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: the file is open and not used again.
        unsafe { ((*self.0).close)(self.0) };
    }
}

#[repr(C)]
pub struct Graphics {
    skip: [usize; 2],
    blit: unsafe extern "efiapi" fn(
        *mut Graphics,
        *mut u32,
        u32,
        u64,
        u64,
        u64,
        u64,
        u64,
        u64,
        u64,
    ) -> Status,
    mode: *const Mode,
}

#[repr(C)]
struct Mode {
    max: u32,
    current: u32,
    info: *const Info,
}

#[repr(C)]
struct Info {
    version: u32,
    width: u32,
    height: u32,
}

/// The first graphics output, if there is one with a mode set.
#[derive(Clone, Copy)]
pub struct Screen {
    graphics: *mut Graphics,
    pub width: u32,
    pub height: u32,
}

impl Screen {
    pub fn new(boot: Boot) -> Option<Self> {
        let graphics: *mut Graphics = boot.locate(&GRAPHICS).ok()?;
        // SAFETY: the firmware returned this interface for the graphics GUID, and its
        // mode pointers are either null or valid.
        let info = unsafe { (*graphics).mode.as_ref()?.info.as_ref()? };
        Some(Self {
            graphics,
            width: info.width,
            height: info.height,
        })
    }

    /// Fill a rectangle, whatever the framebuffer format and stride. `color` is 0xRRGGBB.
    pub fn fill(
        self,
        mut color: u32,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    ) -> Result<(), Status> {
        // SAFETY: operation 0 reads one pixel from `color`. The firmware checks the area.
        check(unsafe {
            ((*self.graphics).blit)(
                self.graphics,
                &mut color,
                0,
                0,
                0,
                x.into(),
                y.into(),
                width.into(),
                height.into(),
                0,
            )
        })
    }
}
