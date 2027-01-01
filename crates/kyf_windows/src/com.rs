//! Le strict nécessaire pour parler à l'Explorateur par ses interfaces (COM).
//!
//! `windows-sys` ne les donne pas : chaque table est écrite là où elle sert, dans l'ordre de `ShObjIdl_core.h`. Une fonction que l'on
//! n'appelle pas n'y tient que sa place.

use std::ffi::c_void;
use std::io;
use std::marker::PhantomData;
use std::ptr::{NonNull, null, null_mut};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows_sys::core::{GUID, HRESULT};

pub(crate) const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);

/// Une fonction que l'on n'appelle pas.
pub(crate) type Unused = *const c_void;
pub(crate) type Object = *mut c_void;

/// Le début de toutes les interfaces.
#[repr(C)]
pub(crate) struct Unknown {
    pub(crate) query: unsafe extern "system" fn(Object, *const GUID, *mut Object) -> HRESULT,
    pub(crate) add_ref: unsafe extern "system" fn(Object) -> u32,
    pub(crate) release: unsafe extern "system" fn(Object) -> u32,
}

/// Une interface de Windows, rendue quand elle ne sert plus.
pub(crate) struct Owned<T>(NonNull<c_void>, PhantomData<T>);

impl<T> Owned<T> {
    /// Prend ce qu'un appel vient de donner.
    pub(crate) fn take(code: HRESULT, object: Object) -> io::Result<Self> {
        check(code)?;
        let object = NonNull::new(object).ok_or(io::ErrorKind::Unsupported)?;
        Ok(Self(object, PhantomData))
    }

    pub(crate) fn object(&self) -> Object {
        self.0.as_ptr()
    }

    /// Sa table, qui vit autant que l'interface.
    pub(crate) fn table(&self) -> &T {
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
pub(crate) struct Apartment(bool);

impl Apartment {
    pub(crate) fn enter() -> Self {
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

/// Crée un objet de l'Explorateur. `T` est la table de l'interface `asked`.
pub(crate) fn create<T>(class: &GUID, asked: &GUID) -> io::Result<Owned<T>> {
    let mut object = null_mut();
    // SAFETY: les deux identifiants vivent pendant l'appel ; Windows n'écrit que l'adresse d'une interface.
    let code = unsafe { CoCreateInstance(class, null_mut(), CLSCTX_INPROC_SERVER, asked, &mut object) };
    Owned::take(code, object)
}

/// Un code de l'Explorateur. Ceux du système gardent leur numéro.
pub(crate) fn check(code: HRESULT) -> io::Result<()> {
    const SYSTEM: i32 = 7;
    if code >= 0 {
        Ok(())
    } else if (code >> 16) & 0x1fff == SYSTEM {
        Err(io::Error::from_raw_os_error(code & 0xffff))
    } else {
        Err(io::Error::other(format!("Explorateur : {code:#010x}")))
    }
}
