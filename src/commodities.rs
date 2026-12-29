//! Commodities (feature `commodities`): a broker in the Exchange program's
//! list, with hot keys.
//!
//! [`Broker::new`] registers the calling task as a commodity; it starts
//! inactive, so hot keys can be added first ([`Broker::hot_key`]) and then
//! [`Broker::activate`] turns it on. [`Broker::next`] gives what arrived,
//! copied and replied: a hot key by its id, or a command from Exchange
//! (or from [`command`], another program's way to send one). The program
//! acts on the commands itself: on [`Event::Disable`] and
//! [`Event::Enable`] it calls `activate`, on [`Event::Kill`] it ends.
//! Dropping the broker removes it and all its hot keys.
//!
//! ```ignore
//! let broker = Broker::new(&BrokerSpec { name: "MyProg", title: "My program", description: "Does things", ..Default::default() })?;
//! broker.hot_key("ctrl alt m", 1)?;
//! broker.activate(true);
//! loop {
//!     let got = Cancel::wait(broker.signal_mask());
//!     if got & Cancel::MASK != 0 { break; }
//!     while let Some(event) = broker.next() {
//!         match event {
//!             Event::HotKey(1) => { /* ... */ }
//!             Event::Disable => broker.activate(false),
//!             Event::Enable => broker.activate(true),
//!             Event::Kill => return Ok(()),
//!             _ => {}
//!         }
//!     }
//! }
//! ```
//!
//! A hot key is swallowed: the key press does not reach the active
//! window. Not wrapped: custom objects, translation into other input
//! events, signal objects, input expressions, the broker list.

use core::marker::PhantomData;

use crate::cstr::c_copy;
use crate::error::{AmigaError, Result};
use crate::port::AmigaMsgPort;
use crate::sys::{self, CommoditiesIFace, MsgPort, APTR};

crate::iface::iface!(iface, CommoditiesIFace, ICommodities, b"commodities.library\0", b"main\0", 37);

/// struct NewBroker (libraries/commodities.h, packed to 2 bytes;
/// tests/layout/commodities.c).
#[repr(C, packed(2))]
struct NewBroker {
    version: i8,
    name: *const u8,
    title: *const u8,
    descr: *const u8,
    unique: u16,
    flags: u16,
    pri: i8,
    port: *mut MsgPort,
    reserved_channel: i16,
}
#[cfg(target_pointer_width = "32")]
const _: () = assert!(core::mem::size_of::<NewBroker>() == 26);

// libraries/commodities.h (tests/layout/commodities.c).
const NB_VERSION: i8 = 5;
const NBU_UNIQUE: u16 = 1;
const NBU_NOTIFY: u16 = 2;
const COF_SHOW_HIDE: u16 = 1 << 2;
const CX_FILTER: u32 = 1;
const CX_SEND: u32 = 3;
const CX_TRANSLATE: u32 = 5;
const CXM_IEVENT: u32 = 1 << 5;
const CXM_COMMAND: u32 = 1 << 6;
const CXCMD_DISABLE: i32 = 15;
const CXCMD_ENABLE: i32 = 17;
const CXCMD_APPEAR: i32 = 19;
const CXCMD_DISAPPEAR: i32 = 21;
const CXCMD_KILL: i32 = 23;
const CXCMD_UNIQUE: i32 = 25;
const CXCMD_LIST_CHG: i32 = 27;
const CBERR_DUP: i32 = 2;
const CMDE_OK: i32 = 0;
const CMDE_NOBROKER: i32 = -1;
const CMDE_NOMEM: i32 = -3;
const COERR_BADFILTER: i32 = 4;

/// What a new broker is.
#[derive(Clone, Copy, Debug, Default)]
pub struct BrokerSpec<'a> {
    /// The name in Exchange's list, and what [`command`] finds it by (23
    /// characters are kept).
    pub name: &'a str,
    /// A line shown in Exchange (39 characters are kept).
    pub title: &'a str,
    /// A second line shown in Exchange (39 characters are kept).
    pub description: &'a str,
    /// Allow a second broker of this name. By default a second one is
    /// refused with [`AmigaError::Exists`] and the first is told
    /// ([`Event::Unique`]), which is how a commodity runs only once.
    pub duplicates: bool,
    /// The program has a window: Exchange enables its Show and Hide
    /// buttons ([`Event::Appear`], [`Event::Disappear`]).
    pub show_hide: bool,
    /// The broker's place in the input chain, -128..127; 0 unless the
    /// user says otherwise (the CX_PRIORITY tool type).
    pub priority: i8,
}

/// What arrived at a broker's port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A hot key was pressed: the id given to [`Broker::hot_key`].
    HotKey(i32),
    /// Exchange's Inactive: call `activate(false)`.
    Disable,
    /// Exchange's Active: call `activate(true)`.
    Enable,
    /// Exchange's Show: open the window.
    Appear,
    /// Exchange's Hide: close the window.
    Disappear,
    /// Exchange's Remove: end the program.
    Kill,
    /// Another program tried to make a broker of this name (the user
    /// started the commodity again: usually treated as Appear).
    Unique,
    /// The list of brokers changed.
    ListChanged,
    /// Anything else: the message's type and id.
    Other { kind: u32, id: i32 },
}

/// A command for a broker, as Exchange's buttons send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Disable,
    Enable,
    Appear,
    Disappear,
    Kill,
}

/// Send `what` to the broker named `name` (BrokerCommand).
/// `Ok(false)`: there is no such broker.
pub fn command(name: &str, what: Command) -> Result<bool> {
    let i = iface()?;
    let named = c_copy(name.as_bytes())?;
    let id = match what {
        Command::Disable => CXCMD_DISABLE,
        Command::Enable => CXCMD_ENABLE,
        Command::Appear => CXCMD_APPEAR,
        Command::Disappear => CXCMD_DISAPPEAR,
        Command::Kill => CXCMD_KILL,
    };
    // SAFETY: an open interface and a NUL-terminated name.
    match unsafe { ((*i).BrokerCommand)(i, named.as_ptr(), id) } {
        CMDE_OK => Ok(true),
        CMDE_NOBROKER => Ok(false),
        CMDE_NOMEM => Err(AmigaError::AllocationFailed),
        _ => Err(AmigaError::NullPointer),
    }
}

/// A commodity broker of the calling task; removed on drop.
pub struct Broker {
    i: *mut CommoditiesIFace,
    broker: *mut APTR,
    // Dropped after the broker is deleted (see Drop).
    port: AmigaMsgPort,
    _t: crate::track::Tracked,
    _not_send: PhantomData<*mut ()>,
}

/// Delete a registered broker (the panic path; see `crate::track`).
unsafe fn release_broker(broker: usize, i: usize) {
    let i = i as *mut CommoditiesIFace;
    // SAFETY: the registry calls this once, for a broker not yet deleted,
    // with the interface it was made through.
    unsafe { ((*i).DeleteCxObjAll)(i, broker as *mut APTR) }
}

impl Broker {
    /// CxBroker. The broker starts inactive.
    #[track_caller]
    pub fn new(spec: &BrokerSpec<'_>) -> Result<Self> {
        if spec.name.is_empty() {
            return Err(AmigaError::InvalidArgument("a broker needs a name"));
        }
        let i = iface()?;
        let name = c_copy(spec.name.as_bytes())?;
        let title = c_copy(spec.title.as_bytes())?;
        let descr = c_copy(spec.description.as_bytes())?;
        let port = AmigaMsgPort::new()?;
        let new_broker = NewBroker {
            version: NB_VERSION,
            name: name.as_ptr(),
            title: title.as_ptr(),
            descr: descr.as_ptr(),
            unique: if spec.duplicates { 0 } else { NBU_UNIQUE | NBU_NOTIFY },
            flags: if spec.show_hide { COF_SHOW_HIDE } else { 0 },
            pri: spec.priority,
            port: port.as_ptr(),
            reserved_channel: 0,
        };
        let mut error = 0i32;
        // SAFETY: an open interface; a filled NewBroker whose strings are
        // copied by the call (commodities.doc, CxBroker) and whose port
        // lives as long as the broker (a field of Self, freed after it).
        let broker = unsafe { ((*i).CxBroker)(i, &new_broker as *const NewBroker as *const sys::NewBroker, &mut error) };
        if broker.is_null() {
            return Err(match error {
                CBERR_DUP => AmigaError::Exists,
                _ => AmigaError::AllocationFailed,
            });
        }
        let t = crate::track::register_bound("commodity broker", broker as usize, i as usize, release_broker);
        Ok(Self { i, broker, port, _t: t, _not_send: PhantomData })
    }

    /// Add a hot key: `description` as the user writes it in a tool type
    /// ("ctrl alt h", "f10", "lcommand shift help"); pressing it gives
    /// [`Event::HotKey`]`(id)`. A description commodities cannot parse is
    /// `InvalidArgument`.
    pub fn hot_key(&self, description: &str, id: i32) -> Result<()> {
        let text = c_copy(description.as_bytes())?;
        // SAFETY: an open interface and our broker. The filter parses the
        // description during the call; the sender names our port, which
        // outlives the broker; a translator with no events swallows the
        // key. Objects that fail to attach are deleted here; attached
        // ones go with the broker.
        unsafe {
            let filter = ((*self.i).CreateCxObj)(self.i, CX_FILTER, text.as_ptr() as i32, 0);
            if filter.is_null() {
                return Err(AmigaError::AllocationFailed);
            }
            let filter_error = ((*self.i).CxObjError)(self.i, filter as *const APTR);
            let sender = ((*self.i).CreateCxObj)(self.i, CX_SEND, self.port.as_ptr() as i32, id);
            let swallow = ((*self.i).CreateCxObj)(self.i, CX_TRANSLATE, 0, 0);
            if filter_error != 0 || sender.is_null() || swallow.is_null() {
                for object in [filter, sender, swallow] {
                    if !object.is_null() {
                        ((*self.i).DeleteCxObj)(self.i, object);
                    }
                }
                return Err(if filter_error & COERR_BADFILTER != 0 {
                    AmigaError::InvalidArgument("not a hot key description")
                } else {
                    AmigaError::AllocationFailed
                });
            }
            ((*self.i).AttachCxObj)(self.i, filter, sender);
            ((*self.i).AttachCxObj)(self.i, filter, swallow);
            ((*self.i).AttachCxObj)(self.i, self.broker, filter);
        }
        Ok(())
    }

    /// Turn the broker on or off (ActivateCxObj): off, its hot keys pass
    /// through unnoticed.
    pub fn activate(&self, on: bool) {
        // SAFETY: an open interface and our broker.
        unsafe { ((*self.i).ActivateCxObj)(self.i, self.broker, on as i32) };
    }

    /// The signal the broker's port raises when something arrives.
    pub fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// The next message, copied and replied; None when the port is empty.
    pub fn next(&self) -> Option<Event> {
        let message = self.port.get_raw()?;
        // SAFETY: a commodities message at our broker's port: its type and
        // id are read, then it is replied once and not touched again.
        let (kind, id) = unsafe {
            let kind = ((*self.i).CxMsgType)(self.i, message as *const APTR);
            let id = ((*self.i).CxMsgID)(self.i, message as *const APTR);
            sys::exec_reply_msg(message);
            (kind, id)
        };
        Some(match (kind, id) {
            (CXM_IEVENT, id) => Event::HotKey(id),
            (CXM_COMMAND, CXCMD_DISABLE) => Event::Disable,
            (CXM_COMMAND, CXCMD_ENABLE) => Event::Enable,
            (CXM_COMMAND, CXCMD_APPEAR) => Event::Appear,
            (CXM_COMMAND, CXCMD_DISAPPEAR) => Event::Disappear,
            (CXM_COMMAND, CXCMD_KILL) => Event::Kill,
            (CXM_COMMAND, CXCMD_UNIQUE) => Event::Unique,
            (CXM_COMMAND, CXCMD_LIST_CHG) => Event::ListChanged,
            (kind, id) => Event::Other { kind, id },
        })
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        // SAFETY: our broker with all that is attached to it, deleted
        // once; nothing new can reach the port after that, so what is
        // queued is replied and the port (dropped next) is empty.
        unsafe {
            ((*self.i).DeleteCxObjAll)(self.i, self.broker);
            while let Some(message) = self.port.get_raw() {
                sys::exec_reply_msg(message);
            }
        }
    }
}
