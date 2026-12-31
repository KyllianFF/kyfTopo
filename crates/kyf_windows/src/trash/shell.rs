//! Ce que l'Explorateur fait pour nous : mettre un fichier à la Corbeille.
//!
//! `windows-sys` ne donne pas ses interfaces : leurs tables sont écrites ici, dans l'ordre de `ShObjIdl_core.h`. Une fonction que l'on
//! n'appelle pas n'y tient que sa place.

use super::{FILE_READ_ATTRIBUTES, aim, text};
use std::ffi::c_void;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{E_ABORT, E_NOINTERFACE, E_POINTER, S_OK};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NO_UI, FOF_NORECURSION, FOFX_EARLYFAILURE,
    FOFX_RECYCLEONDELETE, FileOperation, SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows_sys::core::{BOOL, GUID, HRESULT, PCWSTR};

const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const OPERATION: GUID = GUID::from_u128(0x947aab5f_0a5c_4c13_b4d6_4bf7836fc9f8);
const ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
const SINK: GUID = GUID::from_u128(0x04b0f1a7_9490_44bc_96e1_4296a31252e2);

/// Ce que l'Explorateur a fait de la demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Done {
    /// Il l'a acceptée. Reste à voir où est le fichier.
    Asked,
    /// Il allait l'effacer pour de bon : arrêté avant.
    NoBin,
}

/// Une fonction que l'on n'appelle pas.
type Unused = *const c_void;
type Object = *mut c_void;

/// Le début de toutes les interfaces.
#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(Object, *const GUID, *mut Object) -> HRESULT,
    add_ref: unsafe extern "system" fn(Object) -> u32,
    release: unsafe extern "system" fn(Object) -> u32,
}

/// `IFileOperation`.
#[repr(C)]
struct Operation {
    unknown: Unknown,
    /// `Advise`, `Unadvise`.
    listening: [Unused; 2],
    set_flags: unsafe extern "system" fn(Object, u32) -> HRESULT,
    /// De `SetProgressMessage` à `CopyItems`.
    others: [Unused; 12],
    /// `DeleteItem` : l'élément, et qui le surveille.
    delete: unsafe extern "system" fn(Object, Object, Object) -> HRESULT,
    /// `DeleteItems`, `NewItem`.
    more: [Unused; 2],
    perform: unsafe extern "system" fn(Object) -> HRESULT,
    aborted: unsafe extern "system" fn(Object, *mut BOOL) -> HRESULT,
}

/// Une interface de Windows, rendue quand elle ne sert plus.
struct Owned<T>(NonNull<c_void>, PhantomData<T>);

impl<T> Owned<T> {
    /// Prend ce qu'un appel vient de donner.
    fn take(code: HRESULT, object: Object) -> io::Result<Self> {
        check(code)?;
        let object = NonNull::new(object).ok_or(io::ErrorKind::Unsupported)?;
        Ok(Self(object, PhantomData))
    }

    fn object(&self) -> Object {
        self.0.as_ptr()
    }

    /// Sa table, qui vit autant que l'interface.
    fn table(&self) -> &T {
        // SAFETY: une interface de Windows commence par l'adresse de sa table, et celle-ci n'est pas encore rendue.
        let table = unsafe { *self.0.cast::<*const T>().as_ptr() };
        // SAFETY: `T` est la table de cette interface : elle a été demandée avec son identifiant.
        unsafe { &*table }
    }
}

impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        let object = self.object();
        // SAFETY: comme dans `table` ; toutes les tables commencent par celle d'`IUnknown`.
        let table = unsafe { *self.0.cast::<*const Unknown>().as_ptr() };
        // SAFETY: cette table est entière et vit autant que l'interface.
        let release = unsafe { (*table).release };
        // SAFETY: elle n'est rendue qu'une fois, ici, et ne sert plus ensuite.
        unsafe { release(object) };
    }
}

/// Ce fil peut parler à l'Explorateur, tant que ceci vit.
struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        let mode = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        // SAFETY: rien ne lui est donné à lire. Un refus veut dire que ce fil le peut déjà, autrement : il n'y a alors rien à défaire.
        Self(unsafe { CoInitializeEx(null(), mode) } >= 0)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: défait l'appel réussi d'`enter`, sur le même fil : cette valeur n'en sort pas. Toutes les interfaces sont rendues.
            unsafe { CoUninitialize() };
        }
    }
}

/// Demande à l'Explorateur de mettre ce seul fichier à la Corbeille, sans fenêtre. Juste avant d'y toucher, il nous le dit : on arrête tout
/// s'il allait l'effacer, ou si un autre fichier a pris ce nom.
pub(super) fn delete(path: &Path, identity: (u64, [u8; 16])) -> io::Result<Done> {
    let _apartment = Apartment::enter();
    let name = text(path);
    let mut item = null_mut();
    // SAFETY: le chemin finit par un zéro et vit pendant l'appel ; Windows n'écrit que l'adresse d'une interface.
    let code = unsafe { SHCreateItemFromParsingName(name.as_ptr(), null_mut(), &ITEM, &mut item) };
    let item = Owned::<Unknown>::take(code, item)?;
    let mut operation = null_mut();
    // SAFETY: les deux identifiants vivent pendant l'appel ; Windows n'écrit que l'adresse d'une interface.
    let code = unsafe {
        CoCreateInstance(
            &FileOperation,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &OPERATION,
            &mut operation,
        )
    };
    let operation = Owned::<Operation>::take(code, operation)?;
    let flags = FOF_ALLOWUNDO
        | FOF_NO_UI
        | FOF_NO_CONNECTED_ELEMENTS
        | FOF_NORECURSION
        | FOFX_EARLYFAILURE
        | FOFX_RECYCLEONDELETE;
    // SAFETY: l'interface est vivante, et cet appel ne prend qu'un nombre.
    check(unsafe { (operation.table().set_flags)(operation.object(), flags) })?;
    let guard = Guard::new(path, identity);
    // SAFETY: les trois interfaces sont vivantes ; Windows compte lui-même combien de temps il garde les deux dernières.
    check(unsafe { (operation.table().delete)(operation.object(), item.object(), guard.object()) })?;
    // SAFETY: l'interface est vivante, sur le fil qui l'a créée.
    let done = unsafe { (operation.table().perform)(operation.object()) };
    if guard.sink().no_bin.load(Ordering::Acquire) {
        return Ok(Done::NoBin);
    }
    check(done)?;
    let mut aborted = 0;
    // SAFETY: l'interface est vivante ; Windows n'écrit qu'un nombre, à nous.
    check(unsafe { (operation.table().aborted)(operation.object(), &mut aborted) })?;
    if aborted == 0 {
        Ok(Done::Asked)
    } else {
        Err(io::ErrorKind::NotFound.into())
    }
}

/// Un code de l'Explorateur. Ceux du système gardent leur numéro.
fn check(code: HRESULT) -> io::Result<()> {
    const SYSTEM: i32 = 7;
    if code >= 0 {
        Ok(())
    } else if (code >> 16) & 0x1fff == SYSTEM {
        Err(io::Error::from_raw_os_error(code & 0xffff))
    } else {
        Err(io::Error::other(format!("Explorateur : {code:#010x}")))
    }
}

/// `IFileOperationProgressSink` : ce que l'Explorateur nous dit de sa demande.
#[repr(C)]
pub(super) struct SinkTable {
    unknown: Unknown,
    start: unsafe extern "system" fn(Object) -> HRESULT,
    finish: unsafe extern "system" fn(Object, HRESULT) -> HRESULT,
    pre_rename: unsafe extern "system" fn(Object, u32, Object, PCWSTR) -> HRESULT,
    post_rename: unsafe extern "system" fn(Object, u32, Object, PCWSTR, HRESULT, Object) -> HRESULT,
    pre_move: unsafe extern "system" fn(Object, u32, Object, Object, PCWSTR) -> HRESULT,
    post_move: unsafe extern "system" fn(Object, u32, Object, Object, PCWSTR, HRESULT, Object) -> HRESULT,
    pre_copy: unsafe extern "system" fn(Object, u32, Object, Object, PCWSTR) -> HRESULT,
    post_copy: unsafe extern "system" fn(Object, u32, Object, Object, PCWSTR, HRESULT, Object) -> HRESULT,
    pre_delete: unsafe extern "system" fn(Object, u32, Object) -> HRESULT,
    post_delete: unsafe extern "system" fn(Object, u32, Object, HRESULT, Object) -> HRESULT,
    pre_new: unsafe extern "system" fn(Object, u32, Object, PCWSTR) -> HRESULT,
    post_new: unsafe extern "system" fn(Object, u32, Object, PCWSTR, PCWSTR, u32, HRESULT, Object) -> HRESULT,
    progress: unsafe extern "system" fn(Object, u32, u32) -> HRESULT,
    reset: unsafe extern "system" fn(Object) -> HRESULT,
    pause: unsafe extern "system" fn(Object) -> HRESULT,
    resume: unsafe extern "system" fn(Object) -> HRESULT,
}

/// Notre surveillant. Il vit tant que quelqu'un le compte, Windows compris.
#[repr(C)]
pub(super) struct Sink {
    table: *const SinkTable,
    count: AtomicU32,
    path: PathBuf,
    identity: (u64, [u8; 16]),
    /// L'Explorateur allait l'effacer pour de bon.
    pub no_bin: AtomicBool,
}

static TABLE: SinkTable = SinkTable {
    unknown: Unknown {
        query,
        add_ref,
        release,
    },
    start: quiet,
    finish: finished,
    pre_rename: renaming,
    post_rename: renamed,
    pre_move: moving,
    post_move: moved,
    pre_copy: moving,
    post_copy: moved,
    pre_delete,
    post_delete: deleted,
    pre_new: renaming,
    post_new: made,
    progress,
    reset: quiet,
    pause: quiet,
    resume: quiet,
};

/// Notre part du surveillant.
pub(super) struct Guard(NonNull<Sink>);

impl Guard {
    pub fn new(path: &Path, identity: (u64, [u8; 16])) -> Self {
        let sink = Box::new(Sink {
            table: &raw const TABLE,
            count: AtomicU32::new(1),
            path: path.to_owned(),
            identity,
            no_bin: AtomicBool::new(false),
        });
        Self(NonNull::from(Box::leak(sink)))
    }

    pub fn object(&self) -> Object {
        self.0.as_ptr().cast()
    }

    pub fn sink(&self) -> &Sink {
        // SAFETY: notre part n'est pas encore rendue : il vit. Tout ce qui change en lui est atomique.
        unsafe { self.0.as_ref() }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: `object` est un surveillant vivant ; notre part n'est rendue qu'ici.
        unsafe { release(self.object()) };
    }
}

/// Le surveillant derrière cette adresse.
///
/// # Safety
/// `object` vient de [`Guard::object`], et quelqu'un le compte encore.
unsafe fn sink<'a>(object: Object) -> &'a Sink {
    // SAFETY: c'est ce que promet l'appelant.
    unsafe { &*object.cast::<Sink>() }
}

unsafe extern "system" fn query(object: Object, asked: *const GUID, found: *mut Object) -> HRESULT {
    if asked.is_null() || found.is_null() {
        return E_POINTER;
    }
    // SAFETY: Windows donne l'adresse d'un identifiant entier, qui n'est pas nulle.
    let asked = unsafe { *asked };
    let is = |one: GUID| {
        (one.data1, one.data2, one.data3, one.data4) == (asked.data1, asked.data2, asked.data3, asked.data4)
    };
    let is_known = is(UNKNOWN) || is(SINK);
    // SAFETY: Windows donne une adresse où écrire, qui n'est pas nulle.
    unsafe { *found = if is_known { object } else { null_mut() } };
    if !is_known {
        return E_NOINTERFACE;
    }
    // SAFETY: Windows appelle avec un surveillant qu'il compte.
    unsafe { add_ref(object) };
    S_OK
}

unsafe extern "system" fn add_ref(object: Object) -> u32 {
    // SAFETY: Windows appelle avec un surveillant qu'il compte.
    unsafe { sink(object) }.count.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn release(object: Object) -> u32 {
    // SAFETY: Windows, ou `Guard`, appelle avec un surveillant qu'il compte encore.
    let left = unsafe { sink(object) }.count.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: il vient d'un `Box` (`Guard::new`), et plus personne ne le compte.
        drop(unsafe { Box::from_raw(object.cast::<Sink>()) });
    }
    left
}

/// Le seul moment qui compte : l'Explorateur va toucher au fichier.
pub(super) unsafe extern "system" fn pre_delete(object: Object, flags: u32, _item: Object) -> HRESULT {
    // SAFETY: Windows appelle avec un surveillant qu'il compte.
    let sink = unsafe { sink(object) };
    if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE as u32 == 0 {
        sink.no_bin.store(true, Ordering::Release);
        return E_ABORT;
    }
    match aim(&sink.path, sink.identity, FILE_READ_ATTRIBUTES) {
        Ok(_) => S_OK,
        Err(_) => E_ABORT,
    }
}

/// Le reste ne demande rien : seule une suppression a été demandée.
unsafe extern "system" fn quiet(_: Object) -> HRESULT {
    S_OK
}

unsafe extern "system" fn finished(_: Object, _: HRESULT) -> HRESULT {
    S_OK
}

unsafe extern "system" fn renaming(_: Object, _: u32, _: Object, _: PCWSTR) -> HRESULT {
    S_OK
}

unsafe extern "system" fn moving(_: Object, _: u32, _: Object, _: Object, _: PCWSTR) -> HRESULT {
    S_OK
}

unsafe extern "system" fn renamed(_: Object, _: u32, _: Object, _: PCWSTR, _: HRESULT, _: Object) -> HRESULT {
    S_OK
}

unsafe extern "system" fn moved(
    _: Object,
    _: u32,
    _: Object,
    _: Object,
    _: PCWSTR,
    _: HRESULT,
    _: Object,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn deleted(_: Object, _: u32, _: Object, _: HRESULT, _: Object) -> HRESULT {
    S_OK
}

unsafe extern "system" fn made(
    _: Object,
    _: u32,
    _: Object,
    _: PCWSTR,
    _: PCWSTR,
    _: u32,
    _: HRESULT,
    _: Object,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn progress(_: Object, _: u32, _: u32) -> HRESULT {
    S_OK
}
