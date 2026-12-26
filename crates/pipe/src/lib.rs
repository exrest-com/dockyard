//! Nazwane potoki: prywatny (tylko dla bieżącego użytkownika) i usługi systemowej (dla zalogowanych
//! przy tym komputerze).
//!
//! Wszystkie operacje są typu overlapped: na zwykłym uchwycie czekające czytanie wstrzymałoby
//! pisanie z innego wątku.

use std::{
    io::{self, Error, ErrorKind, Read},
    thread,
    time::Duration,
};
use windows::{
    core::{Error as WinError, HSTRING, PWSTR},
    Win32::{
        Foundation::{
            CloseHandle, LocalFree, ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_IO_PENDING,
            ERROR_NO_DATA, ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED,
            GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, WAIT_OBJECT_0, WIN32_ERROR,
        },
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
            },
            GetTokenInformation, TokenUser, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
            SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        },
        Storage::FileSystem::{
            CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
            FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
            SECURITY_SQOS_PRESENT,
        },
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW,
                PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
                PIPE_UNLIMITED_INSTANCES,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                CreateEventW, GetCurrentProcess, GetCurrentProcessId, OpenProcessToken, SetEvent,
                WaitForMultipleObjects, WaitForSingleObject, INFINITE,
            },
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        },
    },
};

const BUFFER: u32 = 64 * 1024;
/// Czytanie i pisanie, ale bez prawa do zakładania własnych egzemplarzy potoku pod tą samą nazwą.
const TALK: u32 = 0x0012_019B;
/// Konto, na którym działają usługi Windows.
const SYSTEM: &str = "S-1-5-18";

pub struct Handle(HANDLE);

// Uchwyty jądra wolno używać z dowolnego wątku.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Znak „kończymy”, na który można czekać razem z potokiem.
pub struct Event(Handle);

impl Event {
    pub fn new() -> io::Result<Self> {
        unsafe { CreateEventW(None, true, false, None) }.map(|e| Self(Handle(e))).map_err(plain)
    }

    pub fn set(&self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
    }

    pub fn is_set(&self) -> bool {
        unsafe { WaitForSingleObject(self.0 .0, 0) == WAIT_OBJECT_0 }
    }
}

/// Jeden koniec połączenia. Czytać i pisać można jednocześnie z różnych wątków.
pub struct Pipe(Handle);

impl Pipe {
    pub fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        self.write(bytes, None)
    }

    /// Jak `write_all`, ale nie czeka w nieskończoność na kogoś, kto przestał czytać.
    pub fn write_within(&self, bytes: &[u8], patience: Duration) -> io::Result<()> {
        self.write(bytes, Some(patience))
    }

    fn write(&self, mut bytes: &[u8], patience: Option<Duration>) -> io::Result<()> {
        while !bytes.is_empty() {
            let part = &bytes[..bytes.len().min(1 << 20)];
            let start = |io| unsafe { WriteFile(self.0 .0, Some(part), None, Some(io)) };
            bytes = &bytes[self.run(None, patience, start)?..];
        }
        Ok(())
    }

    /// Czyta to, co przyjdzie w tym czasie; potem albo po sygnale `stop` zwraca `TimedOut`.
    /// Zero znaczy, że druga strona się rozłączyła.
    pub fn read_within(&self, buffer: &mut [u8], stop: Option<&Event>, patience: Duration) -> io::Result<usize> {
        let start = |io| unsafe { ReadFile(self.0 .0, Some(buffer), None, Some(io)) };
        gone_is_zero(self.run(stop, Some(patience), start))
    }

    /// Zrywa połączenie od strony serwera. Budzi też wątki, które na nim czekają.
    pub fn disconnect(&self) {
        unsafe {
            let _ = DisconnectNamedPipe(self.0 .0);
        }
    }

    /// Wykonuje operację do końca, do sygnału `stop` albo do końca cierpliwości.
    fn run(
        &self,
        stop: Option<&Event>,
        patience: Option<Duration>,
        start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        let done = Event::new()?;
        let mut io = OVERLAPPED { hEvent: done.0 .0, ..Default::default() };
        // Tylko przez wskaźnik: jądro pisze w tej strukturze, dopóki operacja trwa.
        let io = &raw mut io;
        let mut count = 0;
        unsafe {
            match start(io) {
                Err(e) if !is(&e, ERROR_IO_PENDING) => return Err(plain(e)),
                Err(_) => {
                    if stop.is_some() || patience.is_some() {
                        let stop = stop.map_or(done.0 .0, |stop| stop.0 .0);
                        let limit = patience.map_or(INFINITE, |time| time.as_millis().min(INFINITE as u128 - 1) as u32);
                        WaitForMultipleObjects(&[done.0 .0, stop], false, limit);
                        // Gdy operacja już się skończyła, nie ma czego anulować i wynik zostaje.
                        let _ = CancelIoEx(self.0 .0, Some(io));
                    }
                }
                Ok(()) => {}
            }
            GetOverlappedResult(self.0 .0, io, &mut count, true).map_err(|e| match is(&e, ERROR_OPERATION_ABORTED) {
                true => ErrorKind::TimedOut.into(),
                false => plain(e),
            })?;
        }
        Ok(count as usize)
    }
}

impl Read for &Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        gone_is_zero(self.run(None, None, |io| unsafe { ReadFile(self.0 .0, Some(buffer), None, Some(io)) }))
    }
}

fn gone_is_zero(read: io::Result<usize>) -> io::Result<usize> {
    match read {
        Err(e) if [ERROR_BROKEN_PIPE, ERROR_PIPE_NOT_CONNECTED].iter().any(|c| same(&e, *c)) => Ok(0),
        result => result,
    }
}

/// Czeka na klientów pod stałą nazwą.
pub struct Listener {
    path: HSTRING,
    access: Descriptor,
    next: Pipe,
}

impl Listener {
    /// Prywatny: tylko dla tego samego użytkownika w tej samej sesji.
    pub fn new(name: &str) -> io::Result<Self> {
        let me = my_sid()?;
        Self::open(path(name)?, Descriptor::new(&format!("O:{me}D:P(A;;GA;;;{me})"))?)
    }

    /// Dla usługi systemowej: rozmawiać może każdy zalogowany przy tym komputerze, nikt z sieci.
    /// Właścicielem jest system i po tym klient poznaje, że nikt się nie podszywa.
    pub fn system(name: &str) -> io::Result<Self> {
        let access = Descriptor::new(&format!("O:SYG:SYD:P(A;;GA;;;SY)(A;;{TALK:#x};;;IU)"))?;
        Self::open(system_path(name), access)
    }

    fn open(path: HSTRING, access: Descriptor) -> io::Result<Self> {
        let mut tries = 0;
        let next = loop {
            // Pierwszeństwo do nazwy: inny program nie podstawi się wcześniej pod Dockyard.
            match create(&path, &access, true) {
                Ok(pipe) => break pipe,
                // Po poprzednim serwerze nazwa zwalnia się dopiero, gdy skończą jego wątki.
                Err(e) if same(&e, ERROR_ACCESS_DENIED) && tries < 20 => tries += 1,
                Err(e) if same(&e, ERROR_ACCESS_DENIED) => {
                    return Err(ErrorKind::AddrInUse.into());
                }
                Err(e) => return Err(e),
            }
            thread::sleep(Duration::from_millis(50));
        };
        Ok(Self { path, access, next })
    }

    /// Następny klient albo błąd, także po sygnale `stop`.
    pub fn accept(&mut self, stop: &Event) -> io::Result<Pipe> {
        self.wait(stop, None)
    }

    pub fn accept_within(&mut self, stop: &Event, patience: Duration) -> io::Result<Pipe> {
        self.wait(stop, Some(patience))
    }

    fn wait(&mut self, stop: &Event, patience: Option<Duration>) -> io::Result<Pipe> {
        let next = &self.next;
        let waited = next.run(Some(stop), patience, |io| unsafe { ConnectNamedPipe(next.0 .0, Some(io)) });
        match waited {
            Err(e) if same(&e, ERROR_PIPE_CONNECTED) => {}
            Err(e) => {
                // Klient zdążył się rozłączyć, zanim go przyjęliśmy.
                if same(&e, ERROR_NO_DATA) {
                    self.next.disconnect();
                }
                return Err(e);
            }
            Ok(_) => {}
        }
        // Nowy egzemplarz powstaje przed oddaniem starego, więc nazwa nigdy nie znika.
        let fresh =
            create(&self.path, &self.access, false).inspect_err(|_| self.next.disconnect())?;
        Ok(std::mem::replace(&mut self.next, fresh))
    }
}

fn create(path: &HSTRING, access: &Descriptor, first: bool) -> io::Result<Pipe> {
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: access.0 .0,
        bInheritHandle: false.into(),
    };
    let kind = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_REJECT_REMOTE_CLIENTS;
    let handle = unsafe {
        CreateNamedPipeW(
            path,
            mode,
            kind,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            Some(&security),
        )
    };
    if handle.is_invalid() {
        return Err(Error::last_os_error());
    }
    Ok(Pipe(Handle(handle)))
}

/// Łączy się z serwerem tego samego użytkownika. Nie czeka, gdy serwera nie ma.
pub fn connect(name: &str) -> io::Result<Pipe> {
    join(path(name)?, (GENERIC_READ | GENERIC_WRITE).0, &my_sid()?)
}

/// Łączy się z usługą systemową, a z niczym, co tylko ją udaje.
pub fn connect_system(name: &str) -> io::Result<Pipe> {
    join(system_path(name), TALK, SYSTEM)
}

fn join(path: HSTRING, access: u32, whose: &str) -> io::Result<Pipe> {
    // Bez tego obcy serwer mógłby działać w naszym imieniu.
    let flags = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
    let mut tries = 0;
    let pipe = loop {
        match unsafe {
            CreateFileW(&path, access, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None)
        } {
            Ok(handle) => break Pipe(Handle(handle)),
            Err(e) if is(&e, ERROR_PIPE_BUSY) && tries < 5 => unsafe {
                tries += 1;
                let _ = WaitNamedPipeW(&path, 50);
            },
            Err(e) => return Err(plain(e)),
        }
    };
    // Zaraz wyślemy np. sekret i treść ekranu, więc sprawdzamy, czyj to potok.
    if owner(&pipe)? != whose {
        return Err(Error::new(ErrorKind::PermissionDenied, words::pick("potok należy do innego użytkownika", "the pipe belongs to another user")));
    }
    Ok(pipe)
}

/// Sesja w nazwie rozdziela programy uruchomione naraz w kilku sesjach tego samego użytkownika.
fn path(name: &str) -> io::Result<HSTRING> {
    let mut session = 0;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }.map_err(plain)?;
    Ok(HSTRING::from(format!(r"\\.\pipe\{name}-{session}")))
}

fn system_path(name: &str) -> HSTRING {
    HSTRING::from(format!(r"\\.\pipe\{name}"))
}

struct Descriptor(PSECURITY_DESCRIPTOR);

// Po utworzeniu tylko do odczytu.
unsafe impl Send for Descriptor {}

impl Descriptor {
    fn new(rules: &str) -> io::Result<Self> {
        let rules = HSTRING::from(rules);
        let mut made = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &rules,
                SDDL_REVISION_1,
                &mut made,
                None,
            )
        }
        .map_err(plain)?;
        Ok(Self(made))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe {
            LocalFree(Some(HLOCAL(self.0 .0)));
        }
    }
}

fn my_sid() -> io::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(plain)?;
        let token = Handle(token);
        let mut size = 0;
        // Pierwsze wywołanie tylko podaje potrzebny rozmiar.
        let _ = GetTokenInformation(token.0, TokenUser, None, 0, &mut size);
        let mut data = vec![0u64; (size as usize).div_ceil(8)];
        GetTokenInformation(token.0, TokenUser, Some(data.as_mut_ptr().cast()), size, &mut size)
            .map_err(plain)?;
        sid_text((*data.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

fn owner(pipe: &Pipe) -> io::Result<String> {
    unsafe {
        let mut sid = PSID::default();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        let what = OWNER_SECURITY_INFORMATION;
        GetSecurityInfo(
            pipe.0 .0,
            SE_KERNEL_OBJECT,
            what,
            Some(&mut sid),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()
        .map_err(plain)?;
        let _descriptor = Descriptor(descriptor);
        sid_text(sid)
    }
}

unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = PWSTR::null();
    ConvertSidToStringSidW(sid, &mut text).map_err(plain)?;
    let copy = text.to_string().map_err(Error::other);
    LocalFree(Some(HLOCAL(text.0.cast())));
    copy
}

fn is(error: &WinError, code: WIN32_ERROR) -> bool {
    error.code() == code.to_hresult()
}

fn same(error: &Error, code: WIN32_ERROR) -> bool {
    error.raw_os_error() == Some(code.0 as i32)
}

/// Zwykły kod Win32 zamiast HRESULT, żeby `ErrorKind` i porównania działały.
fn plain(error: WinError) -> Error {
    Error::from_raw_os_error(error.code().0 & 0xFFFF)
}
